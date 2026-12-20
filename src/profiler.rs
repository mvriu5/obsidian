//! Timers only touch the simulation thread. Historical I/O is handled by a
//! separate bounded writer and contains aggregates, never names or addresses.
use super::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

const MINUTES: usize = 1440;
const LIVE_SECONDS: usize = 61;
thread_local! {static STATE: RefCell<Option<Profiler>> = const { RefCell::new(None) };}

pub(super) fn start() {
    STATE.with_borrow_mut(|s| *s = Some(Profiler::new()));
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn precision(x: f64) -> f64 {
    (x * 10000.).round() / 10000.
}
fn unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Default, Copy, Clone)]
struct Cost {
    in_count: usize,
    out_count: usize,
    in_bytes: usize,
    out_bytes: usize,
    time: f64,
    bytes: usize,
}
impl Cost {
    fn merge(&mut self, c: Self) {
        self.in_count += c.in_count;
        self.out_count += c.out_count;
        self.in_bytes += c.in_bytes;
        self.out_bytes += c.out_bytes;
        self.time += c.time;
        self.bytes += c.bytes;
    }
    fn rates(&self, duration: f64, ticks: f64) -> Value {
        json!({
            "inPps":precision(self.in_count as f64/duration),"outPps":precision(self.out_count as f64/duration),
            "inKiB":precision(self.in_bytes as f64/1024./duration),"outKiB":precision(self.out_bytes as f64/1024./duration),
            "ms":precision(self.time/ticks),"memoryKiB":precision(self.bytes as f64/1024.)
        })
    }
}
#[derive(Default)]
struct Stage {
    sum: f64,
    peak: f64,
}
impl Stage {
    fn add(&mut self, value: f64) {
        self.sum += value;
        self.peak = self.peak.max(value);
    }
}
#[derive(Default)]
struct Window {
    stages: BTreeMap<&'static str, Stage>,
    costs: HashMap<i32, Cost>,
    ticks: Vec<f64>,
}

pub(super) fn outbound(id: i32, bytes: usize) {
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s {
            let cost = p.window.costs.entry(id).or_default();
            cost.out_count += 1;
            cost.out_bytes += bytes;
        }
    })
}
pub(super) struct Timer {
    id: i32,
    start: Option<Instant>,
    input: Option<usize>,
}
pub(super) fn input(id: i32, bytes: usize) -> Timer {
    let mut result = timer(id);
    result.input = Some(bytes);
    result
}
pub(super) fn player(id: i32) -> Timer {
    timer(id)
}
fn timer(id: i32) -> Timer {
    Timer {
        id,
        start: STATE.with_borrow(|s| s.is_some().then(Instant::now)),
        input: None,
    }
}
impl Drop for Timer {
    fn drop(&mut self) {
        let Some(start) = self.start else { return };
        let elapsed = ms(start);
        STATE.with_borrow_mut(|s| {
            if let Some(p) = s {
                let cost = p.window.costs.entry(self.id).or_default();
                if let Some(bytes) = self.input {
                    cost.in_count += 1;
                    cost.in_bytes += bytes;
                    p.window.stages.entry("input").or_default().add(elapsed);
                }
                cost.time += elapsed;
            }
        })
    }
}
pub(super) struct Tick {
    start: Option<Instant>,
    previous: Option<Instant>,
}
pub(super) fn tick() -> Tick {
    let start = STATE.with_borrow(|s| s.is_some().then(Instant::now));
    Tick {
        start,
        previous: start,
    }
}
impl Tick {
    pub(super) fn mark(&mut self, name: &'static str) {
        let Some(previous) = self.previous else {
            return;
        };
        let elapsed = ms(previous);
        STATE.with_borrow_mut(|s| {
            if let Some(p) = s {
                p.window.stages.entry(name).or_default().add(elapsed);
            }
        });
        self.previous = Some(Instant::now());
    }
}
impl Drop for Tick {
    fn drop(&mut self) {
        let Some(start) = self.start else { return };
        let elapsed = ms(start);
        STATE.with_borrow_mut(|s| {
            if let Some(p) = s
                && p.window.ticks.len() < 2048
            {
                p.window.ticks.push(elapsed);
            }
        });
    }
}
pub(super) fn sample(
    players: &[Player],
    rt: &Runtime,
    m: &Metrics,
    cpu: Option<f32>,
    ram: Option<f64>,
) {
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s {
            p.collect(players, rt, m, cpu, ram)
        }
    });
}
pub(super) fn snapshot() -> Value {
    STATE.with_borrow(|s| {
        s.as_ref().map_or_else(
            || json!({}),
            |p| {
                let mut result = p.view.clone();
                result["minutes"] = Value::Array(p.rows.iter().cloned().collect());
                result
            },
        )
    })
}

fn owned(p: &Player) -> usize {
    size_of::<Player>()
        + p.name.capacity()
        + p.world.capacity()
        + p.properties.capacity() * size_of::<p::Property>()
        + p.properties
            .iter()
            .map(|(k, v, s)| k.capacity() + v.capacity() + s.as_ref().map_or(0, String::capacity))
            .sum::<usize>()
        + p.menu_frames.capacity() * size_of::<Packet>()
        + p.menu_frames
            .iter()
            .map(|(_, data)| data.capacity())
            .sum::<usize>()
        + p.before_match.as_deref().map_or(0, owned)
}

