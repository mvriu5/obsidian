//! Connection accounting for play traffic. Network I/O and sleeps are confined
//! to connection threads. The tick loop only updates counters and reads limits.
use crate::settings::Network;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    io,
    net::IpAddr,
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static WAKE: Condvar = Condvar::new();
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
pub fn cache(hit: bool) {
    if hit { &HITS } else { &MISSES }.fetch_add(1, Relaxed);
}

#[derive(Default)]
struct State {
    links: HashMap<i32, Link>,
    queue: VecDeque<(i32, bool)>,
    recent: HashMap<[u8; 16], Instant>,
    attempts: HashMap<IpAddr, (Instant, u32)>,
    grace: Duration,
    limit: usize,
    adaptive: bool,
}

pub fn configure(n: &Network) {
    let mut s = STATE.lock().unwrap();
    s.grace = Duration::from_secs(n.reconnect_grace_seconds);
    s.limit = n.login_queue;
    s.adaptive = n.adaptive_delivery;
}
pub fn login_allowed(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    let mut s = STATE.lock().unwrap();
    let now = Instant::now();
    if s.attempts.len() >= 4096 {
        s.attempts
            .retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(10));
        if s.attempts.len() >= 4096 && !s.attempts.contains_key(&ip) {
            return false;
        }
    }
    let (start, n) = s.attempts.entry(ip).or_insert((now, 0));
    if now.duration_since(*start) >= Duration::from_secs(10) {
        *start = now;
        *n = 0;
    }
    *n = n.saturating_add(1);
    *n <= 12
}

impl State {
    fn enqueue(&mut self, id: i32, priority: bool) {
        let at = if priority {
            self.queue
                .iter()
                .position(|v| !v.1)
                .unwrap_or(self.queue.len())
        } else {
            self.queue.len()
        };
        self.queue.insert(at, (id, priority));
    }
}

pub struct Connection {
    id: i32,
    traffic: Arc<Traffic>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        STATE.lock().unwrap().links.remove(&self.id);
        WAKE.notify_all();
    }
}

pub fn admit(
    id: i32,
    uuid: [u8; 16],
    verified: bool,
    n: &Network,
) -> Result<Connection, &'static str> {
    let mut s = STATE.lock().unwrap();
    let now = Instant::now();
    let until = now + Duration::from_secs(n.login_wait_seconds);
    s.recent.retain(|_, t| *t > now);
    let returning = verified && s.recent.contains_key(&uuid);
    if (s.links.len() >= n.max_players || !s.queue.is_empty()) && s.queue.len() >= s.limit {
        return Err("Server and login queue are full.");
    }
    s.enqueue(id, returning);
    loop {
        let now = Instant::now();
        if now >= until || crate::STOP.load(Relaxed) {
            s.queue.retain(|v| v.0 != id);
            WAKE.notify_all();
            return Err("No slot became available. Please reconnect.");
        }
        if s.links.len() < n.max_players && s.queue.front().is_some_and(|v| v.0 == id) {
            s.queue.pop_front();
            if returning {
                s.recent.remove(&uuid);
            }
            let traffic = Arc::new(Traffic::default());
            s.links.insert(id, Link::new(traffic.clone()));
            WAKE.notify_all();
            return Ok(Connection { id, traffic });
        }
        s = WAKE
            .wait_timeout(s, (until - now).min(Duration::from_millis(250)))
            .unwrap()
            .0;
    }
}

pub fn depart(uuid: [u8; 16], verified: bool) {
    if !verified {
        return;
    }
    let mut s = STATE.lock().unwrap();
    let grace = s.grace;
    if !grace.is_zero() {
        let now = Instant::now();
        s.recent.retain(|_, until| *until > now);
        if s.recent.len() < 2048 {
            s.recent.insert(uuid, now + grace);
        }
    }
}

#[derive(Default)]
struct Traffic {
    up: AtomicU64,
    down: AtomicU64,
    completed: AtomicU64,
    write_us: AtomicU64,
}

