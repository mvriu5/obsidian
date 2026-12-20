//! One FIFO for match commits and player queries. The worker only receives
//! owned data, never a Player or Runtime. The arena applies replies on tick.
use super::{Kit, Ratings};
use crate::{
    arena::{Player, practice_ui::Report},
    ui,
};
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    thread,
};

const MAX_READS: usize = 64;
const CAPACITY: usize = 128;

pub(crate) enum Query {
    Friends,
    Profile,
    History,
    Top(Kit),
    Season,
    Trend(Option<Kit>),
}

impl Query {
    fn run(self, db: &Ratings, key: &str, name: &str) -> Vec<String> {
        let (heading, lines) = match self {
            Self::Friends => {
                return crate::arena::social::friend_list(&db.0, key).unwrap_or_else(|e| {
                    eprintln!("Practice social storage: {e}");
                    vec!["Laden fehlgeschlagen. Bitte erneut versuchen.".into()]
                });
            }
            Self::Profile => (format!("Profil · {name}"), db.stats(key)),
            Self::History => (format!("Verlauf · {name}"), db.history(key)),
            Self::Top(kit) => (format!("Rangliste · {}", kit.name()), db.top(kit)),
            Self::Season => (db.season(), db.rewards(key)),
            Self::Trend(kit) => return db.trend(key, kit),
        };
        std::iter::once(heading).chain(lines).collect()
    }
}

pub(crate) struct Game {
    pub players: [(i32, String, String); 2],
    pub winner: Option<usize>,
    pub ticks: u64,
    pub replay: Option<String>,
    pub report: Report,
}

impl Game {
    fn commit(&self, db: &mut Ratings) -> Result<[i32; 2], String> {
        let [a, b] = &self.players;
        db.record_with_replay(
            self.replay.as_deref(),
            self.report.kit,
            self.report.ranked,
            [(&a.1, &a.2), (&b.1, &b.2)],
            self.winner,
            self.ticks,
            self.report.sides.each_ref().map(|s| s.hits),
            self.report.sides.each_ref().map(|s| s.damage),
        )
    }

    fn announce(mut self, players: &mut [Player], result: Result<[i32; 2], String>) {
        if let Ok(deltas) = &result {
            for (s, delta) in self.report.sides.iter_mut().zip(deltas) {
                s.elo = *delta;
            }
        }
        for (n, (id, key, _)) in self.players.iter().enumerate() {
            let Some(a) = session(players, *id, key) else {
                continue;
            };
            let Ok(delta) = &result else {
                a.chat("Ergebnis konnte nicht gespeichert werden.");
                continue;
            };
            let mut report = self.report.clone();
            report.sides.swap(0, n);
            let hits = report.sides[0].hits;
            let damage = report.sides[0].damage;
            a.report = Some(report);
            if !a.spectating && (a.before_match.is_none() || a.celebrating) {
                let title = match self.winner {
                    Some(w) if w == n => "§a§lSIEG",
                    Some(_) => "§c§lNIEDERLAGE",
                    None => "§e§lUNENTSCHIEDEN",
                };
                a.batch(ui::title(
                    title,
                    &format!("§f{hits} Treffer  §8•  §b{:+} Elo", delta[n]),
                ));
            }
            a.chat("/result | Statistik & Inventare");
            a.chat(&format!(
                "{hits} Treffer | {damage:.1} Schaden | {:+} Elo",
                delta[n]
            ));
        }
    }
}

fn session<'a>(players: &'a mut [Player], id: i32, key: &str) -> Option<&'a mut Player> {
    players
        .iter_mut()
        .find(|p| p.id == id && !p.closed && p.ready && p.key() == key)
}

enum Job {
    Read(i32, String, String, Query),
    Write(Box<Game>),
    Flush(Sender<Result<(), String>>),
    Stop,
}
enum Reply {
    Lines(i32, String, Vec<String>),
    Recorded(Box<Game>, Result<[i32; 2], String>),
}

