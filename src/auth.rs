//! Java 779 session protocol. The client and server derive separate stream keys.
//! The client test vector below fixes the byte ordering and wire conventions.
use crate::{
    players::Property,
    wire::{int, read, send, string, var},
};
use aes::{Aes128, cipher::KeyIvInit};
use cfb8::{Decryptor, Encryptor};
use rand::{RngCore, rngs::OsRng};
use ring::{agreement, hkdf, hmac, rand::SystemRandom};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    time::Duration,
};
use subtle::ConstantTimeEq;

pub struct Server {
    http: ureq::Agent,
}
pub struct Session {
    inbound: [u8; 16],
    outbound: [u8; 16],
    in_iv: [u8; 16],
    out_iv: [u8; 16],
    pub properties: Vec<Property>,
}

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Java session verification failed",
    )
}

pub fn session_id() -> [u8; 16] {
    let mut id = [0; 16];
    OsRng.fill_bytes(&mut id);
    id[6] = (id[6] & 15) | 64;
    id[8] = (id[8] & 63) | 128;
    id
}

// RFC 8410 SubjectPublicKeyInfo header for a 32-byte X25519 public key.
const SPKI: &[u8] = &[0x30, 0x2a, 0x30, 5, 6, 3, 0x2b, 0x65, 0x6e, 3, 0x21, 0];

struct Length(usize);
impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}
fn expand<const N: usize>(key: &hkdf::Prk, label: String) -> io::Result<[u8; N]> {
    let mut output = [0; N];
    key.expand(&[label.as_bytes()], Length(N))
        .map_err(|_| denied())?
        .fill(&mut output)
        .map_err(|_| denied())?;
    Ok(output)
}

// Reproduce java.util.Arrays.hashCode and Random.nextBytes for IVs only.
// Key generation and the transmitted salt always use OS randomness.
fn java_ivs(signature: &[u8]) -> ([u8; 16], [u8; 16]) {
    let seed = signature.iter().fold(1_i32, |h, b| {
        h.wrapping_mul(31).wrapping_add(i32::from(*b as i8))
    });
    const MULT: u64 = 0x5deece66d;
    let mut state = (seed as u64) ^ MULT;
    let mut next = || {
        let mut iv = [0; 16];
        for chunk in iv.as_chunks_mut::<4>().0 {
            state = state.wrapping_mul(MULT).wrapping_add(11) & ((1 << 48) - 1);
            chunk.copy_from_slice(&((state >> 16) as u32).to_le_bytes());
        }
        iv
    };
    (next(), next())
}

fn derive(
    secret: &[u8],
    salt: [u8; 8],
    name: &str,
    server: &[u8],
    client: &[u8],
    signature: &[u8],
) -> io::Result<(Session, String)> {
    let mut full_salt = salt.to_vec();
    for n in [
        3195254534265565831_u64,
        8302438179253405948,
        6794457759077931664,
    ] {
        full_salt.extend(n.to_be_bytes())
    }
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &full_salt).extract(secret);
    let params = format!("a=;b={name}");
    let connection = format!("{params};protocol={}", crate::PROTOCOL);
    let verify = expand::<32>(&prk, format!("verify;{params}"))?;
    let integrity = [
        crate::PROTOCOL.to_be_bytes().as_slice(),
        b"+",
        &salt,
        b"+\x01++",
        server,
        b"+",
        name.as_bytes(),
        b"+",
        client,
    ]
    .concat();
    let proof = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &verify), &integrity);
    if !bool::from(proof.as_ref().ct_eq(signature)) {
        return Err(denied());
    }
    let auth = expand::<32>(&prk, format!("authenticate;{params}"))?;
    let digest = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, &auth),
        &[server, b"+", client].concat(),
    );
    let hash = data_encoding::BASE32HEX.encode(&digest.as_ref()[..25]);
    let (out_iv, in_iv) = java_ivs(signature);
    Ok((
        Session {
            inbound: expand(&prk, format!("b_to_a;{connection}"))?,
            outbound: expand(&prk, format!("a_to_b;{connection}"))?,
            in_iv,
            out_iv,
            properties: vec![],
        },
        hash,
    ))
}

