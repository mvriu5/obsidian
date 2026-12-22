//! Same-origin loopback dashboard. No file paths or commands are interpreted
//! here. Only the game thread can approve and apply a typed JSON action.
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

const HEAD_LIMIT: usize = 8192;
const BODY_LIMIT: usize = 16384;
const TIMEOUT: Duration = Duration::from_secs(3);
const BUSY: &str = "Dashboard ausgelastet. Bitte erneut versuchen.";
const DENIED: &str = "Anfrage nicht erlaubt.";

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Role {
    Viewer,
    Moderator,
    Admin,
}
impl Role {
    fn name(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
        }
    }
    fn permits(self, action: &str) -> bool {
        self == Self::Admin
            || self == Self::Moderator
                && matches!(
                    action,
                    "kick"
                        | "message"
                        | "broadcast"
                        | "leave"
                        | "endMatch"
                        | "reviewFlag"
                        | "tempBan"
                        | "tempMute"
                        | "revokePenalty"
                        | "staffMode"
                )
    }
}

struct Access {
    admin: Option<String>,
    moderator: Option<String>,
    sessions: Mutex<std::collections::VecDeque<(String, Role, Instant)>>,
}
fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}
impl Access {
    fn load() -> io::Result<Self> {
        let key = |name: &str| match std::env::var(name) {
            Ok(v) if (16..=256).contains(&v.len()) && !v.trim().is_empty() => Ok(Some(v)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            _ => Err(io::Error::other(format!("{name}: use 16-256 bytes"))),
        };
        let admin = key("OBSIDIAN_DASHBOARD_ADMIN_KEY")?;
        let moderator = key("OBSIDIAN_DASHBOARD_MOD_KEY")?;
        if moderator.is_some() && (admin.is_none() || moderator == admin) {
            return Err(io::Error::other(
                "Set a distinct OBSIDIAN_DASHBOARD_ADMIN_KEY first",
            ));
        }
        Ok(Self {
            admin,
            moderator,
            sessions: Mutex::default(),
        })
    }
    fn role(&self, session: &str) -> Role {
        if self.admin.is_none() {
            return Role::Admin;
        }
        self.sessions
            .lock()
            .expect("sessions")
            .iter()
            .find(|(s, _, t)| same(s, session) && t.elapsed() < Duration::from_secs(8 * 3600))
            .map_or(Role::Viewer, |v| v.1)
    }
    fn session(&self, key: Option<&str>, old: &str) -> Result<String, Error> {
        let mut active = self.sessions.lock().expect("sessions");
        let Some(key) = key else {
            active.retain(|(s, _, _)| !same(s, old));
            return Ok(String::new());
        };
        let role = if self.admin.as_ref().is_some_and(|k| same(k, key)) {
            Role::Admin
        } else if self.moderator.as_ref().is_some_and(|k| same(k, key)) {
            Role::Moderator
        } else {
            return Err((403, "Schlüssel nicht gültig."));
        };
        active.retain(|(s, _, _)| !same(s, old));
        if active.len() >= 32 {
            active.pop_front();
        }
        let session = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 32]>());
        active.push_back((session.clone(), role, Instant::now()));
        Ok(session)
    }
}
type Reply = SyncSender<Value>;
struct Action {
    expires: Instant,
    input: Value,
    reply: Reply,
}
struct Snapshot {
    created: Instant,
    state: Value,
    bytes: [OnceLock<Vec<u8>>; 3],
}
/// One match watched by an open 3D camera. Blocks are sent only after a change.
struct Scene {
    seen: Instant,
    revision: u64,
    // Object members without the closing brace, so blocks can follow.
    body: String,
    tiles: String,
}
const SCENES: usize = 8;
struct Shared {
    scenes: Mutex<std::collections::BTreeMap<usize, Scene>>,
    access: Access,
    host: String,
    origin: String,
    token: String,
    actions: SyncSender<Action>,
    stop: AtomicBool,
    start: Instant,
    activity: AtomicU64,
    latest: Mutex<Option<Arc<Snapshot>>>,
    // Freeing a large snapshot takes time the simulation should not spend.
    retired: Mutex<Vec<Arc<Snapshot>>>,
}
pub struct Dashboard {
    shared: Arc<Shared>,
    inbox: Receiver<Action>,
}

