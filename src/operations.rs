//! Host-owned timers continue even if the HTTP server is unavailable.
use super::{Metrics, Player, Runtime, STOP, dashboard_actions, storage};
use crate::console;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub(super) static RESTART: AtomicBool = AtomicBool::new(false);
const KINDS: [&str; 3] = ["save", "backup", "restart"];
const CONFIG: &str = "worlds/operations.json";
const MAX: u64 = 10080;

pub(super) struct Operations {
    intervals: [u64; 3],
    next: [Instant; 3],
    last: [String; 3],
    supervised: bool,
    storage: Value,
    scan: Option<mpsc::Receiver<Value>>,
    refresh: Instant,
}

fn interval(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}
fn read_intervals(bytes: &[u8]) -> Result<[u64; 3], String> {
    let value = serde_json::from_slice::<[u64; 3]>(bytes).map_err(|e| e.to_string())?;
    if value.iter().any(|v| *v > MAX) {
        return Err("Ungültiges Aufgabenintervall.".into());
    }
    Ok(value)
}
impl Operations {
    pub(super) fn open() -> Self {
        let now = Instant::now();
        let intervals = match fs::read(CONFIG) {
            Ok(raw) => read_intervals(&raw).unwrap_or_else(|e| {
                console::log("TASK", &e);
                [0; 3]
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => [0; 3],
            Err(e) => {
                console::log("TASK", &e.to_string());
                [0; 3]
            }
        };
        Self {
            intervals,
            next: intervals.map(|v| now + interval(v)),
            last: Default::default(),
            supervised: std::env::var("OBSIDIAN_SUPERVISED").as_deref() == Ok("1"),
            storage: json!({"updated":0,"error":""}),
            scan: None,
            refresh: now,
        }
    }
    pub(super) fn configure(&mut self, v: &Value) -> Result<String, String> {
        let i = KINDS
            .iter()
            .position(|k| v["kind"] == *k)
            .ok_or("Unbekannte Aufgabe.")?;
        let minutes = v["minutes"]
            .as_u64()
            .filter(|v| *v <= MAX)
            .ok_or("Intervall 0 bis 10080 Minuten.")?;
        if i == 2 && minutes > 0 && !self.supervised {
            return Err("Neustart benötigt Start.cmd.".into());
        }
        let mut next = self.intervals;
        next[i] = minutes;
        fs::create_dir_all("worlds").map_err(|e| e.to_string())?;
        storage::atomic(
            Path::new(CONFIG),
            &serde_json::to_vec(&next).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        self.intervals = next;
        self.next[i] = Instant::now() + interval(minutes);
        self.last[i].clear();
        Ok(if minutes == 0 {
            "Aufgabe deaktiviert."
        } else {
            "Aufgabe gespeichert."
        }
        .into())
    }
    pub(super) fn restart(&self, players: &[Player], rt: &mut Runtime) -> Result<String, String> {
        if !self.supervised {
            return Err("Für Neustarts mit Start.cmd starten.".into());
        }
        if !rt.matches.is_empty()
            || !rt.finishes.is_empty()
            || players.iter().any(|a| rt.practice.queued(a.id))
        {
            return Err("Zuerst Matches und Warteschlangen beenden.".into());
        }
        rt.persist(players)?;
        RESTART.store(true, Relaxed);
        STOP.store(true, Relaxed);
        Ok("Neustart angefordert.".into())
    }
    pub(super) fn tick(&mut self, players: &mut [Player], rt: &mut Runtime, m: &Metrics) {
        let now = Instant::now();
        for (i, kind) in KINDS.iter().enumerate() {
            if self.intervals[i] == 0 || now < self.next[i] || STOP.load(Relaxed) {
                continue;
            }
            // Wait for an empty server, including idle lobby visitors.
            if i == 2
                && (!players.is_empty()
                    || !self.supervised
                    || !rt.matches.is_empty()
                    || !rt.finishes.is_empty())
            {
                self.next[i] = now + Duration::from_secs(30);
                self.last[i] = if self.supervised {
                    "Wartet auf leeren Server"
                } else {
                    "Start.cmd erforderlich"
                }
                .into();
                continue;
            }
            let result = if i == 2 {
                self.restart(players, rt)
            } else {
                dashboard_actions::run(&json!({"action":kind}), players, rt, m)
            };
            self.next[i] = Instant::now() + interval(self.intervals[i]);
            self.last[i] = match result {
                Ok(msg) => msg,
                Err(e) => format!("Fehler: {e}"),
            };
            console::log("TASK", &format!("{} · {}", kind, self.last[i]));
            self.refresh = now;
            break;
        }
    }
    pub(super) fn snapshot(&mut self) -> Value {
        let now = Instant::now();
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(value) => {
                    self.storage = value;
                    self.scan = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.storage["error"] = json!("Datenscan abgebrochen.");
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.scan.is_none() && now >= self.refresh {
            let (tx, rx) = mpsc::sync_channel(1);
            if let Err(e) = std::thread::Builder::new()
                .name("storage-summary".into())
                .spawn(move || {
                    let _ = tx.send(storage_summary());
                })
            {
                self.storage["error"] = json!(e.to_string());
            } else {
                self.scan = Some(rx);
            }
            self.refresh = now + Duration::from_secs(30);
        }
        let tasks:Vec<_>=KINDS.iter().enumerate().map(|(i,k)|json!({"kind":k,"minutes":self.intervals[i],"remaining":self.next[i].saturating_duration_since(now).as_secs(),"last":self.last[i]})).collect();
        json!({"supervised":self.supervised,"tasks":tasks,"storage":self.storage})
    }
}

fn total_bytes(root: &Path, depth: u8) -> std::io::Result<u64> {
    if depth == 0 {
        return Err(std::io::Error::other("Verzeichnis zu tief"));
    }
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Ok(0);
        }
    }
    if meta.is_symlink() {
        return Ok(0);
    }
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Ok(0);
    }
    let mut size = 0u64;
    for entry in fs::read_dir(root)? {
        size = size.saturating_add(total_bytes(&entry?.path(), depth - 1)?);
    }
    Ok(size)
}
fn storage_summary() -> Value {
    let mut value = json!({"profiles":0,"games":0,"seasons":0,"backups":0,"updated":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),"error":""});
    for (field, path) in [
        ("worldBytes", "worlds"),
        ("moderationBytes", "worlds/moderation.sqlite3"),
        ("replayBytes", "worlds/replays"),
        ("metricBytes", "dashboard-metrics.sqlite3"),
        ("backupsBytes", "backups"),
        ("databaseBytes", "worlds/practice.sqlite3"),
    ] {
        match total_bytes(Path::new(path), 32) {
            Ok(n) => value[field] = json!(n),
            Err(e) => value["error"] = json!(e.to_string()),
        }
    }
    if let Ok(files) = fs::read_dir("backups") {
        value["backups"] = json!(
            files
                .flatten()
                .filter(|d| d.file_type().is_ok_and(|t| t.is_dir())
                    && !d.file_name().to_string_lossy().starts_with('.')
                    && d.path().join("manifest.json").is_file())
                .count()
        )
    }
    if value["databaseBytes"].as_u64().unwrap_or_default() > 0 {
        let read = || -> rusqlite::Result<[u64; 3]> {
            let conn = rusqlite::Connection::open_with_flags(
                "worlds/practice.sqlite3",
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            conn.busy_timeout(Duration::from_millis(100))?;
            conn.query_row("SELECT (SELECT COUNT(*) FROM players),(SELECT COUNT(*) FROM games),(SELECT COUNT(*) FROM seasons)",[],|r|Ok([r.get(0)?,r.get(1)?,r.get(2)?]))
        };
        match read() {
            Ok([profiles, games, seasons]) => {
                value["profiles"] = json!(profiles);
                value["games"] = json!(games);
                value["seasons"] = json!(seasons)
            }
            Err(e) => value["error"] = json!(e.to_string()),
        }
    }
    value
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_saved_schedule() {
        assert_eq!(read_intervals(b"[1,0,10080]").unwrap(), [1, 0, 10080]);
        for raw in ["[0,0,10081]", "[-1,0,1]", "[1]", "null", "[1,2,3,4]"] {
            assert!(read_intervals(raw.as_bytes()).is_err())
        }
    }
}