#[derive(serde::Deserialize)]
struct Profile {
    name: String,
    id: String,
    #[serde(default)]
    properties: Vec<Attribute>,
}
#[derive(serde::Deserialize)]
struct Attribute {
    name: String,
    value: String,
    signature: Option<String>,
}

fn verify(data: &[u8], name: &str, claimed: [u8; 16]) -> io::Result<Vec<Property>> {
    let profile: Profile = serde_json::from_slice(data).map_err(|_| denied())?;
    if profile.name != name
        || profile.id.len() != 32
        || !profile.id.bytes().all(|b| b.is_ascii_hexdigit())
        || u128::from_str_radix(&profile.id, 16)
            .map_err(|_| denied())?
            .to_be_bytes()
            != claimed
    {
        return Err(denied());
    }
    // Forward only Mojang's signed textures (skin/cape) from the HTTPS result.
    let mut props = vec![];
    for attr in profile
        .properties
        .into_iter()
        .filter(|a| a.name == "textures")
    {
        let signed = attr.signature.ok_or_else(denied)?;
        if !props.is_empty()
            || signed.is_empty()
            || signed.len() > 1024
            || attr.value.is_empty()
            || attr.value.len() > 16384
            || data_encoding::BASE64.decode(signed.as_bytes()).is_err()
            || data_encoding::BASE64.decode(attr.value.as_bytes()).is_err()
        {
            return Err(denied());
        }
        props.push((attr.name, attr.value, Some(signed)));
    }
    Ok(props)
}
/// Cosmetic data only. Neither the name lookup nor the signed profile can
/// replace the connection's UUID or turn an offline session into a verified one.
pub fn offline_textures(name: &str) -> Vec<Property> {
    use std::sync::{OnceLock, mpsc};
    static LOOKUPS: OnceLock<Option<mpsc::SyncSender<SkinRequest>>> = OnceLock::new();
    if !valid_skin_name(name) {
        return vec![];
    }
    let Some(tx) = LOOKUPS.get_or_init(|| {
        if std::env::var("OBSIDIAN_OFFLINE_SKINS").as_deref() != Ok("1")
            || std::env::var_os("OBSIDIAN_STANDALONE_LAB").is_some()
        {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(8);
        std::thread::Builder::new()
            .name("skin-lookup".into())
            .spawn(move || skin_worker(rx))
            .ok()?;
        Some(tx)
    }) else {
        return vec![];
    };
    let (reply, result) = mpsc::sync_channel(1);
    let request = SkinRequest {
        name: name.to_ascii_lowercase(),
        deadline: std::time::Instant::now() + SKIN_WAIT,
        reply,
    };
    if tx.try_send(request).is_err() {
        return vec![];
    }
    // Only this login thread waits. No external API can stall the tick loop.
    result.recv_timeout(SKIN_WAIT).unwrap_or_default()
}

const SKIN_WAIT: Duration = Duration::from_millis(1800);
struct SkinRequest {
    name: String,
    deadline: std::time::Instant,
    reply: std::sync::mpsc::SyncSender<Vec<Property>>,
}

fn valid_skin_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn skin_worker(rx: std::sync::mpsc::Receiver<SkinRequest>) {
    use std::{collections::VecDeque, time::Instant};
    let http = ureq::AgentBuilder::new().redirects(0).build();
    let mut cache: VecDeque<(String, Instant, Vec<Property>)> = VecDeque::new();
    let mut attempts = VecDeque::new();
    for req in rx {
        let now = Instant::now();
        if now >= req.deadline {
            continue;
        }
        cache.retain(|(_, expires, _)| *expires > now);
        if let Some((_, _, props)) = cache.iter().find(|(key, _, _)| *key == req.name) {
            let _ = req.reply.try_send(props.clone());
            continue;
        }
        // Keep bursts of arbitrary offline names from flooding public APIs.
        while attempts
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(600))
        {
            attempts.pop_front();
        }
        if attempts.len() >= 240 {
            continue;
        }
        attempts.push_back(now);
        let props = lookup_skin(&req.name, |url| {
            let remaining = req.deadline.checked_duration_since(Instant::now())?;
            if remaining.is_zero() {
                return None;
            }
            let response = http.get(url).timeout(remaining).call().ok()?;
            if response.status() != 200 {
                return None;
            }
            let mut bytes = vec![];
            response
                .into_reader()
                .take(32769)
                .read_to_end(&mut bytes)
                .ok()?;
            (bytes.len() <= 32768).then_some(bytes)
        })
        .unwrap_or_default();
        let ttl = if props.is_empty() { 60 } else { 1800 };
        if cache.len() >= 256 {
            cache.pop_front();
        }
        cache.push_back((
            req.name,
            Instant::now() + Duration::from_secs(ttl),
            props.clone(),
        ));
        let _ = req.reply.try_send(props);
    }
}

