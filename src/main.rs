#![forbid(unsafe_code)]
mod alerts;
mod anvil;
mod arena;
mod auth;
mod blocks;
mod chunk;
mod commands;
mod console;
mod dashboard;
mod dashboard_assets;
mod dashboard_lab;
mod inventory;
mod join;
mod network;
mod physics;
mod players;
mod plugins;
mod projectiles;
mod recipe_data;
mod recipes;
mod registry;
mod safety;
mod settings;
mod stack;
mod ui;
mod visuals;
mod wire;
mod world;
use arena::Event;
use settings::{Network, Settings};
use std::{
    io::{self, BufRead},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use wire::*;
const VERSION: &str = "26.4.1";
const PROTOCOL: i32 = 779;
static ONLINE: AtomicUsize = AtomicUsize::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static PACKETS: AtomicUsize = AtomicUsize::new(0);
fn main() -> Result<(), Box<dyn std::error::Error>> {
    safety::preflight()?;
    arena::startup();
    let cfg = Settings::load()?;
    let proxy = auth::Velocity::from_env(&cfg.network, cfg.local_admin)?.map(Arc::new);
    let plugins = plugins::Plugins::load()?;
    let n = Arc::new(cfg.network.clone());
    // The compression setting cannot change on reload. Prepare these public
    // registry frames once, before any connection-specific encryption.
    let registries = Arc::new(configuration_frames(usize::try_from(n.compression).ok())?);
    let key = if n.online_mode {
        Some(Arc::new(auth::Server::new()))
    } else {
        None
    };
    println!("{}", recipes::summary());
    let notifications = alerts::Alerts::start();
    let safety_session = safety::session()?;
    network::configure(&n);
    let listener = TcpListener::bind((n.bind, cfg.port))?;
    listener.set_nonblocking(true)?;
    let (tx, rx) = mpsc::sync_channel((n.max_players * 8).max(1024));
    ctrlc::set_handler(|| STOP.store(true, Relaxed))?;
    let practice = cfg.practice.enabled;
    let game = thread::spawn(move || arena::run(rx, cfg, plugins));
    let console = tx.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if matches!(line.trim(), "stop" | "obsidian stop" | "/obsidian stop") {
                STOP.store(true, Relaxed);
                break;
            }
            if console.send(Event::Command(line)).is_err() {
                break;
            }
        }
    });
    if std::io::IsTerminal::is_terminal(&io::stdout()) {
        console::banner(
            practice,
            n.max_players,
            proxy.is_some(),
            n.online_mode,
            listener.local_addr()?,
        );
    } else {
        println!(
            "Obsidian {} | Java {VERSION} | {} | {} | help for commands",
            env!("CARGO_PKG_VERSION"),
            listener.local_addr()?,
            if proxy.is_some() {
                "Velocity modern v1"
            } else if n.online_mode {
                "online"
            } else {
                "offline"
            }
        );
    }
    let active = Arc::new(());
    // The listener owns the map. Only live session guards keep entries active.
    let mut peers: Vec<(std::net::IpAddr, std::sync::Weak<()>)> = Vec::new();
    let mut index = 0_i32;
    while !STOP.load(Relaxed) && !game.is_finished() {
        match listener.accept() {
            Ok((stream, remote)) => {
                if Arc::strong_count(&active) > n.max_players + n.login_queue + 8 {
                    continue;
                }
                peers.retain(|(_, guard)| guard.strong_count() > 0);
                let ip = remote.ip().to_canonical();
                if !ip.is_loopback() && peers.iter().filter(|(addr, _)| *addr == ip).count() >= 8 {
                    continue;
                }
                let peer = Arc::new(());
                peers.push((ip, Arc::downgrade(&peer)));
                index = index.checked_add(1).unwrap_or(1);
                let guard = active.clone();
                let events = tx.clone();
                let n = n.clone();
                let key = key.clone();
                let proxy = proxy.clone();
                let registries = registries.clone();
                thread::spawn(move || {
                    if let Err(e) = session(
                        stream,
                        index,
                        events,
                        &n,
                        key.as_deref(),
                        proxy.as_deref(),
                        &registries,
                    ) && !matches!(
                        e.kind(),
                        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                    ) {
                        eprintln!("Session {index}: {e}")
                    }
                    drop(guard);
                    drop(peer);
                });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => {
                eprintln!("Listener: {e}");
                break;
            }
        }
    }
    drop(listener);
    STOP.store(true, Relaxed);
    if game.join().is_err() {
        notifications.finish(alerts::Event::Failed);
        return Err("server runtime failed".into());
    }
    safety_session.finish()?;
    notifications.finish(if arena::restart_requested() {
        alerts::Event::Restart
    } else {
        alerts::Event::Shutdown
    });
    if arena::restart_requested() {
        std::process::exit(75);
    }
    let until = Instant::now() + Duration::from_secs(2);
    while Arc::strong_count(&active) > 1 && Instant::now() < until {
        thread::sleep(Duration::from_millis(10))
    }
    console::log("STOP", "Obsidian stopped");
    Ok(())
}
fn configuration_frames(threshold: Option<usize>) -> io::Result<Vec<u8>> {
    let mut frames = Vec::new();
    for packet in registry::packets() {
        append_frame(&mut frames, packet, threshold)?;
    }
    append_frame(&mut frames, (3, vec![]), threshold)?;
    Ok(frames)
}

