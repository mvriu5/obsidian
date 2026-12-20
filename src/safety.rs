//! Startup checks and simulation heartbeat. No gameplay locks or mutable player data
//! are touched from the watchdog or panic hook.
use rusqlite::{Connection, OpenFlags};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const DATABASES: [&str; 3] = [
    "worlds/practice.sqlite3",
    "worlds/moderation.sqlite3",
    "dashboard-metrics.sqlite3",
];
// Backups omit transient *.tmp files, including this live OS lock.
const LOCK: &str = "worlds/.obsidian-session.tmp";
static START: OnceLock<Instant> = OnceLock::new();
static LAST: AtomicU64 = AtomicU64::new(0);
static TICK: AtomicU64 = AtomicU64::new(0);
static PLAYERS: AtomicUsize = AtomicUsize::new(0);
static PHASE: Mutex<&'static str> = Mutex::new("startup");

fn milliseconds() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn phase(name: &'static str) {
    if let Ok(mut phase) = PHASE.try_lock() {
        *phase = name
    }
}
pub(crate) fn heartbeat(tick: u64, players: usize, name: &'static str) {
    phase(name);
    TICK.store(tick, Relaxed);
    PLAYERS.store(players, Relaxed);
    LAST.store(milliseconds(), Relaxed);
}
pub(crate) fn diagnostic() -> String {
    let phase = PHASE.try_lock().map(|p| *p).unwrap_or("unknown");
    let now = milliseconds();
    format!(
        "pid={} phase={phase} tick={} players={} tick_age_ms={} uptime_ms={now} packets={}",
        std::process::id(),
        TICK.load(Relaxed),
        PLAYERS.load(Relaxed),
        now.saturating_sub(LAST.load(Relaxed)),
        crate::PACKETS.load(Relaxed)
    )
}

fn record(event: &str) {
    let data = format!(
        "Obsidian {} | {event}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        diagnostic()
    );
    eprintln!("{data}");
    if let Err(e) = fs::create_dir_all("crash-reports").and_then(|_| {
        fs::write(
            format!(
                "crash-reports/watchdog-{}-{}.txt",
                timestamp(),
                std::process::id()
            ),
            data,
        )
    }) {
        eprintln!("Watchdog report: {e}");
    }
}

#[derive(Default)]
struct Stall {
    warned: bool,
    stopping: bool,
}
impl Stall {
    fn transition(&mut self, age: u64) -> Option<&'static str> {
        if age >= 60_000 && !self.stopping {
            self.stopping = true;
            return Some("stall-stop");
        }
        if age >= 10_000 && !self.warned && !self.stopping {
            self.warned = true;
            return Some("stall-warning");
        }
        if age < 10_000 && self.warned && !self.stopping {
            self.warned = false;
            return Some("resumed");
        }
        None
    }
}
/// Dropping the sender disconnects the watchdog immediately on arena exit.
#[must_use]
pub(crate) fn watchdog() -> mpsc::Sender<()> {
    let (tx, rx) = mpsc::channel();
    LAST.store(milliseconds(), Relaxed);
    std::thread::Builder::new()
        .name("tick-watchdog".into())
        .spawn(move || {
            let mut stall = Stall::default();
            while let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_secs(1))
            {
                if crate::STOP.load(Relaxed) {
                    break;
                }
                let age = milliseconds().saturating_sub(LAST.load(Relaxed));
                match stall.transition(age) {
                    Some("stall-stop") => {
                        crate::STOP.store(true, Relaxed);
                        record("tick stalled for 60 seconds, requesting clean shutdown");
                        break;
                    }
                    Some("resumed") => eprintln!("Watchdog: simulation resumed"),
                    Some(_) => {
                        crate::alerts::notify(crate::alerts::Event::Stall);
                        record("tick stalled for 10 seconds")
                    }
                    None => {}
                }
            }
        })
        .expect("start tick watchdog");
    tx
}

fn regular(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other(format!(
            "Expected regular file: {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
pub(crate) fn preflight() -> io::Result<()> {
    fs::create_dir_all("worlds")?;
    if !fs::symlink_metadata("worlds")?.is_dir() {
        return Err(io::Error::other("Invalid worlds directory"));
    }
    for path in DATABASES.into_iter().chain([LOCK, "permissions.toml"]) {
        regular(Path::new(path))?;
    }
    Ok(())
}
pub(crate) fn check_db(path: &Path) -> io::Result<()> {
    let check = || -> rusqlite::Result<bool> {
        // Opening without CREATE allows SQLite to finish a hot journal without
        // masking a missing database by creating a new one.
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(2))?;
        let status: String = db.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
        let foreign_key_error = db.prepare("PRAGMA foreign_key_check")?.exists([])?;
        Ok(status == "ok" && !foreign_key_error)
    };
    if fs::metadata(path)?.len() == 0
        || !check().map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?
    {
        return Err(io::Error::other(format!(
            "Database integrity check failed for {}. Preserve the original and restore a verified backup.",
            path.display()
        )));
    }
    Ok(())
}
pub(crate) struct Session(File);
pub(crate) fn session() -> io::Result<Session> {
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(LOCK)?;
    file.try_lock().map_err(|e| {
        io::Error::other(format!(
            "Cannot lock worlds directory, check for another running server: {e}"
        ))
    })?;
    let interrupted = file.metadata()?.len() != 0;
    for name in DATABASES {
        let path = Path::new(name);
        if regular(path)? {
            check_db(path)?
        }
    }
    if interrupted {
        crate::alerts::notify(crate::alerts::Event::Interrupted);
        record("previous session ended without clean shutdown, checking saved checkpoint")
    }
    file.set_len(0)?;
    writeln!(file, "{} {}", std::process::id(), timestamp())?;
    file.sync_all()?;
    Ok(Session(file))
}
impl Session {
    pub(crate) fn finish(self) -> io::Result<()> {
        self.0.set_len(0)?;
        self.0.sync_all()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stall_warns_once_and_rearms() {
        let mut state = Stall::default();
        assert_eq!(state.transition(9999), None);
        assert_eq!(state.transition(10000), Some("stall-warning"));
        assert_eq!(state.transition(59000), None);
        assert_eq!(state.transition(0), Some("resumed"));
        assert_eq!(state.transition(60000), Some("stall-stop"));
        assert_eq!(state.transition(61000), None);
    }
    #[test]
    fn rejects_damaged_and_orphaned_data() {
        let path =
            std::env::temp_dir().join(format!("obs-check-{:016x}.sqlite3", rand::random::<u64>()));
        assert!(check_db(&path).is_err());
        assert!(!path.exists());
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF; CREATE TABLE p(id INTEGER PRIMARY KEY); CREATE TABLE c(p INTEGER REFERENCES p(id));").unwrap();
        check_db(&path).unwrap();
        db.execute("INSERT INTO c VALUES(77)", []).unwrap();
        assert!(check_db(&path).is_err());
        drop(db);
        fs::write(&path, b"broken").unwrap();
        assert!(check_db(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