fn lookup_skin(
    name: &str,
    mut fetch: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Option<Vec<Property>> {
    if !valid_skin_name(name) {
        return None;
    }
    let directory = fetch(&format!(
        "https://api.minecraftservices.com/minecraft/profile/lookup/name/{name}"
    ))?;
    let profile: Profile = serde_json::from_slice(&directory).ok()?;
    if !profile.name.eq_ignore_ascii_case(name)
        || profile.id.len() != 32
        || !profile.id.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let id = u128::from_str_radix(&profile.id, 16).ok()?.to_be_bytes();
    let signed = fetch(&format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{}?unsigned=false",
        profile.id
    ))?;
    verify(&signed, &profile.name, id).ok()
}

impl Server {
    pub fn new() -> Self {
        Self {
            http: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(8))
                .build(),
        }
    }
    // Transport negotiation alone never grants admission. Only authenticate()
    // can return the resulting session to the login state machine.
    fn exchange(socket: &mut TcpStream, name: &str) -> io::Result<(Session, String)> {
        let private =
            agreement::EphemeralPrivateKey::generate(&agreement::X25519, &SystemRandom::new())
                .map_err(|_| denied())?;
        let public = private.compute_public_key().map_err(|_| denied())?;
        let server = [SPKI, public.as_ref()].concat();
        let mut salt = [0; 8];
        OsRng.fill_bytes(&mut salt);
        let mut request = salt.to_vec();
        string(&mut request, "");
        var(&mut request, server.len() as i32);
        request.extend(&server);
        request.push(1);
        send(socket, (1, request))?;
        let (1, body) = read(socket)? else {
            return Err(denied());
        };
        let mut rest = body.as_slice();
        if int(&mut rest)? != 44 || rest.len() != 44 + 32 || !rest.starts_with(SPKI) {
            return Err(denied());
        }
        let (client, signature) = rest.split_at(44);
        let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, &client[SPKI.len()..]);
        agreement::agree_ephemeral(private, &peer, |secret| {
            derive(secret, salt, name, &server, client, signature)
        })
        .map_err(|_| denied())?
    }

    pub fn authenticate(
        &self,
        socket: &mut TcpStream,
        name: &str,
        claimed: [u8; 16],
    ) -> io::Result<Session> {
        let (mut session, hash) = Self::exchange(socket, name)?;
        let response = self
            .http
            .get("https://sessionserver.mojang.com/session/minecraft/hasJoined")
            .query("username", name)
            .query("serverId", &hash)
            .call()
            .map_err(|_| denied())?;
        if response.status() != 200 {
            return Err(denied());
        }
        let mut data = Vec::new();
        response.into_reader().take(65537).read_to_end(&mut data)?;
        if data.len() > 65536 {
            return Err(denied());
        }
        session.properties = verify(&data, name, claimed)?;
        Ok(session)
    }
}
pub struct Reader(TcpStream, Option<Decryptor<Aes128>>);
pub struct Writer(TcpStream, Option<Encryptor<Aes128>>);

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        if let Some(cipher) = &mut self.1 {
            cipher.decrypt(&mut buf[..n]);
        }
        Ok(n)
    }
}
impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(cipher) = &mut self.1 else {
            return self.0.write(buf);
        };
        let mut data = buf.to_vec();
        cipher.encrypt(&mut data);
        self.0.write_all(&data)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl Writer {
    /// The caller discards the batch after sending, so encryption may mutate it.
    /// A failed write is terminal, because the session cipher is continuous.
    pub fn write_batch(&mut self, data: &mut [u8]) -> io::Result<()> {
        if let Some(cipher) = &mut self.1 {
            cipher.encrypt(data);
        }
        self.0.write_all(data)
    }
    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        self.0.shutdown(how)
    }
}