pub(super) struct Worker {
    jobs: SyncSender<Job>,
    replies: Receiver<Reply>,
    reads: Vec<i32>,
    writes: VecDeque<[String; 2]>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    pub(super) fn start(mut db: Ratings) -> Result<Self, String> {
        let (jobs, requests) = mpsc::sync_channel(CAPACITY);
        // Never block a flush or shutdown waiting for the arena to poll.
        // Admission limits outstanding queries and poll runs once per tick.
        let (results, replies) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("practice-db".into())
            .spawn(move || {
                let mut failed = None;
                while let Ok(job) = requests.recv() {
                    let reply = match job {
                        Job::Read(id, key, name, q) => {
                            let lines = q.run(&db, &key, &name);
                            Reply::Lines(id, key, lines)
                        }
                        Job::Write(game) => {
                            let result = game.commit(&mut db);
                            if let Err(e) = &result {
                                eprintln!("Practice result: {e}");
                                failed = Some(e.clone());
                            }
                            Reply::Recorded(game, result)
                        }
                        Job::Flush(done) => {
                            let _ = done.send(failed.take().map_or(Ok(()), Err));
                            continue;
                        }
                        Job::Stop => break,
                    };
                    let _ = results.send(reply);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            jobs,
            replies,
            reads: Vec::new(),
            writes: VecDeque::new(),
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.jobs.send(Job::Stop);
        if self
            .thread
            .take()
            .is_some_and(|handle| handle.join().is_err())
        {
            eprintln!("Practice database worker panicked");
        }
    }
}

impl Ratings {
    pub fn flush(&self) -> Result<(), String> {
        let Some(w) = &self.3 else {
            return Ok(());
        };
        let (tx, rx) = mpsc::channel();
        w.jobs
            .send(Job::Flush(tx))
            .map_err(|_| "Practice DB offline")?;
        rx.recv().map_err(|_| "Practice DB offline")?
    }

    pub(crate) fn query(&mut self, player: &mut Player, query: Query) {
        let Some(w) = &mut self.3 else {
            for line in query.run(self, &player.key(), &player.name) {
                player.chat(&line);
            }
            return;
        };
        if w.reads.len() >= MAX_READS
            || w.reads.contains(&player.id)
            || w.jobs
                .try_send(Job::Read(
                    player.id,
                    player.key(),
                    player.name.clone(),
                    query,
                ))
                .is_err()
        {
            player.chat("Datenbank beschäftigt. Bitte kurz warten.");
        } else {
            w.reads.push(player.id);
        }
    }

    pub(crate) fn pending(&self, key: &str) -> bool {
        self.3
            .as_ref()
            .is_some_and(|w| w.writes.iter().flatten().any(|k| k == key))
    }

    pub(crate) fn submit(&mut self, game: Game, players: &mut [Player]) {
        let Some(w) = &mut self.3 else {
            let result = game.commit(self);
            game.announce(players, result);
            return;
        };
        let keys = game.players.each_ref().map(|p| p.1.clone());
        // Critical commits get backpressure, never the lossy query policy.
        if let Err(mpsc::SendError(Job::Write(game))) = w.jobs.send(Job::Write(Box::new(game))) {
            eprintln!("Practice DB offline, committing synchronously");
            let result = game.commit(self);
            game.announce(players, result);
        } else {
            w.writes.push_back(keys);
        }
    }

    pub(crate) fn poll(&mut self, players: &mut [Player]) {
        while let Some(w) = &mut self.3 {
            match w.replies.try_recv() {
                Ok(Reply::Lines(id, key, lines)) => {
                    w.reads.retain(|&x| x != id);
                    if let Some(a) = session(players, id, &key) {
                        for line in lines {
                            a.chat(&line);
                        }
                    }
                }
                Ok(Reply::Recorded(game, result)) => {
                    w.writes.pop_front();
                    if result.is_ok() {
                        self.invalidate_hud();
                    }
                    game.announce(players, result);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    eprintln!(
                        "Practice DB worker stopped with {} unconfirmed matches",
                        w.writes.len()
                    );
                    self.3 = None;
                    self.invalidate_hud();
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::practice_ui::Side;
    use rusqlite::Connection;

    fn fixture() -> Ratings {
        let empty = || Ratings::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut main = empty();
        main.3 = Some(Worker::start(empty()).unwrap());
        main
    }

    fn game() -> Game {
        let side = |name: &str| Side {
            name: name.into(),
            inventory: Default::default(),
            kills: 0,
            hits: 3,
            misses: 0,
            damage: 6.,
            longest_combo: 2,
            pots: 0,
            hearts: 7.,
            elo: 0,
        };
        Game {
            players: [
                (1, "a".into(), "Alice".into()),
                (2, "b".into(), "Bob".into()),
            ],
            winner: Some(0),
            ticks: 120,
            replay: Some("demo".into()),
            report: Report {
                kit: Kit::Classic,
                ranked: true,
                seconds: 6,
                sides: [side("Alice"), side("Bob")],
            },
        }
    }

    #[test]
    fn queries_are_limited_and_replies_cannot_cross_sessions() {
        let mut db = fixture();
        let (tx, rx) = mpsc::sync_channel(10);
        let mut p = Player::new(1, [1; 16], "Alice".into(), tx, [0.; 3]);
        p.ready = true;
        db.query(&mut p, Query::Profile);
        db.query(&mut p, Query::Profile);
        assert_eq!(rx.try_iter().count(), 1);
        db.flush().unwrap();
        p.uuid = [2; 16];
        db.poll(std::slice::from_mut(&mut p));
        assert!(rx.try_recv().is_err());
        db.query(&mut p, Query::Profile);
        db.flush().unwrap();
        db.poll(std::slice::from_mut(&mut p));
        assert!(rx.try_iter().count() >= 2);
    }

    #[test]
    fn flush_orders_reads_after_results_even_without_a_tick() {
        let mut db = fixture();
        db.submit(game(), &mut []);
        db.submit(game(), &mut []);
        assert!(db.pending("a"));
        let w = db.3.as_ref().unwrap();
        assert!(
            w.jobs
                .send(Job::Read(1, "a".into(), "Alice".into(), Query::History))
                .is_ok()
        );
        db.flush().unwrap();
        for expected in [16, 15] {
            let Ok(Reply::Recorded(_, Ok(delta))) = w.replies.try_recv() else {
                panic!("missing result")
            };
            assert_eq!(delta, [expected, -expected]);
        }
        let Ok(Reply::Lines(_, _, lines)) = w.replies.try_recv() else {
            panic!("missing history")
        };
        assert_eq!(lines.len(), 3);
        assert!(lines[1].contains("/replay demo"));
    }

    #[test]
    fn poll_invalidates_hud_only_after_success_and_releases_both_keys() {
        let mut db = fixture();
        let mut invalid = game();
        invalid.winner = Some(2);
        db.submit(invalid, &mut []);
        db.submit(game(), &mut []);
        assert!(db.flush().is_err());
        db.poll(&mut []);
        assert_eq!(db.revision(), 1);
        assert!(!db.pending("a") && !db.pending("b"));
        db.flush().unwrap();
    }
}
