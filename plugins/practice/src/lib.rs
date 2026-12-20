//! Practice rules and matchmaking. Player IDs are valid for one connection.
//! The host owns the clock, world transitions and temporary inventories.
mod admin;
pub mod kits;
pub mod lobby;
pub mod maps;
mod matchmaking;
pub mod objectives;
mod party;
use std::collections::{BTreeMap, VecDeque};

const SECOND: u64 = 20;
const INVITE: u64 = 30 * SECOND;
const COUNTDOWN: u64 = 3 * SECOND;
const LIMIT: u64 = 10 * 60 * SECOND;
const KITS: &str = "classic | nodebuff | combo | builduhc | boxing | sumo | soup | gapple | bedfight | fireballfight | pearlfight | archer | bridge | stickfight";
pub const MAPS: [&str; 10] = [
    "Citadel",
    "Oasis",
    "Glacier",
    "Highlands",
    "Zenith",
    "Ember",
    "Dohyo",
    "Sakura",
    "Reef",
    "Eclipse",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kit {
    Classic,
    NoDebuff,
    Combo,
    BuildUhc,
    Boxing,
    Sumo,
    Soup,
    Gapple,
    BedFight,
    FireballFight,
    PearlFight,
    Archer,
    Bridge,
    StickFight,
}
impl Kit {
    pub const ALL: [Self; 14] = [
        Self::Classic,
        Self::NoDebuff,
        Self::Combo,
        Self::BuildUhc,
        Self::Boxing,
        Self::Sumo,
        Self::Soup,
        Self::Gapple,
        Self::BedFight,
        Self::FireballFight,
        Self::PearlFight,
        Self::Archer,
        Self::Bridge,
        Self::StickFight,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::NoDebuff => "nodebuff",
            Self::Combo => "combo",
            Self::BuildUhc => "builduhc",
            Self::Boxing => "boxing",
            Self::Sumo => "sumo",
            Self::Soup => "soup",
            Self::Gapple => "gapple",
            Self::BedFight => "bedfight",
            Self::FireballFight => "fireballfight",
            Self::PearlFight => "pearlfight",
            Self::Archer => "archer",
            Self::Bridge => "bridge",
            Self::StickFight => "stickfight",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(name))
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Message(i32, String),
    Invitation {
        to: i32,
        from: String,
        kit: Kit,
    },
    Countdown(i32, u8),

    Start {
        players: Vec<i32>,
        arena: usize,
        kit: Kit,
        map: usize,
        ranked: bool,
    },
    End {
        players: Vec<i32>,
        arena: usize,
        winner: Option<i32>,
        kit: Kit,
        ranked: bool,
    },
    Eliminated(i32),
    Respawn(i32),
}
use Action::{End, Message, Start};
struct Challenge {
    from: i32,
    to: i32,
    kit: Kit,
    expires: u64,
}
struct Entry {
    since: u64,
    players: Vec<i32>,
    kit: Kit,
    ranked: bool,
}
struct Duel {
    objective: objectives::State,
    players: Vec<i32>,
    alive: Vec<i32>,
    kit: Kit,
    ranked: bool,
    map: usize,
    teams: bool,
    start: u64,
    seconds: u64,
}
impl Duel {
    fn side(&self, p: i32) -> usize {
        let i = self
            .players
            .iter()
            .position(|v| *v == p)
            .expect("duel participant");
        if self.teams { i % 2 } else { i }
    }
    fn end(&self, arena: usize, winner: Option<i32>) -> Action {
        End {
            players: self.players.clone(),
            arena,
            winner,
            kit: self.kit,
            ranked: self.ranked,
        }
    }
}

#[derive(Default)]
pub struct Practice {
    search: matchmaking::Search,
    names: BTreeMap<i32, String>,
    waiting: VecDeque<Entry>,
    invites: Vec<Challenge>,
    arenas: Vec<Option<Duel>>,
    podiums: std::collections::BTreeSet<usize>,
    votes: BTreeMap<i32, usize>,
    last: BTreeMap<i32, (i32, Kit)>,
    parties: BTreeMap<i32, Vec<i32>>,
    requests: BTreeMap<i32, (i32, u64)>,
}

impl Practice {
    pub fn arena(&self, id: i32) -> Option<usize> {
        self.arenas
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|m| m.players.contains(&id)))
    }
    pub fn map(&self, id: i32) -> Option<usize> {
        Some(self.arenas[self.arena(id)?].as_ref()?.map)
    }
    pub fn totals(&self) -> (usize, usize) {
        (
            self.waiting.iter().map(|e| e.players.len()).sum(),
            self.arenas.iter().flatten().map(|m| m.alive.len()).sum(),
        )
    }
    pub fn counts(&self, kit: Kit, ranked: bool) -> (usize, usize) {
        (
            self.waiting
                .iter()
                .filter(|e| e.kit == kit && e.ranked == ranked)
                .map(|e| e.players.len())
                .sum(),
            self.arenas
                .iter()
                .flatten()
                .filter(|m| m.kit == kit && m.ranked == ranked)
                .map(|m| m.alive.len())
                .sum(),
        )
    }
    pub fn challenge_from(&self, id: i32) -> Option<i32> {
        self.invites
            .iter()
            .rev()
            .find(|c| c.to == id)
            .map(|c| c.from)
    }
    pub fn building(&self, id: i32) -> bool {
        self.arenas.iter().flatten().any(|m| {
            matches!(
                m.kit,
                Kit::BuildUhc | Kit::BedFight | Kit::FireballFight | Kit::Bridge
            ) && m.seconds == 0
                && m.alive.contains(&id)
        })
    }
    pub fn fighting(&self, id: i32) -> bool {
        self.arenas
            .iter()
            .flatten()
            .any(|m| m.seconds == 0 && m.alive.contains(&id))
    }
    pub fn can_hit(&self, a: i32, b: i32) -> bool {
        self.arenas.iter().flatten().any(|m| {
            m.seconds == 0 && m.alive.contains(&a) && m.alive.contains(&b) && m.side(a) != m.side(b)
        })
    }
    // The host may keep a completed arena visible until its return animation ends.
    pub fn hold_podium(&mut self, slot: usize) {
        if matches!(self.arenas.get(slot), Some(None)) {
            self.podiums.insert(slot);
        }
    }
    pub fn release_podium(&mut self, slot: usize) {
        if self.podiums.remove(&slot) {
            self.search.wake();
        }
    }
    fn free(&self) -> Option<usize> {
        self.arenas
            .iter()
            .enumerate()
            .position(|(slot, duel)| duel.is_none() && !self.podiums.contains(&slot))
            .or_else(|| (self.arenas.len() < 32).then_some(self.arenas.len()))
    }
    pub fn queued(&self, id: i32) -> bool {
        self.waiting.iter().any(|e| e.players.contains(&id))
    }
    fn clear(&mut self, id: i32, out: &mut Vec<Action>) {
        self.waiting.retain(|e| {
            if !e.players.contains(&id) {
                return true;
            }
            for &other in &e.players {
                if other != id {
                    out.push(Message(other, "Team-Warteschlange verlassen.".into()))
                }
            }
            false
        });
        self.invites.retain(|c| {
            if c.from == id || c.to == id {
                let other = if c.from == id { c.to } else { c.from };
                out.push(Message(
                    other,
                    format!("Herausforderung mit {} beendet.", self.names[&id]),
                ));
                false
            } else {
                true
            }
        });
    }
    fn expire(&mut self, now: u64, out: &mut Vec<Action>) {
        self.requests.retain(|_, (_, expires)| now < *expires);
        self.invites.retain(|c| {
            if now < c.expires {
                return true;
            }
            for p in [c.from, c.to] {
                out.push(Message(p, "Herausforderung abgelaufen.".into()));
            }
            false
        });
    }

    fn choose(&mut self, players: &[i32], kit: Kit) -> usize {
        use std::hash::{BuildHasher, RandomState};
        let mut tally = [0; MAPS.len()];
        for p in players {
            if let Some(i) = self.votes.remove(p) {
                tally[i] += 1
            }
        }
        if matches!(kit, Kit::Sumo | Kit::StickFight) {
            return 6;
        }
        if kit.objective() {
            return 3;
        }
        tally[6] = 0;
        let most = *tally.iter().max().unwrap();
        let candidates: Vec<_> = if most > 0 {
            (0..MAPS.len()).filter(|&i| tally[i] == most).collect()
        } else {
            match kit {
                Kit::BuildUhc => vec![3],
                Kit::Classic | Kit::Soup | Kit::Archer => vec![0, 1, 2, 7, 8],
                Kit::Sumo | Kit::StickFight | Kit::Bridge | Kit::BedFight | Kit::FireballFight => {
                    unreachable!()
                }
                Kit::Boxing | Kit::Gapple | Kit::Combo | Kit::NoDebuff | Kit::PearlFight => {
                    vec![4, 5, 9]
                }
            }
        };
        candidates[RandomState::new().hash_one(players) as usize % candidates.len()]
    }
    fn start(&mut self, arena: usize, entry: Entry, teams: bool, now: u64, out: &mut Vec<Action>) {
        let Entry {
            since: _,
            players,
            kit,
            ranked,
        } = entry;
        for &id in &players {
            self.clear(id, out);
            self.last.retain(|&p, (other, _)| p != id && *other != id);
        }
        let map = self.choose(&players, kit);
        if arena == self.arenas.len() {
            self.arenas.push(None)
        }
        self.arenas[arena] = Some(Duel {
            objective: objectives::State::default(),
            players: players.clone(),
            alive: players.clone(),
            kit,
            ranked,
            map,
            teams,
            start: now.saturating_add(COUNTDOWN),
            seconds: 3,
        });
        out.push(Start {
            players: players.clone(),
            arena,
            kit,
            map,
            ranked,
        });
        for (i, &id) in players.iter().enumerate() {
            out.push(Action::Countdown(id, 3));
            let mode = if players.len() == 2 {
                format!("gegen {}", self.names[&players[1 - i]])
            } else if teams {
                format!("Team {}", i % 2 + 1)
            } else {
                "FFA".into()
            };
            out.push(Message(
                id,
                format!("{} {mode} auf {}. Start in 3...", kit.name(), MAPS[map]),
            ));
        }
    }
    fn pair(&mut self, now: u64, out: &mut Vec<Action>) {
        while let Some(arena) = self.free() {
            let Some((a, b)) = self.search.select(&self.waiting, now) else {
                break;
            };
            let right = self.waiting.remove(b).unwrap();
            let mut left = self.waiting.remove(a).unwrap();
            left.players = left
                .players
                .into_iter()
                .zip(right.players)
                .flat_map(|(a, b)| [a, b])
                .collect();
            self.start(arena, left, true, now, out);
        }
    }
    pub fn command(
        &mut self,
        actor: i32,
        line: &str,
        players: &[(i32, String)],
        now: u64,
    ) -> Vec<Action> {
        let mut out = vec![];
        self.expire(now, &mut out);
        if !players.iter().any(|p| p.0 == actor) {
            return out;
        }
        // A command can arrive before the host's disconnect notification.
        // Match only the connections in the current availability snapshot.
        self.waiting.retain(|e| {
            e.players
                .iter()
                .all(|id| players.iter().any(|p| p.0 == *id))
        });
        self.names.extend(players.iter().cloned());
        let normalized = line.to_ascii_lowercase();
        let mut words: Vec<_> = normalized.split_whitespace().collect();
        // All spellings resolve the same pending challenge and perform the same
        // recipient, expiry, roster and arena checks below.
        if matches!(words.as_slice(), ["duel", "accept" | "deny", ..]) {
            words.remove(0);
        }
        let reply = |msg: &str| Message(actor, msg.into());
        let ranked = words.contains(&"ranked");
        if let Some(first @ ("ranked" | "unranked" | "queue")) = words.first().copied() {
            if first != "queue" {
                words[0] = "queue";
            } else if words.len() >= 2 && matches!(words[1], "ranked" | "unranked") {
                words.remove(1);
            } else if words.len() == 3 && matches!(words[2], "ranked" | "unranked") {
                words.pop();
            }
        }
        let opponent;
        if words == ["rematch"] && self.arena(actor).is_none() {
            let Some(&(other, kit)) = self.last.get(&actor) else {
                out.push(reply("Kein Rückkampf verfügbar."));
                return out;
            };
            opponent = self.names[&other].clone();
            words = vec!["duel", &opponent, kit.name()];
        }
        match words.as_slice() {
            ["practice"] | ["practice", "help"] => {
                out.push(reply(
                    "Training · /queue [Kit] | /ranked [Kit] | /kits | /editor",
                ));
                out.push(reply(
                    "Duell · /duel <Name> [Kit] | /accept <Name> | /deny <Name>",
                ));
                out.push(reply("Match · /vote <Karte> | /party | /rematch | /leave"));
                out.push(reply(
                    "Suche · /queue status | /queue ping <ms> | /queue region <Name|any>",
                ));
                out.push(reply("Auswertung · /result | /history | /replay list"));
            }
            ["kits"] => out.push(reply(KITS)),
            ["leave"] => {
                if self.arena(actor).is_some() {
                    out.extend(self.finish(actor, false));
                } else {
                    let text = if self.queued(actor) {
                        "Warteschlange verlassen."
                    } else if self
                        .invites
                        .iter()
                        .any(|c| c.from == actor || c.to == actor)
                    {
                        "Herausforderungen beendet."
                    } else {
                        "Du wartest auf kein Duell."
                    };
                    self.clear(actor, &mut out);
                    out.push(reply(text));
                }
            }
            _ if self.arena(actor).is_some() => {
                out.push(reply("Du spielst bereits. Mit /leave gibst du auf."))
            }
            ["vote", name] => {
                if let Some(i) = MAPS.iter().position(|m| m.eq_ignore_ascii_case(name)) {
                    self.votes.insert(actor, i);
                    out.push(Message(actor, format!("Kartenwahl: {}", MAPS[i])));
                } else {
                    out.push(reply(&MAPS.join(" | ")))
                }
            }
            ["vote"] => out.push(reply(&MAPS.join(" | "))),
            ["party", sub @ ..] => self.party(actor, sub, players, now, &mut out),
            ["queue", "status"] => out.push(Message(actor, self.status(actor, now))),
            ["queue", key @ ("ping" | "region"), value] => {
                out.push(Message(actor, self.search.filter(actor, key, value)));
                if self.queued(actor) {
                    self.pair(now, &mut out)
                }
            }
            ["duel"] => out.push(reply(
                "/duel <Name> [Kit] | /duel accept <Name> | /duel deny <Name>",
            )),
            ["queue"] | ["queue", _] | ["duel", _] | ["duel", _, _] => {
                let queue = words[0] == "queue";
                let Some(kit) = Kit::parse(
                    words
                        .get(if queue { 1 } else { 2 })
                        .copied()
                        .unwrap_or("classic"),
                ) else {
                    out.push(reply(KITS));
                    return out;
                };
                if self.queued(actor) {
                    out.push(reply(
                        "Du wartest bereits. Mit /leave verlässt du die Warteschlange.",
                    ));
                } else if queue {
                    self.clear(actor, &mut out);
                    self.waiting.push_back(Entry {
                        since: now,
                        players: vec![actor],
                        kit,
                        ranked,
                    });
                    out.push(Message(
                        actor,
                        format!(
                            "Warteschlange: {}{}",
                            kit.name(),
                            if ranked { " (ranked)" } else { "" }
                        ),
                    ));
                    self.pair(now, &mut out);
                } else if let Some((to, name)) =
                    players.iter().find(|p| p.1.eq_ignore_ascii_case(words[1]))
                {
                    if *to == actor {
                        out.push(reply("Du kannst dich nicht selbst herausfordern."))
                    } else if self.queued(*to) || self.arena(*to).is_some() {
                        out.push(reply("Spieler ist bereits beschäftigt."))
                    } else if self.invites.iter().any(|c| c.from == actor) {
                        out.push(reply("Du hast bereits eine offene Herausforderung."))
                    } else {
                        self.invites.push(Challenge {
                            from: actor,
                            to: *to,
                            kit,
                            expires: now.saturating_add(INVITE),
                        });
                        out.push(Message(
                            actor,
                            format!("Herausforderung an {name} · {} | 30 s gültig", kit.name()),
                        ));
                        out.push(Action::Invitation {
                            to: *to,
                            from: self.names[&actor].clone(),
                            kit,
                        });
                    }
                } else {
                    out.push(reply("Spieler nicht gefunden."))
                }
            }
            ["accept" | "deny"] | ["accept" | "deny", _] => {
                let mut matching = self.invites.iter().enumerate().filter(|(_, c)| {
                    c.to == actor
                        && words
                            .get(1)
                            .is_none_or(|name| self.names[&c.from].eq_ignore_ascii_case(name))
                });
                if let Some((index, c)) = matching.next() {
                    if matching.next().is_some() {
                        out.push(reply(
                            "Mehrere Herausforderungen · /accept <Name> | /deny <Name>",
                        ))
                    } else if words[0] == "deny" {
                        for id in [actor, c.from] {
                            out.push(Message(id, "Herausforderung abgelehnt.".into()))
                        }
                        self.invites.remove(index);
                    } else if !players.iter().any(|p| p.0 == c.from) {
                        self.invites.remove(index);
                        out.push(reply("Spieler nicht mehr verfügbar."));
                    } else if let Some(arena) = self.free() {
                        let c = self.invites.remove(index);
                        self.start(
                            arena,
                            Entry {
                                since: now,
                                players: vec![c.from, actor],
                                kit: c.kit,
                                ranked: false,
                            },
                            true,
                            now,
                            &mut out,
                        );
                    } else {
                        out.push(reply("Alle Arenen belegt. Bitte erneut versuchen."))
                    }
                } else {
                    out.push(reply("Keine passende Herausforderung."))
                }
            }
            _ => out.push(reply("Alle Practice-Befehle · /practice")),
        }
        out
    }

    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        let mut out = vec![];
        self.expire(now, &mut out);
        for (arena, slot) in self.arenas.iter_mut().enumerate() {
            let Some(m) = slot else { continue };
            if now.saturating_sub(m.start) >= LIMIT {
                out.push(m.end(arena, None));
                self.search.wake();
                for &p in &m.players {
                    out.push(Message(p, "Zeitlimit erreicht. Unentschieden.".into()))
                }
                *slot = None;
                continue;
            }
            let left = m.start.saturating_sub(now).div_ceil(SECOND);
            if left < m.seconds {
                m.seconds = left;
                for &p in &m.alive {
                    out.push(Action::Countdown(p, left as u8));
                    out.push(Message(
                        p,
                        if left == 0 {
                            "Los!".into()
                        } else {
                            format!("Start in {left}...")
                        },
                    ))
                }
            }
        }
        if self.search.due(now) {
            self.pair(now, &mut out)
        }
        out
    }
    fn finish(&mut self, id: i32, offline: bool) -> Vec<Action> {
        let mut out = vec![];
        self.clear(id, &mut out);
        let Some(arena) = self.arena(id) else {
            return out;
        };
        let m = self.arenas[arena].as_mut().unwrap();
        if !m.alive.contains(&id) {
            return out;
        }
        m.alive.retain(|p| *p != id);
        let winner = m.alive[0];
        let team = m.side(winner);
        if m.alive.iter().any(|&p| m.side(p) != team) {
            if !offline {
                out.push(Action::Eliminated(id));
                out.push(Message(id, "Ausgeschieden. Du schaust jetzt zu.".into()));
            }
            return out;
        }
        out.extend(self.complete(arena, winner, offline.then_some(id)));
        out
    }
    fn complete(&mut self, arena: usize, winner: i32, absent: Option<i32>) -> Vec<Action> {
        let m = self.arenas[arena].take().unwrap();
        let team = m.side(winner);
        let mut out = vec![m.end(arena, Some(winner))];
        self.search.wake();
        if absent.is_none()
            && m.ranked
            && let [a, b] = m.players[..]
        {
            self.search.remember(a, b)
        }
        if absent.is_none()
            && let [a, b] = m.players[..]
        {
            self.last.insert(a, (b, m.kit));
            self.last.insert(b, (a, m.kit));
        }
        for &p in &m.players {
            if absent == Some(p) {
                continue;
            }
            out.push(Message(
                p,
                if m.side(p) == team {
                    "Du hast gewonnen!".into()
                } else {
                    "Du hast verloren.".into()
                },
            ))
        }
        out
    }
    pub fn death(&mut self, id: i32) -> Vec<Action> {
        if self.respawns(id) {
            return vec![Action::Respawn(id)];
        }
        self.finish(id, false)
    }
    pub fn disconnect(&mut self, id: i32) -> Vec<Action> {
        let mut out = self.finish(id, true);
        self.leave_party(id, &mut out);
        self.names.remove(&id);
        self.search.forget(id);
        self.votes.remove(&id);
        self.last.retain(|&p, (other, _)| p != id && *other != id);
        out
    }
    pub fn reset(&mut self) -> Vec<Action> {
        let out = self
            .arenas
            .iter()
            .enumerate()
            .filter_map(|(arena, slot)| Some(slot.as_ref()?.end(arena, None)))
            .collect();
        *self = Self::default();
        out
    }
}
/// Read-only match metadata. The start tick includes the three-second countdown.
pub struct MatchInfo {
    pub players: Vec<i32>,
    pub kit: Kit,
    pub map: usize,
    pub teams: bool,
    pub ranked: bool,
    pub start: u64,
}