pub fn activate(s: TcpStream, secret: Option<Session>) -> io::Result<(Reader, Writer)> {
    let (dec, enc) = if let Some(key) = secret {
        (
            Some(Decryptor::new(&key.inbound.into(), &key.in_iv.into())),
            Some(Encryptor::new(&key.outbound.into(), &key.out_iv.into())),
        )
    } else {
        (None, None)
    };
    Ok((Reader(s.try_clone()?, dec), Writer(s, enc)))
}

/// Modern Velocity forwarding version 1. The backend transport is local only.
/// The authenticated profile is authoritative, never the Login Start UUID.
pub struct Velocity(hmac::Key);

impl Velocity {
    pub fn from_env(
        network: &crate::settings::Network,
        local_admin: bool,
    ) -> io::Result<Option<Self>> {
        let Some(value) = std::env::var_os("OBSIDIAN_VELOCITY_SECRET") else {
            return Ok(None);
        };
        if !network.bind.is_loopback() || network.online_mode || local_admin {
            return Err(io::Error::other(
                "Velocity requires a loopback bind, online_mode=false and local_admin=false",
            ));
        }
        let value = value.to_str().ok_or_else(denied)?;
        if value.len() < 16 || value.trim() != value {
            return Err(io::Error::other(
                "Expected a Velocity secret of at least 16 bytes without surrounding whitespace",
            ));
        }
        Ok(Some(Self(hmac::Key::new(
            hmac::HMAC_SHA256,
            value.as_bytes(),
        ))))
    }

    pub fn forward(
        &self,
        stream: &mut TcpStream,
        expected: &str,
    ) -> io::Result<([u8; 16], Vec<Property>)> {
        if !stream.peer_addr()?.ip().to_canonical().is_loopback() {
            return Err(denied());
        }
        let transaction = (OsRng.next_u32() >> 1) as i32;
        let mut request = vec![];
        var(&mut request, transaction);
        string(&mut request, "velocity:player_info");
        request.push(1);
        send(stream, (4, request))?;
        let (2, body) = read(stream)? else {
            return Err(denied());
        };
        self.parse(&body, transaction, expected)
    }