impl Dashboard {
    pub fn wanted(&self) -> bool {
        self.shared
            .start
            .elapsed()
            .as_secs()
            .saturating_sub(self.shared.activity.load(Relaxed))
            < 10
    }
    pub fn publish(&self, mut value: Value) {
        let Some(object) = value.as_object_mut() else {
            return;
        };
        object.insert("token".into(), Value::String(self.shared.token.clone()));
        let next = Arc::new(Snapshot {
            created: Instant::now(),
            state: value,
            bytes: Default::default(),
        });
        if let Ok(mut current) = self.shared.latest.lock() {
            let old = current.replace(next);
            drop(current);
            if let Ok(mut retired) = self.shared.retired.lock() {
                retired.extend(old);
            }
        }
    }
    /// Matches with an open camera and the block revision they already hold.
    pub fn watched(&self) -> Vec<(usize, u64)> {
        let mut scenes = self.shared.scenes.lock().expect("scenes");
        scenes.retain(|_, s| s.seen.elapsed() < Duration::from_secs(2));
        scenes.iter().map(|(&id, s)| (id, s.revision)).collect()
    }
    /// `None` means the match is over. Tiles stay unchanged when omitted.
    pub fn publish_scene(&self, id: usize, scene: Option<(u64, Value, Option<Value>)>) {
        let mut scenes = self.shared.scenes.lock().expect("scenes");
        let Some(entry) = scenes.get_mut(&id) else {
            return;
        };
        let Some((revision, body, tiles)) = scene else {
            entry.revision = 0;
            entry.body.clear();
            entry.tiles.clear();
            return;
        };
        entry.revision = revision;
        entry.body = body.to_string();
        entry.body.pop();
        if let Some(tiles) = tiles {
            entry.tiles = tiles.to_string();
        }
    }
    pub fn poll(&self) -> Option<(Value, Reply)> {
        while let Ok(a) = self.inbox.try_recv() {
            if Instant::now() < a.expires {
                return Some((a.input, a.reply));
            }
        }
        None
    }
}
impl Drop for Dashboard {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}
pub fn start(port: u16) -> Option<Dashboard> {
    if port == 0 {
        return None;
    }
    match listen(port) {
        Ok(dashboard) => {
            println!("Dashboard  {}", dashboard.shared.origin);
            Some(dashboard)
        }
        Err(e) => {
            eprintln!("Dashboard unavailable on 127.0.0.1:{port}: {e}");
            None
        }
    }
}
fn listen(port: u16) -> io::Result<Dashboard> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    listener.set_nonblocking(true)?;
    let host = listener.local_addr()?.to_string();
    let (actions, inbox) = mpsc::sync_channel(8);
    let shared = Arc::new(Shared {
        origin: format!("http://{host}"),
        access: Access::load()?,
        host,
        token: data_encoding::HEXLOWER.encode(&rand::random::<[u8; 32]>()),
        actions,
        stop: false.into(),
        start: Instant::now(),
        activity: 0.into(),
        latest: Mutex::new(None),
        retired: Mutex::default(),
        scenes: Mutex::default(),
    });
    // Fixed pool bounds both slow readers and action waiters. Drop the
    // listener's sender on shutdown to release waiting workers.
    let (send, recv) = mpsc::sync_channel::<TcpStream>(12);
    let recv = Arc::new(Mutex::new(recv));
    for i in 0..3 {
        let rx = recv.clone();
        let server = shared.clone();
        thread::Builder::new()
            .name(format!("dashboard-{i}"))
            .spawn(move || {
                loop {
                    let stream = rx.lock().expect("dashboard inbox").recv();
                    let Ok(mut stream) = stream else { break };
                    if server.stop.load(Relaxed) {
                        break;
                    }
                    let _ = serve(&mut stream, &server);
                }
            })?;
    }
    let stop = shared.clone();
    thread::Builder::new()
        .name("dashboard-listener".into())
        .spawn(move || {
            while !stop.stop.load(Relaxed) {
                let old = std::mem::take(&mut *stop.retired.lock().expect("retired snapshots"));
                drop(old);
                match listener.accept() {
                    Ok((s, _)) => {
                        // Windows sockets inherit the listener's nonblocking
                        // mode. Requests and large replies would be cut short.
                        if s.set_nonblocking(false).is_ok() {
                            let _ = send.try_send(s);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25))
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        eprintln!("Dashboard listener: {e}");
                        break;
                    }
                }
            }
        })?;
    Ok(Dashboard { shared, inbox })
}