fn percentile(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.;
    }
    let i = (values.len() * 95).div_ceil(100) - 1;
    *values.select_nth_unstable_by(i, f64::total_cmp).1
}

#[derive(Default)]
struct Mean {
    sum: f64,
    n: usize,
}
impl Mean {
    fn add(&mut self, x: f64) {
        if x.is_finite() {
            self.sum += x;
            self.n += 1;
        }
    }
    fn value(&self) -> Option<f64> {
        (self.n > 0).then(|| precision(self.sum / self.n as f64))
    }
}
#[derive(Default)]
struct Bucket {
    ram: Mean,
    cpu: Mean,
    tps: Mean,
    mspt: Mean,
    players: Mean,
    rx: Mean,
    tx: Mean,
    ticks: Vec<f64>,
}
impl Bucket {
    fn seal(mut self, t: u64) -> Value {
        json!({"t":t,"players":self.players.value(),"ram":self.ram.value(),"cpu":self.cpu.value(),"tps":self.tps.value(),"mspt":self.mspt.value(),"inKiB":self.rx.value(),"outKiB":self.tx.value(),"p95":precision(percentile(&mut self.ticks))})
    }
}

struct Profiler {
    window: Window,
    last: Instant,
    minute: Instant,
    bucket: Bucket,
    ram: VecDeque<(Instant, f64)>,
    writer: SyncSender<Value>,
    loaded: Receiver<Feedback>,
    online: bool,
    rows: VecDeque<Value>,
    view: Value,
}
impl Profiler {
    fn new() -> Self {
        let now = Instant::now();
        let (writer, loaded) = worker();
        Self {
            window: Window::default(),
            last: now,
            minute: now,
            bucket: Bucket::default(),
            ram: VecDeque::with_capacity(LIVE_SECONDS),
            writer,
            loaded,
            online: false,
            rows: VecDeque::new(),
            view: json!({}),
        }
    }
    fn collect(
        &mut self,
        players: &[Player],
        rt: &Runtime,
        m: &Metrics,
        cpu: Option<f32>,
        ram: Option<f64>,
    ) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        if dt < 0.5 {
            return;
        }
        self.last = now;
        let mut frame = std::mem::take(&mut self.window);
        let ticks = frame.ticks.len().max(1) as f64;
        let stages:Vec<_>=frame.stages.iter().map(|(name,s)|json!({"name":name,"ms":precision(s.sum/ticks),"peak":precision(s.peak)})).collect();
        let mut all = Cost::default();
        for cost in frame.costs.values() {
            all.merge(*cost);
        }
        let mut arena_cost: HashMap<&str, Cost> = HashMap::new();
        let costs: Vec<_> = players
            .iter()
            .filter(|a| !a.closed)
            .map(|p| {
                let mut cost = frame.costs.get(&p.id).copied().unwrap_or_default();
                cost.bytes = owned(p);
                arena_cost.entry(&p.world).or_default().merge(cost);
                let mut row = cost.rates(dt, ticks);
                row["id"] = json!(p.id);
                row["name"] = json!(p.name);
                row
            })
            .collect();
        let arenas: Vec<_> = rt
            .matches
            .iter()
            .filter_map(|(&slot, r)| {
                let info = r.info.as_ref()?;
                let world = crate::settings::PRACTICE_WORLDS[slot];
                let mut cost = arena_cost.get(world).copied().unwrap_or_default();
                cost.bytes += size_of::<practice::Round>()
                    + rt.blocks.dashboard_cells(world) * size_of::<([i32; 3], i32)>();
                let mut row = cost.rates(dt, ticks);
                row["id"] = json!(slot + 1);
                row["map"] = json!(obsidian_practice::MAPS[info.map]);
                Some(row)
            })
            .collect();
        let p95 = percentile(&mut frame.ticks);
        let mean = frame.ticks.iter().sum::<f64>() / ticks;
        let peak = frame.ticks.iter().copied().fold(0., f64::max);
        if let Some(mib) = ram {
            if self.ram.len() == LIVE_SECONDS {
                self.ram.pop_front();
            }
            self.ram.push_back((now, mib));
            self.bucket.ram.add(mib);
        }
        let growth = growth(&self.ram, now);
        let mut alerts = Vec::new();
        if growth.is_some_and(|delta| delta > 64. && delta > ram.unwrap_or_default() * 0.10) {
            alerts.push(json!({"kind":"memory","message":"Arbeitsspeicher steigt deutlich. Spielerzahl und Arenawechsel prüfen."}));
        }
        if p95 > 50. {
            alerts.push(json!({"kind":"tick","message":"Mehr als 50 ms im 95. Perzentil. Tick-Phasen prüfen."}));
        }
        if let Some(c) = cpu {
            self.bucket.cpu.add(f64::from(c));
        }
        if m.tps > 0. {
            self.bucket.mspt.add(m.mspt);
            self.bucket.tps.add(m.tps);
        }
        self.bucket.players.add(costs.len() as f64);
        self.bucket.rx.add(all.in_bytes as f64 / 1024. / dt);
        self.bucket.tx.add(all.out_bytes as f64 / 1024. / dt);
        self.bucket.ticks.extend_from_slice(&frame.ticks);
        while let Ok(feedback) = self.loaded.try_recv() {
            match feedback {
                Feedback::Loaded(rows) => {
                    self.rows = rows;
                    self.online = true;
                }
                Feedback::Live(ok) => self.online = ok,
            }
        }
        if now.duration_since(self.minute) >= Duration::from_secs(60) {
            let row = std::mem::take(&mut self.bucket).seal(unix());
            self.minute = now;
            if self.writer.try_send(row.clone()).is_err() {
                self.online = false;
            }
            if self.rows.len() >= MINUTES {
                self.rows.pop_front();
            }
            self.rows.push_back(row);
        }
        self.view = json!({"stages":stages,"tick":{"mean":precision(mean),"p95":precision(p95),"peak":precision(peak),"count":frame.ticks.len()},
            "network":all.rates(dt,ticks),"growthMiB":growth,"alerts":alerts,"storage":self.online});
        self.view["players"] = Value::Array(costs);
        self.view["arenas"] = Value::Array(arenas);
    }
}