impl Connection {
    pub fn received(&self, n: usize) {
        self.traffic.up.fetch_add(n as u64, Relaxed);
    }
    pub fn delivery(&self, kib: usize) -> Delivery {
        Delivery {
            traffic: self.traffic.clone(),
            rate: (kib * 1024) as f64,
            next: Instant::now(),
        }
    }
}

pub struct Delivery {
    traffic: Arc<Traffic>,
    rate: f64,
    next: Instant,
}
impl Delivery {
    pub fn constrained(&self) -> bool {
        self.next.saturating_duration_since(Instant::now()) > Duration::from_millis(100)
    }
    pub fn send(
        &mut self,
        count: usize,
        len: usize,
        send: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        // Allow a quarter second burst. Account for the entire frame even when
        // larger than the burst, with debt repaid before subsequent writes.
        let start = Instant::now();
        let burst = Duration::from_millis(250);
        while self.next.saturating_duration_since(Instant::now()) > burst {
            if crate::STOP.load(Relaxed) {
                break;
            }
            let wait = self
                .next
                .saturating_duration_since(Instant::now())
                .saturating_sub(burst);
            std::thread::sleep(wait.min(Duration::from_millis(25)));
        }
        self.next = self.next.max(Instant::now()) + Duration::from_secs_f64(len as f64 / self.rate);
        send()?;
        self.traffic
            .write_us
            .fetch_max(start.elapsed().as_micros() as u64, Relaxed);
        self.traffic.down.fetch_add(len as u64, Relaxed);
        self.traffic.completed.fetch_add(count as u64, Relaxed);
        Ok(())
    }
}

struct Link {
    traffic: Arc<Traffic>,
    queued: u64,
    joined: bool,
    ping: Option<u64>,
    smooth: u64,
    jitter: u64,
    sample: Instant,
    up: u64,
    down: u64,
    write_ms: u64,
    terrain: usize,
}
impl Link {
    fn new(traffic: Arc<Traffic>) -> Self {
        Self {
            traffic,
            queued: 0,
            joined: false,
            ping: None,
            smooth: 0,
            jitter: 0,
            sample: Instant::now(),
            up: 0,
            down: 0,
            write_ms: 0,
            terrain: 4,
        }
    }
    fn backlog(&self) -> u64 {
        self.queued
            .saturating_sub(self.traffic.completed.load(Relaxed))
    }
    fn measure(&mut self, ms: u64) {
        if let Some(old) = self.ping {
            self.jitter = (3 * self.jitter + old.abs_diff(ms) + 2) / 4;
            self.smooth = (3 * self.smooth + ms + 2) / 4;
        } else {
            self.smooth = ms
        }
        self.ping = Some(ms);
    }
    fn quality(&self) -> &'static str {
        let pending = self.backlog();
        if pending >= 128 || self.write_ms >= 100 || self.smooth >= 250 || self.jitter >= 70 {
            "poor"
        } else if pending >= 48 || self.write_ms >= 40 || self.smooth >= 140 || self.jitter >= 35 {
            "fair"
        } else if self.ping.is_none() {
            "pending"
        } else if self.smooth >= 60 || self.jitter >= 12 {
            "good"
        } else {
            "excellent"
        }
    }
    fn tick(&mut self, limit: usize, adaptive: bool) -> usize {
        let elapsed = self.sample.elapsed().as_secs_f64();
        if elapsed >= 1. {
            self.sample = Instant::now();
            self.up = (self.traffic.up.swap(0, Relaxed) as f64 / elapsed) as u64;
            self.down = (self.traffic.down.swap(0, Relaxed) as f64 / elapsed) as u64;
            self.write_ms = self.traffic.write_us.swap(0, Relaxed) / 1000;
            self.terrain = (self.terrain + 1).min(12);
        }
        if !adaptive {
            self.terrain = limit;
            return limit;
        }
        self.terrain = self
            .terrain
            .min(match self.quality() {
                "poor" => 1,
                "fair" => 3,
                "good" => 8,
                _ => 12,
            })
            .min(limit);
        self.terrain
    }
}