fn status_response(n: &Network) -> serde_json::Value {
    static ICON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let icon = ICON.get_or_init(|| {
        format!(
            "data:image/png;base64,{}",
            data_encoding::BASE64.encode(include_bytes!("../server-icon.png"))
        )
    });
    let description = match n.motd.as_str() {
        "Obsidian Practice" | "Obsidian Practice Lab" | "Obsidian | Lokaler Kontotest" => {
            let (mode, details) = match n.motd.as_str() {
                "Obsidian Practice Lab" => ("LAB", "Lokale Tests  •  Matchanalyse"),
                "Obsidian | Lokaler Kontotest" => ("ONLINE TEST", "Java-Konto  •  Lokaler Test"),
                _ => ("PRACTICE", "14 Kits  •  Ranked  •  Duelle"),
            };
            serde_json::json!({"text":"◆ OBSIDIAN","bold":true,"color":"light_purple","extra":[
{"text":format!("   ┃   {mode}"),"bold":false,"color":"white"},
{"text":format!("\n{details}"),"bold":false,"color":"aqua"}]})
        }
        _ => serde_json::json!({"text":n.motd}),
    };
    serde_json::json!({"version":{"name":VERSION,"protocol":PROTOCOL},"players":{"max":n.max_players,"online":ONLINE.load(Relaxed)},"description":description,"favicon":icon,"enforcesSecureChat":false})
}
fn session(
    mut s: TcpStream,
    id: i32,
    tx: SyncSender<Event>,
    n: &Network,
    key: Option<&auth::Server>,
    proxy: Option<&auth::Velocity>,
    registries: &[u8],
) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let (0, hello) = read(&mut s)? else {
        return Err(invalid());
    };
    let mut r = hello.as_slice();
    let protocol = int(&mut r)?;
    let host = text(&mut r, 1024)?;
    if proxy.is_some() && host.contains('\0') {
        return Err(invalid());
    }
    let _port = bytes::<2>(&mut r)?;
    let intention = int(&mut r)?;
    if !r.is_empty() {
        return Err(invalid());
    }
    match intention {
        1 => {
            if read(&mut s)? != (0, vec![]) {
                return Err(invalid());
            }
            let mut b = vec![];
            let status = status_response(n);
            string(&mut b, &status.to_string());
            send(&mut s, (0, b))?;
            if let (1, p) = read(&mut s)?
                && p.len() == 8
            {
                send(&mut s, (1, p))?
            }
            return Ok(());
        }
        2 => (),
        _ => return Err(invalid()),
    }
    let (0, start) = read(&mut s)? else {
        return Err(invalid());
    };
    let mut r = start.as_slice();
    let name = text(&mut r, 16)?;
    if protocol != PROTOCOL
        || name.is_empty()
        || !name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_')
    {
        let mut b = vec![];
        string(
            &mut b,
            r#"{"text":"Obsidian requires Java 26.4.1, a valid name and a free slot."}"#,
        );
        return send(&mut s, (0, b));
    }
    let claimed = bytes::<16>(&mut r)?;
    if !r.is_empty() {
        return Err(invalid());
    }
    if proxy.is_none() && !network::login_allowed(s.peer_addr()?.ip().to_canonical()) {
        return login_error(&mut s, "Too many login attempts. Please wait a moment.");
    }
    // Protocol 779 stages both options until the Login Finished boundary.
    // Login Finished and its acknowledgement still use plain framing.
    let mut secret = key
        .map(|server| server.authenticate(&mut s, &name, claimed))
        .transpose()?;
    let (uuid, mut properties) = if let Some(proxy) = proxy {
        proxy.forward(&mut s, &name)?
    } else if let Some(session) = secret.as_mut() {
        (claimed, std::mem::take(&mut session.properties))
    } else {
        (claimed, vec![])
    };
    let verified = proxy.is_some() || secret.is_some();
    let connection = match network::admit(id, uuid, verified, n) {
        Ok(permit) => permit,
        Err(reason) => return login_error(&mut s, reason),
    };
    if !verified {
        properties = auth::offline_textures(&name);
    }
    let threshold = usize::try_from(n.compression).ok();
    if threshold.is_some() {
        let mut b = vec![];
        var(&mut b, n.compression);
        send(&mut s, (3, b))?
    }
    let mut ok = uuid.to_vec();
    string(&mut ok, &name);
    var(&mut ok, properties.len() as i32);
    for (field, value, signature) in &properties {
        string(&mut ok, field);
        string(&mut ok, value);
        ok.push(u8::from(signature.is_some()));
        if let Some(sig) = signature {
            string(&mut ok, sig)
        }
    }
    ok.extend(auth::session_id());
    ok.push(u8::from(secret.is_some()) | (u8::from(threshold.is_some()) << 1));
    send(&mut s, (2, ok))?;
    if read(&mut s)? != (3, vec![]) {
        return Err(invalid());
    }
    let (reader, mut writer) = auth::activate(s, secret)?;
    // Read ahead only after the protocol switch, so plaintext bytes can never
    // become trapped in a buffer when encrypted framing starts.
    let mut reader = io::BufReader::new(reader);
    let mut features = vec![1];
    string(&mut features, "minecraft:vanilla");
    let mut greeting = Vec::with_capacity(96);
    append_frame(&mut greeting, (13, features), threshold)?;
    let mut packs = vec![1];
    for part in ["minecraft", "core", VERSION] {
        string(&mut packs, part)
    }
    append_frame(&mut greeting, (15, packs.clone()), threshold)?;
    writer.write_batch(&mut greeting)?;
    let mut configured = false;
    let mut budget = 64;
    loop {
        if budget == 0 {
            return Err(invalid());
        }
        budget -= 1;
        let (kind, p) = receive(&mut reader, threshold)?;
        match kind {
            7 if !configured => {
                if p != packs {
                    return Err(io::Error::other("Vanilla core pack 26.4.1 required"));
                }
                // Each writer encrypts in place with its own session state.
                writer.write_batch(&mut registries.to_vec())?;
                configured = true;
            }
            3 if configured && p.is_empty() => break,
            0 | 1 | 2 | 6 => (),
            _ => return Err(invalid()),
        }
    }
    let (out, rx) = mpsc::sync_channel::<Packet>(2048);
    let mut delivery = connection.delivery(n.outbound_kib_per_second);
    let output = thread::spawn(move || {
        let mut pending = Vec::with_capacity(8192);
        while let Ok(packet) = rx.recv() {
            let Ok(count) =
                prepare_batch(&mut pending, packet, &rx, threshold, delivery.constrained())
            else {
                break;
            };
            if delivery
                .send(count, pending.len(), || writer.write_batch(&mut pending))
                .is_err()
            {
                break;
            }
            pending.clear();
            if pending.capacity() > 131072 {
                pending.shrink_to(8192)
            }
        }
        let _ = writer.shutdown(Shutdown::Both);
    });
    tx.send(Event::Join {
        id,
        uuid,
        name,
        properties,
        out,
    })
    .map_err(|_| invalid())?;
    let mut since = Instant::now();
    let mut count = 0;
    let mut total = 0;
    let result = loop {
        match receive_counted(&mut reader, threshold) {
            Ok((packet, bytes)) => {
                connection.received(bytes);
                let arrived = Instant::now();
                if arrived.duration_since(since) >= Duration::from_secs(1) {
                    since = arrived;
                    count = 0;
                    total = 0
                }
                count += 1;
                total += packet.1.len();
                if count > n.packets_per_second || total > 524288 {
                    break Err(io::Error::other("packet budget exceeded"));
                }
                if let Err(e) = validate_play(&packet) {
                    break Err(e);
                }
                PACKETS.fetch_add(1, Relaxed);
                if tx.try_send(Event::Input(id, packet, arrived)).is_err() {
                    break Err(invalid());
                }
            }
            Err(e) => break Err(e),
        }
    };
    let _ = tx.send(Event::Leave(id));
    let _ = output.join();
    result
}