    fn parse(
        &self,
        mut payload: &[u8],
        transaction: i32,
        expected: &str,
    ) -> io::Result<([u8; 16], Vec<Property>)> {
        use crate::wire::{bytes, text};
        if int(&mut payload)? != transaction || bytes::<1>(&mut payload)? != [1] {
            return Err(denied());
        }
        let mac = bytes::<32>(&mut payload)?;
        hmac::verify(&self.0, payload, &mac).map_err(|_| denied())?;
        if int(&mut payload)? != 1 {
            return Err(denied());
        }
        let _ip: std::net::IpAddr = text(&mut payload, 45)?.parse().map_err(|_| denied())?;
        let uuid = bytes::<16>(&mut payload)?;
        if uuid == [0; 16] || text(&mut payload, 16)? != expected {
            return Err(denied());
        }
        let count = int(&mut payload)?;
        if !(0..=16).contains(&count) {
            return Err(denied());
        }
        let mut properties = vec![];
        for _ in 0..count {
            let key = text(&mut payload, 64)?;
            let value = text(&mut payload, 16384)?;
            let signature = match bytes::<1>(&mut payload)? {
                [0] => None,
                [1] => Some(text(&mut payload, 1024)?),
                _ => return Err(denied()),
            };
            if key.is_empty() || properties.iter().any(|p: &Property| p.0 == key) {
                return Err(denied());
            }
            properties.push((key, value, signature));
        }
        if !payload.is_empty() {
            return Err(denied());
        }
        Ok((uuid, properties))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{bytes, receive, text, transmit};
    use std::{net::TcpListener, thread};

    #[test]
    fn offline_lookup_matches_canonical_profile_and_forwards_only_textures() {
        let directory = br#"{"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
        let signed = br#"{"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","properties":[{"name":"textures","value":"YQ==","signature":"Yg=="},{"name":"other","value":"X"}]}"#;
        let props = lookup_skin("alex", |url| match url {
            "https://api.minecraftservices.com/minecraft/profile/lookup/name/alex" => {
                Some(directory.to_vec())
            }
            "https://sessionserver.mojang.com/session/minecraft/profile/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa?unsigned=false" => {
                Some(signed.to_vec())
            }
            _ => panic!("unexpected lookup URL"),
        });
        assert_eq!(
            props,
            Some(vec![(
                "textures".into(),
                "YQ==".into(),
                Some("Yg==".into())
            )])
        );
    }

    #[test]
    fn offline_lookup_fails_closed_on_missing_or_inconsistent_profiles() {
        for invalid in ["", "ab", "12345678901234567", "A/B", "A?B", "A B"] {
            assert!(lookup_skin(invalid, |_| panic!("unexpected lookup")).is_none());
        }
        assert!(lookup_skin("Alex", |_| None).is_none());
        let directory = br#"{"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
        for bad in [
            r#"{"name":"Alex","id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}"#,
            r#"{"name":"Steve","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#,
            r#"{"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","properties":[{"name":"textures","value":"YQ=="}]}"#,
            "not JSON",
        ] {
            let mut replies = [directory.to_vec(), bad.as_bytes().to_vec()].into_iter();
            assert!(lookup_skin("Alex", |_| replies.next()).is_none());
        }
    }

    fn loopback() -> io::Result<(TcpStream, TcpStream)> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let client = TcpStream::connect(listener.local_addr()?)?;
        let (server, _) = listener.accept()?;
        for socket in [&client, &server] {
            socket.set_read_timeout(Some(Duration::from_secs(5)))?;
            socket.set_write_timeout(Some(Duration::from_secs(5)))?;
        }
        Ok((client, server))
    }

