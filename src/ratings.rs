//! Practice's persistent records use stable profile keys. Display names can change.
use obsidian_practice::Kit;
use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use std::path::Path;

const INITIAL: i32 = 1000;
pub const PLACEMENTS: u32 = 5;

pub fn tier(elo: i32) -> &'static str {
    match elo {
        2300.. => "Obsidian",
        2100.. => "Grandmaster",
        1900.. => "Master",
        1700.. => "Diamond",
        1500.. => "Platinum",
        1300.. => "Gold",
        1100.. => "Silver",
        900.. => "Bronze",
        _ => "Iron",
    }
}

fn standing(elo: i32, games: u32) -> String {
    if games < PLACEMENTS {
        format!("Platzierung {games}/{PLACEMENTS}")
    } else {
        tier(elo).into()
    }
}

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
CREATE TABLE IF NOT EXISTS game_replays(game INTEGER PRIMARY KEY REFERENCES games, replay TEXT NOT NULL);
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

#[path = "database.rs"]
mod database;
pub(super) use database::{Game, Query};

pub struct Ratings(
    Connection,
    u64,
    std::cell::OnceCell<String>,
    Option<database::Worker>,
);

// Keep the familiar stats table as the active ladder so old profiles, game
// IDs and layouts require no table rebuild. A rotation moves all kit totals
// into the archive, leaving the complete match ledger in place.
const SEASONS:&str="
CREATE TABLE IF NOT EXISTS seasons (
    id INTEGER PRIMARY KEY, opened TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    closed TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS only_open_season ON seasons((1)) WHERE closed IS NULL;
INSERT INTO seasons(id,opened)
    SELECT 1,coalesce((SELECT MIN(played_at) FROM games),CURRENT_TIMESTAMP)
    WHERE NOT EXISTS(SELECT 1 FROM seasons);
CREATE TABLE IF NOT EXISTS season_archive (
    season INTEGER NOT NULL REFERENCES seasons(id),profile TEXT NOT NULL REFERENCES players(profile),
    kit TEXT NOT NULL, elo INTEGER NOT NULL, ranked_games INTEGER NOT NULL,
    wins INTEGER NOT NULL, losses INTEGER NOT NULL, draws INTEGER NOT NULL,
    streak INTEGER NOT NULL,best INTEGER NOT NULL,hits INTEGER NOT NULL,damage REAL NOT NULL,
    ranked_streak INTEGER NOT NULL,ranked_best INTEGER NOT NULL,
    PRIMARY KEY (season,profile,kit)
);
CREATE TABLE IF NOT EXISTS season_rewards (
    profile TEXT NOT NULL, season INTEGER NOT NULL, kit TEXT NOT NULL,
    title TEXT NOT NULL, PRIMARY KEY (profile,season),
    FOREIGN KEY (season,profile,kit) REFERENCES season_archive(season,profile,kit)
);";

fn active(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("SELECT id FROM seasons WHERE closed IS NULL", [], |row| {
        row.get(0)
    })
}

fn migrate(db: &mut Connection) -> rusqlite::Result<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch(SCHEMA)?;
    tx.execute_batch(SEASONS)?;
    let exists = |table: &str, column: &str| -> rusqlite::Result<bool> {
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?) WHERE name=?)",
            [table, column],
            |r| r.get(0),
        )
    };
    if !exists("games", "season")? {
        tx.execute_batch("ALTER TABLE games ADD COLUMN season INTEGER NOT NULL DEFAULT 1;")?;
    }
    if !exists("stats", "ranked_streak")? {
        // Recreate ranked-only streaks once from the old results ledger.
        // A non-win starts a group; trailing draws/losses produce streak 0.
        tx.execute_batch(
            "
        ALTER TABLE stats ADD COLUMN ranked_streak INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE stats ADD COLUMN ranked_best INTEGER NOT NULL DEFAULT 0;
        WITH ordered AS (
            SELECT profile,kit,outcome,game,
            SUM(outcome<>1) OVER(PARTITION BY profile,kit ORDER BY game) AS run
            FROM results JOIN games ON games.id=results.game
            WHERE ranked=1 AND season=(SELECT id FROM seasons WHERE closed IS NULL)
        ), runs AS (
            SELECT profile,kit,run,SUM(outcome=1) AS wins FROM ordered GROUP BY profile,kit,run
        ), totals AS (
            SELECT profile,kit,wins,MAX(wins) OVER(PARTITION BY profile,kit) AS best,
            ROW_NUMBER() OVER(PARTITION BY profile,kit ORDER BY run DESC) AS position
            FROM runs
        )
        UPDATE stats SET ranked_streak=totals.wins, ranked_best=totals.best
        FROM totals WHERE totals.profile=stats.profile AND totals.kit=stats.kit AND position=1;
        ",
        )?;
    }
    active(&tx)?;
    tx.commit()
}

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
    pub(super) fn social_connection(&self) -> &Connection {
        &self.0
    }

    pub fn open() -> Result<Self, String> {
        std::fs::create_dir_all("worlds").map_err(|e| e.to_string())?;
        const PATH: &str = "worlds/practice.sqlite3";
        let mut main = Self::init(Connection::open(PATH).map_err(error)?)?;
        let background = Self::connection(Connection::open(PATH).map_err(error)?, 2000)?;
        main.3 = Some(database::Worker::start(background)?);
        Ok(main)
    }

    fn init(db: Connection) -> Result<Self, String> {
        let mut ratings = Self::connection(db, 25)?;
        migrate(&mut ratings.0).map_err(error)?;
        Ok(ratings)
    }

    fn connection(db: Connection, timeout_ms: u64) -> Result<Self, String> {
        db.busy_timeout(std::time::Duration::from_millis(timeout_ms))
            .map_err(error)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;",
        )
        .map_err(error)?;
        Ok(Self(db, 0, Default::default(), None))
    }

    pub fn backup(&self, path: &Path) -> Result<(), String> {
        self.flush()?;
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

    fn invalidate_hud(&mut self) {
        self.1 = self.1.wrapping_add(1);
        self.2.take();
    }
    pub fn revision(&self) -> u64 {
        self.1
    }
    pub fn leaderboard(&self) -> &str {
        self.2.get_or_init(|| {
            self.top(Kit::Classic)
                .into_iter()
                .take(3)
                .enumerate()
                .map(|(index, line)| {
                    let Some((name, stats)) = line.split_once(" | classic | ") else {
                        return line;
                    };
                    let elo = stats.split(" | ").next().unwrap_or_default();
                    let color = ["§6", "§f", "§c"][index];
                    format!("{color}{name} §8• §b{elo}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
    }
    pub fn hud_stats(&self, key: &str, kit: Kit) -> Option<(i32, u32)> {
        let read = || -> rusqlite::Result<_> {
            self.0
                .prepare_cached("SELECT elo,ranked_games FROM stats WHERE profile=? AND kit=?")?
                .query_row([key, kit.name()], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()
        };
        match read() {
            Ok(value) => Some(value.unwrap_or((INITIAL, 0))),
            Err(e) => {
                eprintln!("{}", error(e));
                None
            }
        }
    }
    pub fn elo(&self, key: &str, kit: Kit) -> i32 {
        rating(&self.0, key, kit).unwrap_or_else(|e| {
            eprintln!("{}", error(e));
            INITIAL
        })
    }

    pub fn games(&self, key: &str, kit: Kit) -> u32 {
        self.0
            .query_row(
                "SELECT ranked_games FROM stats WHERE profile=? AND kit=?",
                [key, kit.name()],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or_else(|e| {
                eprintln!("{}", error(e));
                None
            })
            .unwrap_or(0)
    }

    pub fn season(&self) -> String {
        active(&self.0)
            .map(|id| format!("Saison {id}"))
            .unwrap_or_else(|e| {
                eprintln!("{}", error(e));
                "Saison momentan nicht verfügbar.".into()
            })
    }

    pub fn rotate(&mut self) -> Result<String, String> {
        self.flush()?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(error)?;
        let season = active(&tx).map_err(error)?;
        let next = season.checked_add(1).ok_or("Ungültige Saisonnummer")?;
        tx.execute("INSERT INTO season_archive
            (season,profile,kit,elo,ranked_games,wins,losses,draws,streak,best,hits,damage,ranked_streak,ranked_best)
            SELECT ?,profile,kit,elo,ranked_games,wins,losses,draws,streak,best,hits,damage,ranked_streak,ranked_best FROM stats",
            [season]).map_err(error)?;
        // One permanent title per profile. Resolve identical final ratings by
        // the number of ranked games and then by kit name.
        let mut count = 0;
        {
            let mut query = tx
                .prepare(
                    "SELECT profile,kit,elo FROM (
                SELECT profile,kit,elo,ROW_NUMBER() OVER(
                    PARTITION BY profile ORDER BY elo DESC,ranked_games DESC,kit) AS position
                FROM stats WHERE ranked_games>=?
            ) WHERE position=1",
                )
                .map_err(error)?;
            let mut reward = tx
                .prepare("INSERT INTO season_rewards(profile,season,kit,title) VALUES(?,?,?,?)")
                .map_err(error)?;
            let mut rows = query.query([PLACEMENTS]).map_err(error)?;
            while let Some(row) = rows.next().map_err(error)? {
                let profile: String = row.get(0).map_err(error)?;
                let kit: String = row.get(1).map_err(error)?;
                let elo: i32 = row.get(2).map_err(error)?;
                let title = format!("S{season} {} · {kit}", tier(elo));
                count += reward
                    .execute(params![profile, season, kit, title])
                    .map_err(error)?;
            }
        }
        tx.execute(
            "UPDATE seasons SET closed=CURRENT_TIMESTAMP WHERE id=?",
            [season],
        )
        .map_err(error)?;
        tx.execute("INSERT INTO seasons(id) VALUES(?)", [next])
            .map_err(error)?;
        tx.execute("DELETE FROM stats", []).map_err(error)?;
        tx.commit().map_err(error)?;
        self.invalidate_hud();
        Ok(format!(
            "Saison {next} gestartet. {count} Titel verliehen. Alle Kits starten bei {INITIAL} Elo."
        ))
    }

    pub fn title(&self, key: &str) -> Option<String> {
        self.0
            .query_row(
                "SELECT title FROM season_rewards WHERE profile=? ORDER BY season DESC LIMIT 1",
                [key],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or_else(|e| {
                eprintln!("{}", error(e));
                None
            })
    }

    pub fn rewards(&self, key: &str) -> Vec<String> {
        self.lines(
            "SELECT printf('%s | %d Elo | %d Ranked | Beste Ranked-Serie %d',
                r.title,a.elo,a.ranked_games,a.ranked_best)
            FROM season_rewards r JOIN season_archive a USING(profile,season,kit)
            WHERE r.profile=? ORDER BY r.season DESC LIMIT 20",
            [key],
            |r| r.get(0),
            "Noch keine Saisontitel. Spiele fünf Ranked-Duelle in einem Kit.",
        )
    }

    #[cfg(test)]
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
        self.record_with_replay(None, kit, ranked, players, winner, ticks, hits, damage)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn record_with_replay(
        &mut self,
        replay: Option<&str>,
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
            "INSERT INTO games(kit,ranked,ticks,season) VALUES(?,?,?,?)",
            params![kit.name(), ranked, ticks, active(&tx).map_err(error)?],
        )
        .map_err(error)?;
        let game = tx.last_insert_rowid();
        if let Some(id) = replay {
            tx.execute(
                "INSERT INTO game_replays(game,replay) VALUES(?,?)",
                params![game, id],
            )
            .map_err(error)?;
        }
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
            tx.execute("INSERT INTO stats(profile,kit,elo,ranked_games,wins,losses,draws,streak,best,hits,damage,ranked_streak,ranked_best)
                        VALUES(?1,?2,?3,?4,?5,?6,?7,?5,?5,?8,?9,?4*?5,?4*?5)
                        ON CONFLICT(profile,kit) DO UPDATE SET
                        elo=?3, ranked_games=ranked_games+?4,
                        wins=wins+?5, losses=losses+?6, draws=draws+?7,
                        streak=(streak+1)*?5, best=max(best,(streak+1)*?5),
                        ranked_streak=CASE WHEN ?4 THEN (ranked_streak+1)*?5 ELSE ranked_streak END,
                        ranked_best=max(ranked_best,(ranked_streak+1)*?4*?5),
                        hits=hits+?8, damage=damage+?9",
                        params![key,kit.name(),elo,ranked,result==1,result == -1,result==0,hits[i],damage[i]]).map_err(error)?;
        }
        tx.commit().map_err(error)?;
        self.invalidate_hud();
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
            self.0
                .prepare_cached(sql)?
                .query_map(params, fmt)?
                .collect()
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
        let mut lines=self.lines("SELECT printf('%s | %d Elo | %d Siege, %d Niederlagen, %d Remis | Serie %d (Bestwert %d) | %d Treffer, %.1f Schaden',
                    kit,elo,wins,losses,draws,streak,best,hits,damage),elo,ranked_games,ranked_streak,ranked_best
                    FROM stats WHERE profile=? ORDER BY kit",[key],|r|{
                        let games:u32=r.get(2)?;
                        Ok(format!("{}\n{} · {} Ranglistenspiele · Ranked-Serie {} (Bestwert {})",r.get::<_,String>(0)?,
                            standing(r.get(1)?,games), games,r.get::<_,u32>(3)?,r.get::<_,u32>(4)?))
                    },"Noch keine Duelle in dieser Saison.");
        if let Some(title) = self.title(key) {
            lines.push(format!("Titel | {title}"))
        }
        lines
    }

    pub fn trend(&self, key: &str, kit: Option<Kit>) -> Vec<String> {
        let filter = kit.map(Kit::name);
        let mut lines = vec![format!(
            "Entwicklung · {} · Bis zu 10 Spieltage der letzten 30 Tage (UTC)",
            filter.unwrap_or("Alle Kits")
        )];
        lines.extend(self.lines(
            "SELECT printf('%s | %d Siege, %d Niederlagen, %d Remis | %d Treffer, %.1f Schaden | %+d Elo',
             strftime('%d.%m.',g.played_at),sum(r.outcome=1),sum(r.outcome=-1),sum(r.outcome=0),
             sum(r.hits),sum(r.damage),sum(r.delta))
             FROM results r JOIN games g ON g.id=r.game
             WHERE r.profile=?1 AND (?2 IS NULL OR g.kit=?2) AND g.played_at>=datetime('now','start of day','-29 days')
             GROUP BY date(g.played_at) ORDER BY date(g.played_at) DESC LIMIT 10",
             params![key,filter],|r|r.get(0),"Keine Duelle in den letzten 30 Tagen."));
        lines
    }

    pub fn history(&self, key: &str) -> Vec<String> {
        self.lines("SELECT printf('%s UTC | %s %s gegen %s | %s (%+d Elo) | %d s, %d Treffer, %.1f Schaden | Saison %d | %d Elo',
                    substr(g.played_at,1,16),g.kit,CASE g.ranked WHEN 1 THEN 'Ranked' ELSE 'Unranked' END,
                    enemy.name,CASE me.outcome WHEN 1 THEN 'Sieg' WHEN -1 THEN 'Niederlage' ELSE 'Remis' END,
                    me.delta,g.ticks/20,me.hits,me.damage,g.season,me.elo_after) || COALESCE((SELECT ' · /replay ' || replay FROM game_replays WHERE game=g.id),'')
                    FROM results me JOIN games g ON g.id=me.game
                    JOIN results enemy ON enemy.game=me.game AND enemy.profile<>me.profile
                    WHERE me.profile=? ORDER BY me.game DESC LIMIT 5",[key],|r|r.get(0),"Noch keine Duelle gespielt.")
    }

    pub fn top(&self, kit: Kit) -> Vec<String> {
        let mut i = 0;
        self.lines(
            "SELECT players.name,stats.elo,ranked_games,ranked_streak FROM stats JOIN players USING(profile)
                    WHERE kit=? AND ranked_games>0 ORDER BY (ranked_games>=?) DESC,elo DESC,ranked_games DESC,profile LIMIT 10",
            params![kit.name(),PLACEMENTS],
            |r| {
                i += 1;
                Ok(format!(
                    "#{i} {} | {} | {} Elo | {} | Ranked-Serie {}",
                    r.get::<_, String>(0)?,
                    kit.name(),
                    r.get::<_, i32>(1)?,
                    standing(r.get(1)?,r.get(2)?),
                    r.get::<_, u32>(3)?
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

    fn play(db: &mut Ratings, kit: Kit, ranked: bool, winner: Option<usize>) {
        db.record(kit, ranked, DUO, winner, 180, [2, 3], [5., 7.])
            .unwrap();
    }

    #[test]
    fn trend_groups_recent_days_and_filters_by_player_and_kit() {
        let mut r = db();
        let k = Kit::Classic;
        play(&mut r, k, false, Some(0));
        r.0.execute("UPDATE games SET played_at=datetime('now','-30 days')", [])
            .unwrap();
        play(&mut r, k, false, None);
        r.0.execute(
            "UPDATE games SET played_at=datetime('now','-1 day') WHERE id=2",
            [],
        )
        .unwrap();
        play(&mut r, k, false, Some(0));
        play(&mut r, Kit::Combo, false, Some(1));
        let lines = r.trend("a", None);
        assert_eq!(lines.len(), 3);
        assert!(lines[1].contains("1 Siege, 1 Niederlagen, 0 Remis | 4 Treffer, 10.0 Schaden"));
        assert!(lines[2].contains("1 Remis"));
        assert!(r.trend("b", Some(k))[1].contains("0 Siege, 1 Niederlagen"));
    }
    #[test]
    fn hud_follows_committed_results_and_season_change() {
        let mut r = db();
        let k = Kit::Classic;
        assert_eq!(r.hud_stats("a", k), Some((INITIAL, 0)));
        let before = r.leaderboard().to_owned();
        let version = r.revision();
        play(&mut r, k, true, Some(0));
        assert_ne!(version, r.revision());
        assert!(r.leaderboard().contains("Alex"));
        assert_eq!(r.hud_stats("a", k), Some((r.elo("a", k), 1)));
        assert_eq!(r.hud_stats("a", Kit::Combo), Some((INITIAL, 0)));
        r.rotate().unwrap();
        assert_eq!(before, r.leaderboard());
        assert_eq!(r.hud_stats("a", k), Some((INITIAL, 0)));
    }
    #[test]
    fn tier_thresholds_are_inclusive_after_placement() {
        for (min, rank) in [
            (0, "Iron"),
            (900, "Bronze"),
            (1100, "Silver"),
            (1300, "Gold"),
            (1500, "Platinum"),
            (1700, "Diamond"),
            (1900, "Master"),
            (2100, "Grandmaster"),
            (2300, "Obsidian"),
        ] {
            assert_eq!(standing(min, 5), rank);
            assert_eq!(standing(min, 4), "Platzierung 4/5");
            if min > 0 {
                assert_ne!(tier(min - 1), rank);
            }
        }
    }

    #[test]
    fn placed_players_precede_provisional_and_casual_does_not_break_ranked_streak() {
        let mut r = db();
        let k = Kit::Classic;
        for _ in 0..4 {
            play(&mut r, k, true, Some(0));
        }
        play(&mut r, k, false, Some(1));
        assert_eq!(r.games("a", k), 4);
        assert_eq!(r.games("a", Kit::Combo), 0);
        assert!(r.top(k)[0].contains("Platzierung 4/5"));
        assert!(r.stats("a")[0].contains("Ranked-Serie 4"));
        play(&mut r, k, true, None);
        assert!(r.stats("a")[0].contains("Ranked-Serie 0 (Bestwert 4)"));
        r.record(
            k,
            true,
            [("x", "X"), ("y", "Y")],
            Some(0),
            100,
            [0; 2],
            [0.; 2],
        )
        .unwrap();
        let ladder = r.top(k);
        assert!(ladder[1].starts_with("#2 Steve"));
        assert!(ladder[2].contains("Platzierung 1/5"));
    }

    #[test]
    fn replay_link_is_bound_to_the_recorded_game() {
        let mut r = db();
        r.record_with_replay(
            Some("0123456789abcdef"),
            Kit::Classic,
            false,
            DUO,
            None,
            40,
            [0; 2],
            [0.; 2],
        )
        .unwrap();
        assert!(r.history("a")[0].contains("/replay 0123456789abcdef"));
    }
    #[test]
    fn rotation_archives_best_kit_only_and_preserves_history_and_layouts() {
        let mut r = db();
        let order: Vec<usize> = (0..36).rev().collect();
        r.save_layout("a", Kit::Combo, &order).unwrap();
        for _ in 0..5 {
            play(&mut r, Kit::Classic, true, Some(0));
            play(&mut r, Kit::Combo, true, Some(1));
        }
        r.record(
            Kit::Classic,
            true,
            [("x", "X"), ("y", "Y")],
            Some(0),
            100,
            [0; 2],
            [0.; 2],
        )
        .unwrap();
        assert!(r.rotate().unwrap().contains("Saison 2"));
        assert_eq!(r.elo("a", Kit::Classic), INITIAL);
        assert_eq!(r.games("a", Kit::Classic), 0);
        assert_eq!(r.load_layout("a", Kit::Combo), Some(order));
        assert!(r.title("a").unwrap().contains(Kit::Classic.name()));
        assert!(r.title("b").unwrap().contains(Kit::Combo.name()));
        assert_eq!(r.title("x"), None);
        assert_eq!(r.rewards("a").len(), 1);
        assert!(r.rewards("a")[0].contains("Beste Ranked-Serie 5"));
        assert!(r.history("a")[0].contains("Saison 1"));
        play(&mut r, Kit::Classic, true, Some(1));
        assert!(r.history("a")[0].contains("Saison 2"));
        assert!(r.stats("a")[0].contains("Serie 0 (Bestwert 0)"));
        for _ in 1..5 {
            play(&mut r, Kit::Classic, true, Some(1));
        }
        r.rotate().unwrap();
        let reopened = Ratings::init(r.0).unwrap();
        assert_eq!(reopened.season(), "Saison 3");
        assert!(reopened.rewards("a")[0].starts_with("S2 "));
        assert!(reopened.rewards("a")[1].starts_with("S1 "));
    }

    #[test]
    fn failed_rotation_does_not_lose_or_duplicate_rewards() {
        let mut r = db();
        for _ in 0..5 {
            play(&mut r, Kit::Classic, true, Some(1));
        }
        let ladder = r.top(Kit::Classic);
        r.0.execute_batch(
            "CREATE TRIGGER reject_reset BEFORE DELETE ON stats
            BEGIN SELECT RAISE(ABORT,'test'); END;",
        )
        .unwrap();
        assert!(r.rotate().is_err());
        assert_eq!(r.season(), "Saison 1");
        assert_eq!(r.top(Kit::Classic), ladder);
        assert!(r.title("b").is_none());
        r.0.execute_batch("DROP TRIGGER reject_reset;").unwrap();
        r.rotate().unwrap();
        assert_eq!(r.rewards("b").len(), 1);
    }

    #[test]
    fn migration_keeps_legacy_games_and_unrelated_tables() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(
            "CREATE TABLE unrelated(n INTEGER); INSERT INTO unrelated VALUES(42);
            INSERT INTO players VALUES('a','Alex'),('b','Steve');
            INSERT INTO stats(profile,kit,elo,ranked_games) VALUES('a','classic',1080,4);",
        )
        .unwrap();
        for (ranked, outcome) in [(true, 1), (false, -1), (true, 1), (true, 0), (true, 1)] {
            conn.execute(
                "INSERT INTO games(kit,ranked,ticks) VALUES('classic',?,20)",
                [ranked],
            )
            .unwrap();
            conn.execute("INSERT INTO results VALUES(?1,'a','Alex',?2,0,1080,1,1),(?1,'b','Steve',-?2,0,920,1,1)",
                params![conn.last_insert_rowid(),outcome]).unwrap();
        }
        let r = Ratings::init(conn).unwrap();
        let r = Ratings::init(r.0).unwrap();
        assert_eq!(r.elo("a", Kit::Classic), 1080);
        assert_eq!(r.games("a", Kit::Classic), 4);
        assert!(r.stats("a")[0].contains("Ranked-Serie 1 (Bestwert 2)"));
        assert!(r.history("a")[0].contains("Saison 1"));
        assert_eq!(
            r.0.query_row("SELECT n FROM unrelated", [], |row| row.get::<_, i32>(0))
                .unwrap(),
            42
        );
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
        let copy = Ratings(
            Connection::open(&path).unwrap(),
            0,
            Default::default(),
            None,
        );
        assert_eq!(copy.load_layout("a", k), Some(order));
        drop(copy);
        std::fs::remove_file(path).unwrap();
    }
}