fn growth(samples: &VecDeque<(Instant, f64)>, now: Instant) -> Option<f64> {
    if samples.len() < 55
        || now.duration_since(samples.front()?.0) > Duration::from_secs(75)
        || now.duration_since(samples.back()?.0) > Duration::from_secs(3)
    {
        return None;
    }
    let first = samples.iter().take(5).map(|s| s.1).sum::<f64>();
    let last = samples.iter().rev().take(5).map(|s| s.1).sum::<f64>();
    Some(precision((last - first) / 5.))
}

enum Feedback {
    Loaded(VecDeque<Value>),
    Live(bool),
}

fn load(db: &rusqlite::Connection) -> rusqlite::Result<VecDeque<Value>> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS samples(t INTEGER PRIMARY KEY,body TEXT NOT NULL)",
    )?;
    let mut statement =
        db.prepare("SELECT t,body FROM samples WHERE length(body)<1024 ORDER BY t DESC LIMIT ?1")?;
    let mut rows = VecDeque::new();
    for row in statement.query_map([MINUTES], |r| {
        Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?))
    })? {
        let Ok((t, text)) = row else { continue };
        if let Ok(value) = serde_json::from_str::<Value>(&text)
            && value["t"].as_u64() == Some(t)
            && value
                .as_object()
                .is_some_and(|o| o.values().all(|v| v.is_number() || v.is_null()))
        {
            rows.push_front(value);
        }
    }
    Ok(rows)
}

fn save(db: &mut rusqlite::Connection, row: &Value) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO samples(t,body) VALUES(?1,?2)",
        rusqlite::params![row["t"].as_u64(), row.to_string()],
    )?;
    tx.execute(
        "DELETE FROM samples WHERE t IN (SELECT t FROM samples ORDER BY t DESC LIMIT -1 OFFSET ?1)",
        [MINUTES],
    )?;
    tx.commit()
}

fn worker() -> (SyncSender<Value>, Receiver<Feedback>) {
    let (writer, input) = mpsc::sync_channel::<Value>(2);
    let (feedback, loaded) = mpsc::sync_channel(4);
    let _ = std::thread::Builder::new()
        .name("dashboard-history".into())
        .spawn(move || {
            let Ok(mut db) = rusqlite::Connection::open("dashboard-metrics.sqlite3") else {
                return;
            };
            let Ok(rows) = load(&db) else { return };
            if feedback.send(Feedback::Loaded(rows)).is_err() {
                return;
            }
            while let Ok(row) = input.recv() {
                let _ = feedback.try_send(Feedback::Live(save(&mut db, &row).is_ok()));
            }
        });
    (writer, loaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank() {
        assert_eq!(percentile(&mut []), 0.);
        let mut times: Vec<_> = (1..=20).rev().map(f64::from).collect();
        assert_eq!(percentile(&mut times), 19.);
    }
    #[test]
    fn growth_needs_fresh_samples() {
        let start = Instant::now();
        let data = (0..=60)
            .map(|i| (start + Duration::from_secs(i), 100. + i as f64))
            .collect();
        assert_eq!(growth(&data, start + Duration::from_secs(60)), Some(56.));
        assert_eq!(growth(&data, start + Duration::from_secs(70)), None);
    }
    #[test]
    fn aggregates_survive_reload_and_remain_bounded() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        assert!(load(&db).unwrap().is_empty());
        db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<1440) INSERT INTO samples SELECT i,json_object('t',i) FROM n").unwrap();
        let row = json!({"t":1441,"cpu":null,"ram":128.5});
        save(&mut db, &row).unwrap();
        let rows = load(&db).unwrap();
        assert_eq!(rows.len(), MINUTES);
        assert_eq!(rows.front().unwrap()["t"], 2);
        assert_eq!(rows.back(), Some(&row));
    }
}