    #[test]
    fn online_transport_over_tcp() -> io::Result<()> {
        // A transport-only peer, not an account. No login success packet or
        // session service request is issued by this test.
        let (mut client, mut server) = loopback()?;
        let exchange = thread::spawn(move || {
            let (session, hash) = Server::exchange(&mut server, "Alex")?;
            let (mut rx, mut tx) = activate(server, Some(session))?;
            for n in [3, 256, 4096] {
                let frame = receive(&mut rx, Some(256))?;
                assert_eq!(frame, (42, vec![77; n]));
                let mut batch = vec![];
                crate::wire::append_frame(&mut batch, (43, vec![31; n]), Some(256))?;
                crate::wire::append_frame(&mut batch, (44, vec![]), Some(256))?;
                tx.write_batch(&mut batch)?;
            }
            Ok::<_, io::Error>(hash)
        });
        let (id, request) = read(&mut client)?;
        assert_eq!(id, 1);
        let mut r = request.as_slice();
        let salt = bytes::<8>(&mut r)?;
        assert_eq!(text(&mut r, 20)?, "");
        assert_eq!(int(&mut r)?, 44);
        let server_der = bytes::<44>(&mut r)?;
        assert_eq!(&server_der[..12], SPKI);
        assert_eq!(r, [1]);

        let private =
            agreement::EphemeralPrivateKey::generate(&agreement::X25519, &SystemRandom::new())
                .unwrap();
        let public = private.compute_public_key().unwrap();
        let client_der = [SPKI, public.as_ref()].concat();
        let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, &server_der[12..]);
        let mut full_salt = salt.to_vec();
        for n in [
            3195254534265565831_u64,
            8302438179253405948,
            6794457759077931664,
        ] {
            full_salt.extend(n.to_be_bytes());
        }
        let prk = agreement::agree_ephemeral(private, &peer, |shared| {
            hkdf::Salt::new(hkdf::HKDF_SHA256, &full_salt).extract(shared)
        })
        .unwrap();
        let verify = expand::<32>(&prk, "verify;a=;b=Alex".into())?;
        let mut integrity = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, &verify));
        integrity.update(&779_i32.to_be_bytes());
        integrity.update(b"+");
        integrity.update(&salt);
        integrity.update(b"+\x01++");
        integrity.update(&server_der);
        integrity.update(b"+Alex+");
        integrity.update(&client_der);
        let signature = integrity.sign();
        let mut response = vec![44];
        response.extend(&client_der);
        response.extend(signature.as_ref());
        send(&mut client, (1, response))?;

        let (in_iv, out_iv) = java_ivs(signature.as_ref());
        let inbound = expand::<16>(&prk, "a_to_b;a=;b=Alex;protocol=779".into())?;
        let outbound = expand::<16>(&prk, "b_to_a;a=;b=Alex;protocol=779".into())?;
        let mut rx = Reader(
            client.try_clone()?,
            Some(Decryptor::new(&inbound.into(), &in_iv.into())),
        );
        let mut tx = Writer(
            client,
            Some(Encryptor::new(&outbound.into(), &out_iv.into())),
        );
        for n in [3, 256, 4096] {
            transmit(&mut tx, (42, vec![77; n]), Some(256))?;
            assert_eq!(receive(&mut rx, Some(256))?, (43, vec![31; n]));
            assert_eq!(receive(&mut rx, Some(256))?, (44, vec![]));
        }
        let key = expand::<32>(&prk, "authenticate;a=;b=Alex".into())?;
        let mut auth = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, &key));
        auth.update(&server_der);
        auth.update(b"+");
        auth.update(&client_der);
        assert_eq!(
            exchange.join().unwrap()?,
            data_encoding::BASE32HEX.encode(&auth.sign().as_ref()[..25])
        );
        Ok(())
    }

    #[test]
    fn online_login_rejects_declined_exchange() -> io::Result<()> {
        let (mut client, mut server) = loopback()?;
        let denied_login =
            thread::spawn(move || Server::new().authenticate(&mut server, "Alex", [17; 16]));
        assert_eq!(read(&mut client)?.0, 1);
        send(&mut client, (3, vec![]))?;
        assert!(
            matches!(denied_login.join().unwrap(),Err(e) if e.kind()==io::ErrorKind::PermissionDenied)
        );
        Ok(())
    }

    #[test]
    fn velocity_query_over_tcp() -> io::Result<()> {
        let (mut client, mut server) = loopback()?;
        let secret = b"local-test-velocity-only";
        let forwarding = thread::spawn(move || {
            let proxy = Velocity(hmac::Key::new(hmac::HMAC_SHA256, secret));
            proxy.forward(&mut server, "Alex")
        });
        let (id, request) = read(&mut client)?;
        assert_eq!(id, 4);
        let mut fields = request.as_slice();
        let transaction = int(&mut fields)?;
        assert_eq!(text(&mut fields, 64)?, "velocity:player_info");
        assert_eq!(fields, [1]);
        let mut profile = vec![1];
        string(&mut profile, "192.0.2.9");
        profile.extend([17; 16]);
        string(&mut profile, "Alex");
        profile.push(1);
        string(&mut profile, "textures");
        string(&mut profile, "YQ==");
        profile.push(1);
        string(&mut profile, "Yg==");
        let mut response = vec![];
        var(&mut response, transaction);
        response.push(1);
        response.extend(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, secret), &profile).as_ref());
        response.extend(profile);
        send(&mut client, (2, response))?;
        let (uuid, props) = forwarding.join().unwrap()?;
        assert_eq!(uuid, [17; 16]);
        assert_eq!(
            props,
            vec![("textures".into(), "YQ==".into(), Some("Yg==".into()))]
        );
        Ok(())
    }
    #[test]
    fn velocity_requires_an_authenticated_profile() {
        let proxy = Velocity(hmac::Key::new(hmac::HMAC_SHA256, b"test-only-secret-value"));
        let mut profile = vec![1];
        string(&mut profile, "2001:db8::1");
        profile.extend([17; 16]);
        string(&mut profile, "Alex");
        profile.push(1);
        string(&mut profile, "textures");
        string(&mut profile, "YWJj");
        profile.push(0);
        let signed = |p: &[u8]| [&[7, 1][..], hmac::sign(&proxy.0, p).as_ref(), p].concat();
        let mut body = signed(&profile);
        let (uuid, props) = proxy.parse(&body, 7, "Alex").unwrap();
        assert_eq!(uuid, [17; 16]);
        assert_eq!(props[0].0, "textures");
        assert!(proxy.parse(&body, 8, "Alex").is_err());
        assert!(proxy.parse(&body, 7, "Steve").is_err());
        body[2] ^= 1;
        assert!(proxy.parse(&body, 7, "Alex").is_err());
        profile.push(0);
        assert!(proxy.parse(&signed(&profile), 7, "Alex").is_err());
        profile.pop();
        profile[0] = 4;
        assert!(proxy.parse(&signed(&profile), 7, "Alex").is_err());
    }
    #[test]
    fn client_779_vector() {
        // Disposable interoperability fixture from the installed Java 26.4.1
        // SessionKeyExchange, SessionKeys and StreamCryptoUtils. No account data.
        let hex = |s: &str| data_encoding::HEXLOWER.decode(s.as_bytes()).unwrap();
        let secret = hex("6c0ca01eff9e3b6f1aae647ebbe7e1d1a468e4fc1c6283e682b3e8327ec21538");
        let server = hex(
            "302a300506032b656e03210016b8d13e712238e3c0086adb9e1e99435f01223d661d0eb1a335b74d7d8f0763",
        );
        let client = hex(
            "302a300506032b656e0321008695fcd1fc8499371659ee82c762092171c36fb705b4b7e42f524c481a457a03",
        );
        let signature = hex("dfdae61458888389c5bfbb52b8bf763bc12b6690d23cbc528363f146c13b38b1");
        let derive_session = |name| {
            derive(
                &secret,
                1234567_i64.to_be_bytes(),
                name,
                &server,
                &client,
                &signature,
            )
        };
        assert!(derive_session("Steve").is_err());
        let (keys, digest) = derive_session("Alex").unwrap();
        assert_eq!(digest, "54UHUH89AQ58H1V3CDB1TAJHD8BV0SCTEKKNDFU7");
        assert_eq!(
            keys.outbound.as_slice(),
            hex("2621ac4259b093fdc91c0d6d3c79da62")
        );
        assert_eq!(
            keys.inbound.as_slice(),
            hex("0d2abb9f8a725cae10745f3386814b5f")
        );
        assert_eq!(
            keys.out_iv.as_slice(),
            hex("6613310cf9a23841168dfb9fd7612f52")
        );
        assert_eq!(
            keys.in_iv.as_slice(),
            hex("008c4ab722267a686e3132406c4c4b3a")
        );
    }
    #[test]
    fn textures_require_signature_and_unique_entry() {
        let mut profile = serde_json::json!({"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","properties":[{"name":"textures","value":"YQ==","signature":"Yg=="}]});
        let check =
            |p: &serde_json::Value| verify(&serde_json::to_vec(p).unwrap(), "Alex", [170; 16]);
        assert_eq!(check(&profile).unwrap().len(), 1);
        let duplicate = profile["properties"][0].clone();
        profile["properties"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        assert!(check(&profile).is_err());
        profile["properties"].as_array_mut().unwrap().pop();
        profile["properties"][0]["signature"] = serde_json::Value::Null;
        assert!(check(&profile).is_err());
    }
    #[test]
    fn identity_must_match() {
        let profile = br#"{"name":"Alex","id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
        assert!(verify(profile, "Alex", [170; 16]).is_ok());
        assert!(verify(profile, "Steve", [170; 16]).is_err());
        assert!(verify(profile, "Alex", [0; 16]).is_err());
        assert!(verify(b"", "Alex", [170; 16]).is_err());
    }
    #[test]
    fn fragmented_stream() {
        let key = [9u8; 16];
        let mut enc = Encryptor::<Aes128>::new(&key.into(), &key.into());
        let mut dec = Decryptor::<Aes128>::new(&key.into(), &key.into());
        let mut bytes = *b"first frame, second frame";
        for chunk in bytes.chunks_mut(7) {
            enc.encrypt(chunk)
        }
        for chunk in bytes.chunks_mut(3) {
            dec.decrypt(chunk)
        }
        assert_eq!(&bytes, b"first frame, second frame");
    }
}