fn login_error(s: &mut TcpStream, reason: &str) -> io::Result<()> {
    let mut body = Vec::new();
    string(&mut body, &serde_json::json!({"text":reason}).to_string());
    send(s, (0, body))
}

/// Never wait for more traffic. Bound both packet count and compression work,
/// including for highly compressible columns whose wire size is very small.
fn prepare_batch(
    pending: &mut Vec<u8>,
    first: Packet,
    rx: &mpsc::Receiver<Packet>,
    threshold: Option<usize>,
    constrained: bool,
) -> io::Result<usize> {
    let mut work = 0;
    let mut count = 0;
    for packet in std::iter::once(first).chain(rx.try_iter()).take(32) {
        count += 1;
        // Disconnect, hurt, keep-alive and velocity flush before any later terrain.
        let urgent = matches!(packet.0, 33 | 44 | 46 | 104);
        work += packet.1.len();
        append_balanced(pending, packet, threshold, constrained)?;
        if urgent || work >= 32768 {
            break;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_has_icon_and_respects_custom_text() {
        let mut n = Network {
            motd: "Obsidian Practice".into(),
            ..Default::default()
        };
        let status = status_response(&n);
        assert!(
            status["description"]["extra"][1]["text"]
                .as_str()
                .unwrap()
                .starts_with('\n')
        );
        let bytes = data_encoding::BASE64
            .decode(
                status["favicon"]
                    .as_str()
                    .unwrap()
                    .strip_prefix("data:image/png;base64,")
                    .unwrap()
                    .as_bytes(),
            )
            .unwrap();
        assert_eq!(&bytes[16..24], &[0, 0, 0, 64, 0, 0, 0, 64]);
        assert!(status.to_string().len() < 32767);
        n.motd = "Custom".into();
        assert_eq!(status_response(&n)["description"]["text"], "Custom");
    }
    #[test]
    fn shared_registry_frames_end_at_configuration_boundary() {
        for threshold in [None, Some(0), Some(256)] {
            let bytes = configuration_frames(threshold).unwrap();
            let mut reference = Vec::new();
            for packet in registry::packets() {
                transmit(&mut reference, packet, threshold).unwrap();
            }
            transmit(&mut reference, (3, vec![]), threshold).unwrap();
            assert_eq!(bytes, reference);
        }
    }
    #[test]
    fn batch_never_waits_or_reorders() {
        let (tx, rx) = mpsc::channel();
        let mut pending = vec![];
        prepare_batch(&mut pending, (0, vec![]), &rx, None, false).unwrap();
        assert_eq!(pending, [1, 0]);
        pending.clear();
        for id in 1..=32 {
            tx.send((id, vec![42; 128])).unwrap()
        }
        prepare_batch(&mut pending, (0, vec![]), &rx, Some(32), false).unwrap();
        let mut input = pending.as_slice();
        for i in 0..32 {
            let p = receive(&mut input, Some(32)).unwrap();
            assert_eq!(p, (i, if i == 0 { vec![] } else { vec![42; 128] }));
        }
        assert!(input.is_empty());
        assert_eq!(rx.try_recv().unwrap().0, 32);
    }
    #[test]
    fn compression_budget_includes_original_size() {
        let (tx, rx) = mpsc::channel();
        tx.send((3, vec![])).unwrap();
        let mut pending = vec![];
        prepare_batch(&mut pending, (2, vec![0; 32768]), &rx, Some(256), false).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, 3);
    }
    #[test]
    fn urgent_packet_flushes_before_later_bulk_work() {
        let (tx, rx) = mpsc::channel();
        tx.send((104, vec![7])).unwrap();
        tx.send((47, vec![0; 4096])).unwrap();
        let mut batch = vec![];
        assert_eq!(
            prepare_batch(&mut batch, (2, vec![]), &rx, Some(0), true).unwrap(),
            2
        );
        let mut stream = batch.as_slice();
        assert_eq!(receive(&mut stream, Some(0)).unwrap().0, 2);
        assert_eq!(receive(&mut stream, Some(0)).unwrap().0, 104);
        assert!(stream.is_empty());
        assert_eq!(rx.try_recv().unwrap().0, 47);
    }
}