type Error = (u16, &'static str);
const INVALID: Error = (400, "Ungültige Anfrage.");
const FORBIDDEN: Error = (403, DENIED);
struct Request<'a> {
    path: &'a str,
    session: &'a str,
    length: usize,
}
fn request<'a>(head: &'a str, host: &str, origin: &str, token: &str) -> Result<Request<'a>, Error> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().ok_or(INVALID)?.split(' ');
    let method = first.next().ok_or(INVALID)?;
    let path = first.next().ok_or(INVALID)?;
    if !path.starts_with('/') || first.next() != Some("HTTP/1.1") || first.next().is_some() {
        return Err(INVALID);
    }
    let mut headers = std::collections::BTreeMap::new();
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(INVALID)?;
        if key.is_empty()
            || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || value.chars().any(|c| c.is_control() && c != '\t')
        {
            return Err(INVALID);
        }
        let key = key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "host"
                | "origin"
                | "x-obsidian-session"
                | "x-obsidian-token"
                | "content-length"
                | "content-type"
                | "transfer-encoding"
                | "sec-fetch-site"
                | "expect"
        ) && headers.insert(key, value.trim()).is_some()
        {
            return Err(INVALID);
        }
    }
    if headers.get("host") != Some(&host) || headers.get("origin").is_some_and(|o| *o != origin) {
        return Err(FORBIDDEN);
    }
    if headers.contains_key("transfer-encoding") || headers.contains_key("expect") {
        return Err(INVALID);
    }
    let length = headers.get("content-length").copied().unwrap_or("0");
    if !length.bytes().all(|c| c.is_ascii_digit()) {
        return Err(INVALID);
    }
    let length = length.parse::<usize>().map_err(|_| INVALID)?;
    if length > BODY_LIMIT {
        return Err((413, "Anfrage zu groß."));
    }
    match (method, path) {
        ("POST", "/api/action") => {
            if headers.get("origin") != Some(&origin)
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|v| *v != "same-origin")
                || !headers
                    .get("x-obsidian-token")
                    .is_some_and(|v| bool::from(token.as_bytes().ct_eq(v.as_bytes())))
            {
                return Err(FORBIDDEN);
            }
            if length == 0
                || !headers.get("content-type").is_some_and(|t| {
                    t.split(';')
                        .next()
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
                })
            {
                return Err(INVALID);
            }
        }
        ("GET", "/api/action") => return Err((405, "Nur POST.")),
        ("GET", _) if length == 0 => {}
        _ => return Err((405, "Methode nicht erlaubt.")),
    }
    Ok(Request {
        path,
        length,
        session: headers.get("x-obsidian-session").copied().unwrap_or(""),
    })
}