pub fn joined(id: i32) {
    if let Some(v) = STATE.lock().unwrap().links.get_mut(&id) {
        v.joined = true;
    }
}
pub fn queued(id: i32) {
    if let Some(v) = STATE.lock().unwrap().links.get_mut(&id) {
        v.queued += 1;
    }
}
pub fn ping(id: i32, ms: u64) {
    if let Some(v) = STATE.lock().unwrap().links.get_mut(&id) {
        v.measure(ms);
    }
}
pub fn latency(id: i32, raw: u64) -> u64 {
    let s = STATE.lock().unwrap();
    if !s.adaptive {
        return raw;
    }
    s.links
        .get(&id)
        .filter(|v| v.ping.is_some())
        .map_or(raw, |v| {
            v.smooth
                .clamp(raw.saturating_sub(30), raw.saturating_add(15))
        })
}
pub fn terrain(id: i32, limit: usize) -> usize {
    let mut s = STATE.lock().unwrap();
    let adaptive = s.adaptive;
    s.links
        .get_mut(&id)
        .map_or(limit, |v| v.tick(limit, adaptive))
}
pub fn send_entity(id: i32, distance_squared: f64, tick: u64) -> bool {
    if distance_squared <= 32. * 32. {
        return true;
    }
    let s = STATE.lock().unwrap();
    if !s.adaptive {
        return true;
    }
    let Some(v) = s.links.get(&id) else {
        return true;
    };
    match v.quality() {
        "poor" => tick.is_multiple_of(4),
        "fair" => tick.is_multiple_of(2),
        _ => true,
    }
}
pub fn snapshot() -> Value {
    let (waiting, limit, grace, connections) = {
        let s = STATE.lock().unwrap();
        let connections = s
            .links
            .iter()
            .filter(|(_, l)| l.joined)
            .map(|(&id, l)| {
                (
                    id,
                    l.ping,
                    l.jitter,
                    l.quality(),
                    l.up,
                    l.down,
                    l.write_ms,
                    l.terrain,
                    l.backlog(),
                )
            })
            .collect::<Vec<_>>();
        (s.queue.len(), s.limit, s.grace.as_secs(), connections)
    };
    let rows:Vec<_>=connections.into_iter().map(|(id,ping,jitter,quality,up,down,write,terrain,backlog)|json!({
 "id":id,"ping":ping,"jitter":jitter,"quality":quality,"upBps":up,"downBps":down,"writeMs":write,"terrain":terrain,"backlog":backlog
 })).collect();
    json!({"waiting":waiting,"limit":limit,"grace":grace,"cacheHits":HITS.load(Relaxed),"cacheMisses":MISSES.load(Relaxed),"connections":rows})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn priority_preserves_fifo_for_each_group() {
        let mut s = State::default();
        for (id, priority) in [(1, false), (2, true), (3, false), (4, true)] {
            s.enqueue(id, priority)
        }
        assert_eq!(
            s.queue.into_iter().map(|p| p.0).collect::<Vec<_>>(),
            [2, 4, 1, 3]
        );
    }
    #[test]
    fn pressure_throttles_terrain_even_before_first_keepalive() {
        let mut link = Link::new(Arc::default());
        link.queued = 150;
        assert_eq!(link.tick(12, true), 1);
        assert_eq!(link.quality(), "poor");
        link.traffic.completed.store(151, Relaxed);
        assert_eq!(link.backlog(), 0);
        assert_eq!(link.tick(12, false), 12);
        link.measure(50);
        link.measure(250);
        assert_eq!((link.smooth, link.jitter), (100, 50));
        assert_eq!(link.quality(), "fair");
        assert_eq!(link.tick(12, true), 3);
    }
    #[test]
    fn failed_write_never_counts_as_delivered() {
        let traffic = Arc::new(Traffic::default());
        let mut tx = Delivery {
            traffic: traffic.clone(),
            rate: 65536.,
            next: Instant::now(),
        };
        tx.send(2, 8192, || Ok(())).unwrap();
        assert!(tx.send(3, 10, || Err(io::Error::other("closed"))).is_err());
        assert_eq!(traffic.down.load(Relaxed), 8192);
        assert_eq!(traffic.completed.load(Relaxed), 2);
    }
}