impl Practice {
    pub fn match_info(&self, slot: usize) -> Option<MatchInfo> {
        let m = self.arenas.get(slot)?.as_ref()?;
        Some(MatchInfo {
            players: m.players.clone(),
            kit: m.kit,
            map: m.map,
            teams: m.teams,
            ranked: m.ranked,
            start: m.start,
        })
    }

    pub fn queued_players(&self) -> impl Iterator<Item = (i32, Kit, bool)> + '_ {
        self.waiting
            .iter()
            .flat_map(|e| e.players.iter().map(|&id| (id, e.kit, e.ranked)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(pr: &mut Practice, id: i32, line: &str) -> Vec<Action> {
        let players: Vec<_> = (1..=12).map(|p| (p, format!("P{p}"))).collect();
        pr.command(id, line, &players, 0)
    }
    #[test]
    fn titles_match_the_fight_gate_once_per_second() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue classic");
        let start = cmd(&mut p, 2, "queue classic");
        for id in [1, 2] {
            assert!(start.contains(&Action::Countdown(id, 3)))
        }
        for t in 1..=61 {
            let actions = p.tick(t);
            for id in [1, 2] {
                let count = actions
                    .iter()
                    .filter(|a| matches!(a,Action::Countdown(player,_) if *player==id))
                    .count();
                if t % 20 == 0 {
                    assert_eq!(count, 1);
                    assert!(actions.contains(&Action::Countdown(id, 3 - (t / 20) as u8)))
                } else {
                    assert_eq!(count, 0)
                }
                assert_eq!(p.fighting(id), t >= 60);
            }
        }
    }
    #[test]
    fn totals_match_all_queue_buckets() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue classic");
        cmd(&mut p, 2, "queue classic");
        cmd(&mut p, 3, "queue ranked sumo");
        assert_eq!(p.totals(), (1, 2));
        let totals = Kit::ALL
            .into_iter()
            .flat_map(|k| [p.counts(k, false), p.counts(k, true)])
            .fold((0, 0), |(a, b), (c, d)| (a + c, b + d));
        assert_eq!(p.totals(), totals);
    }
    #[test]
    fn reserved_podium_cannot_receive_another_match() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue classic");
        cmd(&mut p, 2, "queue classic");
        p.tick(60);
        p.death(1);
        p.hold_podium(0);
        assert_eq!(p.free(), Some(1));
        assert!(!p.can_hit(1, 2));
        p.release_podium(0);
        assert_eq!(p.free(), Some(0));
    }
    #[test]
    fn building_only_during_active_build_uhc() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue builduhc");
        cmd(&mut p, 2, "queue classic");
        cmd(&mut p, 3, "queue BuildUHC");
        assert!(!p.building(1));
        p.tick(60);
        assert!(p.building(1) && p.building(3) && !p.building(2));
        p.death(1);
        assert!(!p.building(3));
        cmd(&mut p, 2, "leave");
        cmd(&mut p, 2, "duel P3 builduhc");
        cmd(&mut p, 3, "accept");
        p.tick(60);
        assert!(p.building(2));
    }
    #[test]
    fn fifo_is_per_kit_and_rotates() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue combo");
        cmd(&mut p, 2, "queue");
        cmd(&mut p, 3, "queue classic");
        assert_eq!(p.arena(1), None);
        assert_eq!(p.arena(2), Some(0));
        assert_eq!(p.arena(3), Some(0));
        cmd(&mut p, 4, "queue combo");
        assert_eq!(p.arena(1), Some(1));
        assert!(!p.fighting(4));
        p.tick(59);
        assert!(!p.fighting(4));
        p.tick(60);
        assert!(p.fighting(4));
        assert!(p.tick(60).is_empty());
        assert!(matches!(
            p.death(1).first(),
            Some(End {
                arena: 1,
                winner: Some(4),
                ..
            })
        ));
        assert_eq!(p.arena(4), None);
        assert!(p.death(4).is_empty());
        assert!(p.fighting(3));
        p.tick(LIMIT + COUNTDOWN);
        assert_eq!(p.arena(2), None);
    }
    #[test]
    fn full_pool_reuses_freed_arena_in_order() {
        let mut p = Practice::default();
        let players: Vec<_> = (1..=66).map(|p| (p, p.to_string())).collect();
        for id in 1..=66 {
            p.command(id, "queue", &players, 0);
        }
        assert!(p.queued(65));
        assert_eq!(p.arena(64), Some(31));
        p.disconnect(3);
        assert!(matches!(p.tick(1).first(), Some(Start { arena: 1, .. })));
        assert_eq!(p.arena(66), Some(1));
        assert_eq!(p.reset().len(), 32);
        assert!(p.tick(100).is_empty());
    }
    #[test]
    fn duel_aliases_select_only_the_named_active_invitation() {
        let mut p = Practice::default();
        let invite = cmd(&mut p, 1, "duel p2 builduhc");
        assert!(invite.contains(&Action::Invitation {
            to: 2,
            from: "P1".into(),
            kit: Kit::BuildUhc,
        }));
        cmd(&mut p, 3, "duel P2");
        cmd(&mut p, 4, "duel accept P1");
        cmd(&mut p, 2, "duel accept");
        assert_eq!(p.invites.len(), 2);
        cmd(&mut p, 2, "duel deny p3");
        assert_eq!(p.challenge_from(2), Some(1));
        assert!(matches!(
            cmd(&mut p, 2, "duel ACCEPT p1").first(),
            Some(Start {
                kit: Kit::BuildUhc,
                ranked: false,
                ..
            })
        ));
        cmd(&mut p, 2, "leave");
        cmd(&mut p, 2, "accept p1");
        assert!(p.arena(2).is_none());
        cmd(&mut p, 1, "duel P2");
        p.tick(INVITE);
        cmd(&mut p, 2, "duel accept P1");
        assert!(p.arena(2).is_none());
    }

    #[test]
    fn challenge_is_targeted_and_single_use() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "duel P1");
        cmd(&mut p, 1, "duel P2 invalid");
        assert!(p.invites.is_empty());
        cmd(&mut p, 1, "duel p2 NoDebuff");
        cmd(&mut p, 3, "duel P2");
        cmd(&mut p, 4, "accept P1");
        cmd(&mut p, 2, "accept");
        assert_eq!(p.arena(2), None);
        cmd(&mut p, 2, "deny p3");
        assert!(matches!(
            cmd(&mut p, 2, "accept").first(),
            Some(Start {
                arena: 0,
                kit: Kit::NoDebuff,
                ..
            })
        ));
        assert!(p.invites.is_empty());
        assert!(matches!(
            cmd(&mut p, 2, "leave").first(),
            Some(End {
                arena: 0,
                winner: Some(1),
                ..
            })
        ));
        cmd(&mut p, 2, "accept p1");
        assert_eq!(p.arena(2), None);
    }
    #[test]
    fn queued_connection_absent_from_roster_cannot_match() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue");
        p.command(2, "queue", &[(2, "P2".into())], 1);
        assert_eq!(p.arena(2), None);
        assert!(!p.queued(1));
        assert!(p.queued(2));
    }

    #[test]
    fn stale_requests_never_start_games() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "duel p2");
        p.tick(INVITE);
        cmd(&mut p, 2, "accept");
        assert_eq!(p.arena(2), None);
        cmd(&mut p, 1, "duel p2");
        p.disconnect(1);
        assert!(p.invites.is_empty());
        cmd(&mut p, 2, "queue");
        cmd(&mut p, 2, "queue");
        assert_eq!(p.waiting.len(), 1);
        cmd(&mut p, 2, "leave");
        cmd(&mut p, 3, "queue");
        assert_eq!(p.arena(3), None);
    }

    #[test]
    fn ranked_and_vote_and_unranked_rematch() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "ranked classic");
        cmd(&mut p, 2, "queue classic");
        assert_eq!(p.counts(Kit::Classic, true), (1, 0));
        cmd(&mut p, 1, "vote Ember");
        cmd(&mut p, 3, "queue classic ranked");
        assert_eq!(p.map(3), Some(5));
        assert_eq!(p.counts(Kit::Classic, true), (0, 2));
        p.death(1);
        cmd(&mut p, 1, "rematch");
        assert_eq!(p.challenge_from(3), Some(1));
        cmd(&mut p, 3, "accept");
        assert_eq!(p.counts(Kit::Classic, false), (1, 2));
    }
    fn add(p: &mut Practice, from: i32, to: i32) {
        cmd(p, from, &format!("party invite P{to}"));
        cmd(p, to, "party accept");
    }
    #[test]
    fn two_parties_match_and_eliminated_players_wait() {
        let mut p = Practice::default();
        add(&mut p, 1, 2);
        add(&mut p, 3, 4);
        cmd(&mut p, 1, "party 2v2");
        cmd(&mut p, 3, "party 2v2");
        assert!(!p.can_hit(1, 3));
        p.tick(60);
        assert!(p.can_hit(1, 3));
        assert!(!p.can_hit(1, 2));
        assert!(p.death(2).contains(&Action::Eliminated(2)));
        assert!(!p.can_hit(2, 3));
        assert!(!p.fighting(2));
        assert_eq!(p.arena(2), Some(0));
        assert!(matches!(
            p.disconnect(1).first(),
            Some(End {
                winner: Some(3),
                ..
            })
        ));
        assert_eq!(p.parties[&2], vec![2]);
    }
    #[test]
    fn ffa_has_no_team_protection() {
        let mut p = Practice::default();
        add(&mut p, 1, 2);
        add(&mut p, 1, 3);
        cmd(&mut p, 1, "party ffa builduhc");
        p.tick(60);
        assert_eq!(p.map(1), Some(3));
        assert!(p.can_hit(1, 3));
        p.death(1);
        assert!(p.fighting(3));
        p.death(2);
        assert!(!p.fighting(3));
    }
}