fn scene(server: &Shared, query: &str) -> Result<String, Error> {
    let (id, revision) = query.split_once("&rev=").ok_or(INVALID)?;
    let id: usize = id.parse().map_err(|_| INVALID)?;
    let revision: u64 = revision.parse().map_err(|_| INVALID)?;
    if !(1..=crate::settings::PRACTICE_WORLDS.len()).contains(&id) {
        return Err(INVALID);
    }
    let mut scenes = server.scenes.lock().expect("scenes");
    if !scenes.contains_key(&id) && scenes.len() >= SCENES {
        return Err((503, BUSY));
    }
    let entry = scenes.entry(id).or_insert_with(|| Scene {
        seen: Instant::now(),
        revision: 0,
        body: String::new(),
        tiles: String::new(),
    });
    entry.seen = Instant::now();
    if entry.body.is_empty() {
        return Ok(r#"{"ready":false}"#.into());
    }
    Ok(if entry.revision == revision {
        format!("{}}}", entry.body)
    } else {
        format!("{},\"tiles\":{}}}", entry.body, entry.tiles)
    })
}

fn serve(stream: &mut TcpStream, server: &Shared) -> io::Result<()> {
    stream.set_write_timeout(Some(TIMEOUT))?;
    let deadline = Instant::now() + TIMEOUT;
    let mut data = Vec::with_capacity(1536);
    let mut chunk = [0; 2048];
    let end = loop {
        let previous = data.len();
        let n = read_before(stream, &mut chunk, deadline)?;
        data.extend_from_slice(&chunk[..n]);
        let offset = previous.saturating_sub(3);
        if let Some(i) = data[offset..].windows(4).position(|w| w == b"\r\n\r\n") {
            break offset + i;
        }
        if data.len() > HEAD_LIMIT {
            return fail(stream, INVALID);
        }
    };
    if end > HEAD_LIMIT {
        return fail(stream, INVALID);
    }
    let parsed = std::str::from_utf8(&data[..end])
        .map_err(|_| INVALID)
        .and_then(|h| request(h, &server.host, &server.origin, &server.token));
    let req = match parsed {
        Ok(r) => r,
        Err(e) => return fail(stream, e),
    };
    let body_at = end + 4;
    if data.len() > body_at + req.length {
        return fail(stream, INVALID);
    }
    if matches!(req.path, "/" | "/api/state") {
        server
            .activity
            .store(server.start.elapsed().as_secs(), Relaxed);
    }
    let session = req.session.to_owned();
    let role = server.access.role(&session);
    match req.path {
        path if path.starts_with("/api/scene?match=") => {
            match scene(server, &path["/api/scene?match=".len()..]) {
                Ok(body) => respond(stream, 200, "application/json", body.as_bytes()),
                Err(e) => fail(stream, e),
            }
        }
        path if path.starts_with("/api/cases?before=") => {
            if role == Role::Viewer {
                return fail(stream, FORBIDDEN);
            }
            let Some(before) = path["/api/cases?before=".len()..]
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
            else {
                return fail(stream, INVALID);
            };
            match crate::arena::moderation::page(before) {
                Ok(v) => respond(stream, 200, "application/json", v.to_string().as_bytes()),
                Err(_) => fail(stream, (503, "Verlauf nicht erreichbar.")),
            }
        }
        path if path.starts_with("/api/cases?replay=") => {
            if role == Role::Viewer {
                return fail(stream, FORBIDDEN);
            }
            let id = &path["/api/cases?replay=".len()..];
            if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                return fail(stream, INVALID);
            }
            match crate::arena::moderation::replay_marks(id) {
                Ok(v) => respond(stream, 200, "application/json", v.to_string().as_bytes()),
                Err(_) => fail(stream, (503, "Hinweise nicht erreichbar.")),
            }
        }
        path if path.starts_with("/api/replay?id=") => {
            if role == Role::Viewer {
                return fail(stream, FORBIDDEN);
            }
            let id = &path["/api/replay?id=".len()..];
            if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                return fail(stream, INVALID);
            }
            match crate::arena::replays::read_clip(id) {
                Some(bytes) => respond(stream, 200, "application/json", &bytes),
                None => fail(stream, (404, "Replay nicht gefunden.")),
            }
        }
        "/api/items" => {
            if role != Role::Admin {
                return fail(stream, FORBIDDEN);
            }
            static ITEMS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
            respond(
                stream,
                200,
                "application/json",
                ITEMS.get_or_init(|| {
                    crate::arena::dashboard_actions::items()
                        .to_string()
                        .into_bytes()
                }),
            )
        }
        "/api/state" => {
            // After a long idle period let the game loop publish one current
            // sample before exposing player IDs or controls to a new viewer.
            let until = Instant::now() + Duration::from_millis(1100);
            let snapshot = loop {
                let sample = server.latest.lock().expect("dashboard snapshot").clone();
                if sample
                    .as_ref()
                    .is_some_and(|s| s.created.elapsed() <= TIMEOUT)
                {
                    break sample;
                }
                if Instant::now() >= until || server.stop.load(Relaxed) {
                    break None;
                }
                thread::sleep(Duration::from_millis(25));
            };
            let Some(snapshot) = snapshot else {
                return fail(stream, (503, "Warte auf Serverdaten."));
            };
            let bytes = snapshot.bytes[role as usize].get_or_init(|| {
                let mut state = snapshot.state.clone();
                if role != Role::Admin {
                    state.as_object_mut().unwrap().remove("management");
                }
                if role == Role::Viewer {
                    state["moderation"] = json!({"active":[],"history":[],"open":0,"staff":[]});
                    state["log"] = json!([]);
                    state["access"]["allowed"] = json!([]);
                    state["access"]["banned"] = json!([]);
                }
                state["operations"]["role"] = json!(role.name());
                state["operations"]["locked"] = json!(server.access.admin.is_some());
                state.to_string().into_bytes()
            });
            respond(stream, 200, "application/json", bytes)
        }
        "/api/action" => {
            let total = body_at + req.length;
            while data.len() < total {
                let n = read_before(stream, &mut chunk, deadline)?;
                data.extend_from_slice(&chunk[..n]);
            }
            let Ok(input @ Value::Object(_)) = serde_json::from_slice::<Value>(&data[body_at..])
            else {
                return fail(stream, INVALID);
            };
            let action = input["action"].as_str().unwrap_or("");
            if matches!(action, "login" | "logout") {
                let key = (action == "login").then(|| input["key"].as_str().unwrap_or(""));
                return match server.access.session(key, &session) {
                    Ok(id) => respond(
                        stream,
                        200,
                        "application/json",
                        json!({"ok":true,"session":id,"message":"Rolle aktualisiert."})
                            .to_string()
                            .as_bytes(),
                    ),
                    Err(e) => fail(stream, e),
                };
            }
            if !role.permits(action) {
                return fail(stream, FORBIDDEN);
            }
            let (reply, rx) = mpsc::sync_channel(1);
            if server
                .actions
                .try_send(Action {
                    input,
                    reply,
                    expires: Instant::now() + TIMEOUT,
                })
                .is_err()
            {
                return fail(stream, (503, BUSY));
            }
            match rx.recv_timeout(TIMEOUT) {
                Ok(result) => respond(
                    stream,
                    200,
                    "application/json",
                    result.to_string().as_bytes(),
                ),
                Err(_) => fail(
                    stream,
                    (
                        504,
                        "Keine Antwort. Bitte Status vor erneutem Versuch prüfen.",
                    ),
                ),
            }
        }
        path => match crate::dashboard_assets::get(path) {
            Some((kind, bytes)) => respond(stream, 200, kind, bytes),
            None => fail(stream, (404, "Nicht gefunden.")),
        },
    }
}
fn read_before(stream: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> io::Result<usize> {
    let left = deadline
        .checked_duration_since(Instant::now())
        .ok_or(io::ErrorKind::TimedOut)?;
    stream.set_read_timeout(Some(left))?;
    match stream.read(buf)? {
        0 => Err(io::ErrorKind::UnexpectedEof.into()),
        n => Ok(n),
    }
}
fn fail(out: &mut impl Write, (code, error): Error) -> io::Result<()> {
    respond(
        out,
        code,
        "application/json",
        json!({"ok":false,"error":error}).to_string().as_bytes(),
    )
}
fn respond(out: &mut impl Write, code: u16, kind: &str, data: &[u8]) -> io::Result<()> {
    let status = if code == 200 { "OK" } else { "Error" };
    write!(
        out,
        "HTTP/1.1 {code} {status}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src http://127.0.0.1:8765\r\n\r\n",
        data.len()
    )?;
    out.write_all(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOST: &str = "127.0.0.1:8787";
    const ORIGIN: &str = "http://127.0.0.1:8787";
    const INPUT: &str = "POST /api/action HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nOrigin: http://127.0.0.1:8787\r\nContent-Type: application/json; charset=utf-8\r\nX-Obsidian-Token: good\r\nContent-Length: 2";
    fn check(head: &str) -> bool {
        request(head, HOST, ORIGIN, "good").is_ok()
    }
    #[test]
    fn roles_enforced_and_sessions_revoked() {
        let a = Access {
            admin: Some("owner".into()),
            moderator: Some("staff".into()),
            sessions: Mutex::default(),
        };
        assert!(a.session(Some("bad"), "").is_err());
        assert!(!a.role("").permits("kick"));
        let id = a.session(Some("staff"), "").unwrap();
        assert!(a.role(&id).permits("kick"));
        assert!(!a.role(&id).permits("console"));
        let admin = a.session(Some("owner"), &id).unwrap();
        assert_eq!(a.role(&id), Role::Viewer);
        assert!(a.role(&admin).permits("console"));
        a.session(None, &admin).unwrap();
        assert_eq!(a.role(&admin), Role::Viewer);
    }
    #[test]
    fn require_host_origin_and_token() {
        assert!(check(INPUT));
        for bad in [
            INPUT.replace("good", "bad"),
            INPUT.replace("Origin:", "Other:"),
            INPUT.replace(ORIGIN, "null"),
            INPUT.replace("Host: 127.0.0.1", "Host: localhost"),
            INPUT.replace("application/json", "text/plain"),
            format!("{INPUT}\r\nSec-Fetch-Site: cross-site"),
        ] {
            assert!(!check(&bad));
        }
        assert!(check(&format!("GET /api/state HTTP/1.1\r\nHost: {HOST}")));
        assert!(!check(&format!("GET /api/action HTTP/1.1\r\nHost: {HOST}")));
    }
    #[test]
    fn reject_ambiguous_framing() {
        assert!(!check(&format!("{INPUT}\r\nTransfer-Encoding: chunked")));
        assert!(!check(&format!("{INPUT}\r\ncontent-length: 2")));
        assert!(!check(&INPUT.replace("Length: 2", "Length: 30000")));
    }
    #[test]
    fn no_cache_or_cross_origin_access() {
        let mut buf = Vec::new();
        fail(&mut buf, FORBIDDEN).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("Cache-Control: no-store"));
        assert!(!s.contains("Access-Control-Allow-Origin"));
        assert!(s.contains("frame-ancestors 'none'"));
        assert!(s.contains("frame-src http://127.0.0.1:8765"));
    }

    #[test]
    fn scenes_exist_only_while_watched_and_send_blocks_once() {
        let server = listen(0).unwrap();
        let get = |q: &str| scene(&server.shared, q);
        assert!(server.watched().is_empty());
        server.publish_scene(3, Some((5, json!({"ready":true}), Some(json!([])))));
        assert!(server.watched().is_empty());
        assert_eq!(get("3&rev=0").unwrap(), r#"{"ready":false}"#);
        assert_eq!(server.watched(), [(3, 0)]);
        let body = json!({"ready":true});
        server.publish_scene(3, Some((5, body.clone(), Some(json!([[1, 2, 3]])))));
        assert_eq!(
            get("3&rev=0").unwrap(),
            r#"{"ready":true,"tiles":[[1,2,3]]}"#
        );
        server.publish_scene(3, Some((5, body, None)));
        assert_eq!(get("3&rev=5").unwrap(), r#"{"ready":true}"#);
        server.publish_scene(3, None);
        assert_eq!(get("3&rev=5").unwrap(), r#"{"ready":false}"#);
        for bad in ["0&rev=0", "33&rev=0", "x&rev=0", "3", "3&rev=-1"] {
            assert!(get(bad).is_err(), "{bad}");
        }
        for id in 1..=8 {
            let _ = get(&format!("{id}&rev=0"));
        }
        assert_eq!(get("20&rev=0"), Err((503, BUSY)));
    }

    #[test]
    fn late_request_and_large_reply_survive() {
        let server = listen(0).unwrap();
        server.publish(json!({"players":["x".repeat(6_000_000)]}));
        let host = server.shared.host.clone();
        let mut stream = TcpStream::connect(&host).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        // Let a worker start reading before the request arrives.
        thread::sleep(Duration::from_millis(150));
        write!(stream, "GET /api/state HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        thread::sleep(Duration::from_millis(150));
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(serde_json::from_str::<Value>(body).is_ok());
    }

    #[test]
    fn loopback_state_and_action() {
        fn send(host: &str, request: String) -> Value {
            let mut stream = TcpStream::connect(host).unwrap();
            stream.set_read_timeout(Some(TIMEOUT)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");
            serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
        }
        let server = listen(0).unwrap();
        server.publish(json!({"players":[]}));
        let host = server.shared.host.clone();
        let state = send(
            &host,
            format!("GET /api/state HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        );
        assert_eq!(state["players"], json!([]));
        let request = INPUT
            .replace(HOST, &host)
            .replace("good", state["token"].as_str().unwrap())
            + "\r\n\r\n{}";
        let client = thread::spawn(move || send(&host, request));
        let start = Instant::now();
        loop {
            if let Some((v, reply)) = server.poll() {
                assert_eq!(v, json!({}));
                reply.try_send(json!({"ok":true})).unwrap();
                break;
            }
            assert!(start.elapsed() < TIMEOUT);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(client.join().unwrap()["ok"], true);
    }
}
