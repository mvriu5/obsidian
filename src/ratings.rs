//! Practice's persistent records use stable profile keys. Display names can change.
use obsidian_practice::Kit;
use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use std::path::Path;

const INITIAL: i32 = 1000;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS players (
    profile TEXT PRIMARY KEY, name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS stats (
    profile TEXT REFERENCES players, kit TEXT NOT NULL,
    elo INTEGER NOT NULL CHECK(elo >= 0),
    ranked_games INTEGER NOT NULL DEFAULT 0,
    wins INTEGER NOT NULL DEFAULT 0, losses INTEGER NOT NULL DEFAULT 0,
    draws INTEGER NOT NULL DEFAULT 0, streak INTEGER NOT NULL DEFAULT 0,
    best INTEGER NOT NULL DEFAULT 0,
    hits INTEGER NOT NULL DEFAULT 0, damage REAL NOT NULL DEFAULT 0,
    PRIMARY KEY (profile,kit)
);
CREATE INDEX IF NOT EXISTS ranking ON stats(kit,elo DESC,profile) WHERE ranked_games>0;
CREATE TABLE IF NOT EXISTS games (
    id INTEGER PRIMARY KEY, played_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    kit TEXT NOT NULL, ranked INTEGER NOT NULL, ticks INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS results (
    game INTEGER NOT NULL REFERENCES games, profile TEXT NOT NULL REFERENCES players,
    name TEXT NOT NULL, outcome INTEGER NOT NULL CHECK(outcome BETWEEN -1 AND 1),
    delta INTEGER NOT NULL, elo_after INTEGER NOT NULL, hits INTEGER NOT NULL,
    damage REAL NOT NULL, PRIMARY KEY (game,profile)
);
CREATE INDEX IF NOT EXISTS recent ON results(profile,game DESC);
CREATE TABLE IF NOT EXISTS layouts (
    profile TEXT NOT NULL, kit TEXT NOT NULL, slots BLOB NOT NULL CHECK(length(slots)=36),
    PRIMARY KEY(profile,kit)
);";

pub struct Ratings(Connection);

fn error(e: rusqlite::Error) -> String {
    format!("Practice SQLite: {e}")
}

fn rating(db: &Connection, key: &str, kit: Kit) -> rusqlite::Result<i32> {
    Ok(db
        .query_row(
            "SELECT elo FROM stats WHERE profile=? AND kit=?",
            [key, kit.name()],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(INITIAL))
}

fn valid_order(order: &[usize]) -> bool {
    order.len() == 36
        && order.iter().all(|&n| n < 36)
        && order.iter().fold(0u64, |bits, &n| bits | (1u64 << n)) == (1u64 << 36) - 1
}

impl Ratings {
    pub fn open() -> Result<Self, String> {
        std::fs::create_dir_all("worlds").map_err(|e| e.to_string())?;
        Self::init(Connection::open("worlds/practice.sqlite3").map_err(error)?)
    }

    fn init(db: Connection) -> Result<Self, String> {
        db.busy_timeout(std::time::Duration::from_millis(25))
            .map_err(error)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;",
        )
        .map_err(error)?;
        db.execute_batch(SCHEMA).map_err(error)?;
        Ok(Self(db))
    }

    pub fn backup(&self, path: &Path) -> Result<(), String> {
        if path.try_exists().map_err(|e| e.to_string())? {
            return Err("Diese Sicherung existiert bereits.".into());
        }
        let file = path
            .to_str()
            .filter(|s| !s.is_empty())
            .ok_or("Ungültiger Dateiname")?;
        self.0.execute("VACUUM INTO ?1", [file]).map_err(error)?;
        Ok(())
    }

    pub fn elo(&self, key: &str, kit: Kit) -> i32 {
        rating(&self.0, key, kit).unwrap_or_else(|e| {
            eprintln!("{}", error(e));
            INITIAL
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        kit: Kit,
        ranked: bool,
        players: [(&str, &str); 2],
        winner: Option<usize>,
        ticks: u64,
        hits: [u32; 2],
        damage: [f32; 2],
    ) -> Result<[i32; 2], String> {
        if winner.is_some_and(|i| i > 1)
            || players[0].0 == players[1].0
            || players
                .iter()
                .any(|(key, name)| key.is_empty() || name.is_empty())
            || damage.iter().any(|d| !d.is_finite() || *d < 0.)
        {
            return Err("Ungültiges Duellergebnis".into());
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(error)?;
        let a = rating(&tx, players[0].0, kit).map_err(error)?;
        let b = rating(&tx, players[1].0, kit).map_err(error)?;
        let outcome = match winner {
            Some(0) => 1,
            Some(_) => -1,
            None => 0,
        };
        let delta = if ranked {
            let expected = 1. / (1. + 10f64.powf(f64::from(b - a) / 400.));
            let actual = f64::from(1 + outcome) / 2.;
            // Transfer points symmetrically, even near the zero floor.
            ((32. * (actual - expected)).round() as i32).clamp(-a, b)
        } else {
            0
        };
        tx.execute(
            "INSERT INTO games(kit,ranked,ticks) VALUES(?,?,?)",
            params![kit.name(), ranked, ticks],
        )
        .map_err(error)?;
        let game = tx.last_insert_rowid();
        let deltas = [delta, -delta];
        for (i, (key, name)) in players.into_iter().enumerate() {
            let result = [outcome, -outcome][i];
            let elo = [a, b][i]
                .checked_add(deltas[i])
                .ok_or("Elo außerhalb des gültigen Bereichs")?;
            tx.execute("INSERT INTO players(profile,name) VALUES(?,?) ON CONFLICT(profile) DO UPDATE SET name=excluded.name",[key,name]).map_err(error)?;
            tx.execute(
                "INSERT INTO results(game,profile,name,outcome,delta,elo_after,hits,damage)
                        VALUES(?,?,?,?,?,?,?,?)",
                params![game, key, name, result, deltas[i], elo, hits[i], damage[i]],
            )
            .map_err(error)?;
            tx.execute("INSERT INTO stats(profile,kit,elo,ranked_games,wins,losses,draws,streak,best,hits,damage)
                        VALUES(?1,?2,?3,?4,?5,?6,?7,?5,?5,?8,?9)
                        ON CONFLICT(profile,kit) DO UPDATE SET
                        elo=?3, ranked_games=ranked_games+?4,
                        wins=wins+?5, losses=losses+?6, draws=draws+?7,
                        streak=(streak+1)*?5, best=max(best,(streak+1)*?5),
                        hits=hits+?8, damage=damage+?9",
                        params![key,kit.name(),elo,ranked,result==1,result == -1,result==0,hits[i],damage[i]]).map_err(error)?;
        }
        tx.commit().map_err(error)?;
        Ok(deltas)
    }

    fn lines(
        &self,
        sql: &str,
        params: impl Params,
        fmt: impl FnMut(&Row<'_>) -> rusqlite::Result<String>,
        empty: &str,
    ) -> Vec<String> {
        let query = || -> rusqlite::Result<Vec<String>> {
            self.0.prepare(sql)?.query_map(params, fmt)?.collect()
        };
        match query() {
            Ok(lines) if lines.is_empty() => vec![empty.into()],
            Ok(lines) => lines,
            Err(e) => {
                eprintln!("{}", error(e));
                vec!["Statistik momentan nicht verfügbar.".into()]
            }
        }
    }

    pub fn stats(&self, key: &str) -> Vec<String> {
        self.lines("SELECT printf('%s | %d Elo | %d Siege, %d Niederlagen, %d Remis | Serie %d (Bestwert %d) | %d Treffer, %.1f Schaden',
                    kit,elo,wins,losses,draws,streak,best,hits,damage)
                    FROM stats WHERE profile=? ORDER BY kit",[key],|r|r.get(0),"Noch keine Duelle gespielt.")
    }

    pub fn history(&self, key: &str) -> Vec<String> {
        self.lines("SELECT printf('%s UTC | %s %s gegen %s | %s (%+d Elo) | %d s, %d Treffer, %.1f Schaden',
                    substr(g.played_at,1,16),g.kit,CASE g.ranked WHEN 1 THEN 'Ranked' ELSE 'Unranked' END,
                    enemy.name,CASE me.outcome WHEN 1 THEN 'Sieg' WHEN -1 THEN 'Niederlage' ELSE 'Remis' END,
                    me.delta,g.ticks/20,me.hits,me.damage)
                    FROM results me JOIN games g ON g.id=me.game
                    JOIN results enemy ON enemy.game=me.game AND enemy.profile<>me.profile
                    WHERE me.profile=? ORDER BY me.game DESC LIMIT 5",[key],|r|r.get(0),"Noch keine Duelle gespielt.")
    }

    pub fn top(&self, kit: Kit) -> Vec<String> {
        let mut i = 0;
        self.lines(
            "SELECT players.name,stats.elo FROM stats JOIN players USING(profile)
                    WHERE kit=? AND ranked_games>0 ORDER BY elo DESC,profile LIMIT 10",
            [kit.name()],
            |r| {
                i += 1;
                Ok(format!(
                    "#{i} {} | {} | {} Elo",
                    r.get::<_, String>(0)?,
                    kit.name(),
                    r.get::<_, i32>(1)?
                ))
            },
            "Noch keine Ranglistenspiele in diesem Kit.",
        )
    }

    pub fn load_layout(&self, key: &str, kit: Kit) -> Option<Vec<usize>> {
        let raw: Vec<u8> = self
            .0
            .query_row(
                "SELECT slots FROM layouts WHERE profile=? AND kit=?",
                [key, kit.name()],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or_else(|e| {
                eprintln!("{}", error(e));
                None
            })?;
        let order: Vec<_> = raw.into_iter().map(usize::from).collect();
        valid_order(&order).then_some(order)
    }

    pub fn save_layout(&self, key: &str, kit: Kit, order: &[usize]) -> Result<(), String> {
        if !valid_order(order) {
            return Err("Ungültige Slotreihenfolge".into());
        }
        let raw: Vec<_> = order.iter().map(|&x| x as u8).collect();
        self.0
            .execute(
                "INSERT INTO layouts(profile,kit,slots) VALUES(?,?,?)
            ON CONFLICT(profile,kit) DO UPDATE SET slots=excluded.slots",
                params![key, kit.name(), raw],
            )
            .map_err(error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DUO: [(&str, &str); 2] = [("a", "Alex"), ("b", "Steve")];
    fn db() -> Ratings {
        Ratings::init(Connection::open_in_memory().unwrap()).unwrap()
    }
    #[test]
    fn ranked_and_casual_results_are_atomic_and_kit_specific() {
        let mut r = db();
        let k = Kit::Classic;
        assert_eq!(
            r.record(k, false, DUO, Some(0), 100, [2, 1], [7., 5.])
                .unwrap(),
            [0, 0]
        );
        assert!(!r.top(k)[0].contains("Alex"));
        assert_eq!(
            r.record(k, true, DUO, Some(0), 121, [3, 1], [10., 6.])
                .unwrap(),
            [16, -16]
        );
        assert_eq!(r.elo("a", k), 1016);
        assert_eq!(r.elo("a", Kit::Combo), 1000);
        assert_eq!(r.elo("b", k), 984);
        assert!(r.top(k)[0].contains("Alex"));
        assert!(r.stats("a")[0].contains("Serie 2"));
        assert!(r.history("a")[0].contains("Steve"));
        assert!(r.history("b")[0].contains("Niederlage"));
        r.record(k, true, DUO, None, 300, [0; 2], [0.; 2]).unwrap();
        assert!(r.stats("a")[0].contains("Serie 0 (Bestwert 2)"));
        assert_eq!(r.elo("a", k) + r.elo("b", k), 2000);
        let before = r.stats("a");
        r.0.execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON results WHEN NEW.profile='b' BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(
            r.record(k, true, DUO, Some(1), 310, [0; 2], [0.; 2])
                .is_err()
        );
        assert_eq!(r.stats("a"), before);
        assert_eq!(r.history("a").len(), 3);
    }

    #[test]
    fn layouts_survive_consistent_backup() {
        let r = db();
        let k = Kit::Classic;
        let order: Vec<_> = (0..36).rev().collect();
        r.save_layout("a", k, &order).unwrap();
        assert!(r.save_layout("a", k, &[0; 36]).is_err());
        assert!(r.save_layout("a", k, &[36; 36]).is_err());
        assert!(r.load_layout("b", k).is_none());
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "obsidian-test-{}-{unique}.sqlite3",
            std::process::id()
        ));
        r.backup(&path).unwrap();
        assert!(r.backup(&path).is_err());
        let copy = Ratings(Connection::open(&path).unwrap());
        assert_eq!(copy.load_layout("a", k), Some(order));
        drop(copy);
        std::fs::remove_file(path).unwrap();
    }
}
