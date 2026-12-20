//! Keep redirected logs readable by the Lab and command-line clients.
use std::{
    io::{self, IsTerminal},
    net::SocketAddr,
    sync::OnceLock,
    time::Instant,
};
fn tint(code: &str, text: &str) -> String {
    static COLOR: OnceLock<bool> = OnceLock::new();
    if *COLOR.get_or_init(|| {
        io::stdout().is_terminal()
            && std::env::var_os("NO_COLOR").is_none()
            && (!cfg!(windows)
                || ["WT_SESSION", "ANSICON", "TERM", "ConEmuANSI"]
                    .iter()
                    .any(|k| std::env::var_os(k).is_some()))
    }) {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}
static LOG: std::sync::Mutex<std::collections::VecDeque<(u64, String, String)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
pub fn recent() -> serde_json::Value {
    let log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    serde_json::json!(&*log)
}
pub fn log(kind: &str, text: &str) {
    if let Ok(mut log) = LOG.lock() {
        if log.len() >= 100 {
            log.pop_front();
        }
        log.push_back((
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            kind.into(),
            text.chars().take(240).collect(),
        ));
    }
    if !io::stdout().is_terminal() {
        println!("{text}");
        return;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let secs = START.get_or_init(Instant::now).elapsed().as_secs();
    let color = match kind {
        "READY" | "JOIN" => "92",
        "STOP" | "LEAVE" => "93",
        "WORLD" | "SERVER" => "95",
        _ => "96",
    };
    println!(
        "  {}  {}  {text}",
        tint(
            "90",
            &format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
        ),
        tint(color, &format!("{kind:<6}"))
    );
}
pub fn banner(practice: bool, slots: usize, proxy: bool, online: bool, address: SocketAddr) {
    let mode = if proxy {
        "VELOCITY"
    } else if online {
        "ONLINE"
    } else {
        "LOCAL OFFLINE"
    };
    let game = if practice { "PRACTICE" } else { "SERVER CORE" };
    println!(
        "\n  {}  {}   v{}  /  Java {}\n  {}",
        tint("95;1", "< O >  O B S I D I A N"),
        tint("96", game),
        env!("CARGO_PKG_VERSION"),
        crate::VERSION,
        tint(
            "90",
            "---------------------------------------------------------"
        )
    );
    log("SERVER", &format!("{address}  /  {slots} slots  /  {mode}"));
    log(
        "INFO",
        "help   /   stats   /   list   /   performance   /   stop",
    );
    println!();
}
pub fn help() {
    for (kind, text) in [
        (
            "SERVER",
            "list | stats | performance | version | plugins | reload | stop",
        ),
        (
            "PLAYER",
            "kick PLAYER | ban/unban NAME | whitelist on/off/add/remove",
        ),
        (
            "ITEMS",
            "give PLAYER ITEM [COUNT] | enchant PLAYER TYPE LEVEL | sword PLAYER",
        ),
        (
            "WORLD",
            "worlds | create NAME [void] | remove NAME | move PLAYER WORLD",
        ),
        (
            "WORLD",
            "border WORLD RADIUS | spawn WORLD X Y Z | template WORLD NAME",
        ),
        (
            "DATA",
            "save | backup | reset WORLD TEMPLATE | import/export WORLD RX RZ",
        ),
        ("SEASON", "obsidian season next"),
    ] {
        log(kind, text)
    }
}
