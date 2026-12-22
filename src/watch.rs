//! Passive PvP telemetry. All timestamps are monotonic milliseconds.
//! Nothing in this module accepts/rejects gameplay, changes a score or issues
//! sanctions. Thresholds indicate events worth reviewing, not proof.
use super::Player;
use crate::ui;
#[path = "watch_patterns.rs"]
mod patterns;

const COOLDOWN: u64 = 10_000;
const LAG_MS: u64 = 350;
const MAX_PENDING: usize = 15;
const CLICK_SAMPLES: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Check {
    Spam,
    ClickRate,
    Cadence,
    Reach,
    Aim,
    Speed,
    Hover,
    Impulse,
    Pitch,
    AimAssist,
    KillAura,
    Timer,
    Scaffold,
    NoSlow,
    Fly,
}

struct Evidence {
    check: Check,
    time: u64,
    detail: String,
}

#[derive(Default)]
struct Traffic {
    start: Option<u64>,
    total: u32,
    moves: u32,
    attacks: u32,
    swings: u32,
}

#[derive(Default)]
struct Cadence {
    previous: Option<u64>,
    count: usize,
    sum: u64,
    squares: u64,
}

impl Cadence {
    fn sample(&mut self, now: u64) -> Option<(f64, f64)> {
        let then = self.previous.replace(now)?;
        let gap = now.saturating_sub(then);
        // Packet bursts and 20 Hz client ticks are not reliable evidence.
        if !(20..=145).contains(&gap) {
            *self = Self {
                previous: Some(now),
                ..Self::default()
            };
            return None;
        }
        self.count += 1;
        self.sum += gap;
        self.squares += gap * gap;
        if self.count < CLICK_SAMPLES {
            return None;
        }
        let mean = self.sum as f64 / self.count as f64;
        let deviation = (self.squares as f64 / self.count as f64 - mean * mean)
            .max(0.)
            .sqrt();
        *self = Self {
            previous: Some(now),
            ..Self::default()
        };
        let tick_error = (mean - (mean / 50.).round() * 50.).abs();
        (mean <= 100. && deviation <= 1.5 && tick_error >= 4.).then_some((mean, deviation))
    }
}

#[derive(Default)]
struct Runs {
    first: Option<u64>,
    last: Option<u64>,
    count: u16,
}
impl Runs {
    fn add(&mut self, now: u64, period: u64, threshold: u16) -> bool {
        // Several clicks can arrive together after the network stalls. Count
        // distinct observations instead of treating a burst as a whole run.
        if self.last.is_some_and(|t| now < t) {
            *self = Self::default();
        }
        if self.last.is_some_and(|t| now - t < 30) {
            return false;
        }
        self.last = Some(now);
        if self.first.is_none_or(|t| now - t > period) {
            self.first = Some(now);
            self.count = 0;
        }
        self.count += 1;
        if self.count < threshold {
            return false;
        }
        *self = Self::default();
        true
    }
}

#[derive(Default)]
struct Motion {
    last: Option<u64>,
    start: Option<u64>,
    path: f64,
    samples: u32,
    fast_windows: u8,
    hover_start: Option<u64>,
    hover_samples: u32,
    hover_path: f64,
    impulse: Option<Response>,
    grace: u64,
    weak: Runs,
}
struct Response {
    start: u64,
    last_sample: Option<u64>,
    horizontal: f64,
    vertical: f64,
    traveled: f64,
    rise: f64,
    samples: u32,
}

#[derive(serde::Serialize)]
struct Frame {
    t: u64,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    hp: f32,
    ping: u64,
    ground: bool,
}

#[derive(Default)]
pub struct Watch {
    patterns: patterns::Patterns,
    lag_until: u64,
    last_review: Option<u64>,
    last_ping: Option<u64>,
    jitter: u64,
    tick_gap: u64,
    queue: u64,
    cps: u64,
    move_rate: u64,
    frames: std::collections::VecDeque<Frame>,
    alerts: bool,
    next_alert: u64,
    pending: Vec<Evidence>,
    cooldown: [u64; MAX_PENDING],
    traffic: Traffic,
    clicks: Cadence,
    reach: Runs,
    aim: Runs,
    rotated: bool,
    pitch: Runs,
    motion: Motion,
    fast: bool,
    special: bool,
}

impl Watch {
    pub(super) fn queued(&mut self, ms: u64, now: u64) {
        self.queue = ms;
        if ms >= 200 {
            self.lag_until = self
                .lag_until
                .max(now.saturating_add(ms).saturating_add(1000));
        }
    }
    fn link(&mut self, now: u64, ping: u64) {
        self.tick_gap = self
            .last_review
            .replace(now)
            .map_or(0, |t| now.saturating_sub(t));
        let change = self
            .last_ping
            .replace(ping)
            .filter(|&last| last != 0 && ping != 0)
            .map_or(0, |last| last.abs_diff(ping));
        if change != 0 {
            self.jitter = change;
        } else if now >= self.lag_until {
            self.jitter = 0;
        }
        if ping >= LAG_MS || self.tick_gap > 200 || change >= 100 {
            self.lag_until = self.lag_until.max(now.saturating_add(1000));
        }
    }
    pub(super) fn last_time(&self) -> u64 {
        self.last_review.unwrap_or_default()
    }
    pub(super) fn metrics(&self, now: u64) -> serde_json::Value {
        serde_json::json!({"eventMs":now,"tickGapMs":self.tick_gap,"jitterMs":self.jitter,"queueMs":self.queue,
        "lagGrace":now<self.lag_until,"cps":self.cps,"moveRate":self.move_rate})
    }
    pub(super) fn frames(&self) -> serde_json::Value {
        serde_json::json!(&self.frames)
    }
    pub(super) fn subscribed(&self) -> bool {
        self.alerts
    }
    pub(super) fn set_alerts(&mut self, enabled: bool) {
        self.alerts = enabled;
        self.next_alert = 0;
    }
    pub fn toggle(&mut self) -> String {
        self.set_alerts(!self.alerts);
        (if self.alerts {
            "Watch-Hinweise aktiviert. Fälle manuell prüfen."
        } else {
            "Watch-Hinweise deaktiviert."
        })
        .into()
    }
    fn report(&mut self, check: Check, now: u64, detail: impl FnOnce() -> String) {
        if check != Check::Spam && now < self.lag_until {
            return;
        }
        let next = &mut self.cooldown[check as usize];
        if now < *next || self.pending.len() >= MAX_PENDING {
            return;
        }
        *next = now.saturating_add(COOLDOWN);
        self.pending.push(Evidence {
            check,
            time: now,
            detail: detail(),
        });
    }
    pub fn packet(&mut self, kind: i32, now: u64) {
        // Count attacks separately from swings so one click isn't counted twice.
        self.rotated |= matches!(kind, 31 | 32);
        let t = &mut self.traffic;
        let elapsed = now.saturating_sub(*t.start.get_or_insert(now));
        t.total = t.total.saturating_add(1);
        match kind {
            1 => t.attacks = t.attacks.saturating_add(1),
            30..=33 => t.moves = t.moves.saturating_add(1),
            46 => t.swings = t.swings.saturating_add(1),
            _ => (),
        }
        if elapsed >= 1000 || t.total >= 500 {
            let frame = std::mem::take(t);
            let span = elapsed.max(1000);
            let rate = |count: u32| u64::from(count) * 1000 / span;
            self.cps = rate(frame.attacks).max(rate(frame.swings));
            self.move_rate = rate(frame.moves);
            self.clock_sample(self.move_rate, elapsed, now);
            if rate(frame.total) > 240 || rate(frame.moves) > 90 {
                self.report(Check::Spam, now, || {
                    format!(
                        "{} Pakete in {elapsed} ms · Bewegung {} · Angriffe {} · Schwünge {} · Paketstau prüfen",
                        frame.total, frame.moves, frame.attacks, frame.swings
                    )
                });
            }
            if rate(frame.attacks) > 26 || rate(frame.swings) > 32 {
                self.report(Check::ClickRate, now, || {
                    format!(
                        "{} Angriffe und {} Schwünge in {elapsed} ms · schnelles Klicken ist erlaubt",
                        frame.attacks, frame.swings
                    )
                });
            }
        }
        if kind == 1
            && let Some((mean, sigma)) = self.clicks.sample(now)
        {
            self.report(Check::Cadence,now,||format!("{CLICK_SAMPLES} Angriffsintervalle · Mittel {mean:.1} ms · Streuung {sigma:.1} ms · Tickraster prüfen"));
        }
    }

    /// The caller performs the actual rewind and ray vs hitbox test. A rejected
    /// angle is tracked separately from reach; obstruction should be excluded.
    pub fn hit(&mut self, distance: f64, limit: f64, on_target: bool, now: u64, ping: u64) {
        if !distance.is_finite()
            || !limit.is_finite()
            || distance < 0.
            || limit <= 0.
            || ping >= LAG_MS
            || now < self.lag_until
        {
            self.reach = Runs::default();
            self.aim = Runs::default();
            return;
        }
        // Past the rewind limit the server no longer tests the pose the client
        // aimed at. An honest swing at a moving target then misses by design.
        if !on_target && ping > crate::physics::MAX_REWIND_MS {
            self.aim = Runs::default();
            return;
        }
        let slack = 0.25 + ping as f64 * 0.002;
        if on_target && distance > limit + slack {
            if self.reach.add(now, 2500, 4) {
                self.report(Check::Reach,now,||format!("4 zu weite Angriffe in 2,5 s · Abstand ca. {distance:.2} · Limit {limit:.2} + {slack:.2} Toleranz · {ping} ms"));
            }
        } else if !on_target && distance > 0.6 && distance <= limit + slack {
            if self.aim.add(now, 1500, 8) {
                self.report(Check::Aim,now,||format!("8 Angriffe neben der Hitbox in 1,5 s · Abstand ca. {distance:.2} · {ping} ms · Zielbewegung prüfen"));
            }
        } else {
            self.aim = Runs::default();
            self.reach = Runs::default();
        }
    }

    // Sample at most once per simulation tick and only after a rotation update.
    // Yaw is deliberately unbounded: the vanilla client can turn repeatedly.
    fn rotation(&mut self, pitch: f32, now: u64) {
        if !std::mem::take(&mut self.rotated) {
            return;
        }
        if pitch.is_finite() && pitch.abs() <= 90.01 {
            self.pitch = Runs::default();
        } else if self.pitch.add(now, 1500, 3) {
            self.report(Check::Pitch,now,||format!("3 Blickwinkel außerhalb ±90° in 1,5 s · zuletzt {pitch:.2}° · Client-Mods prüfen"));
        }
    }

    pub fn reset_motion(&mut self) {
        self.patterns = patterns::Patterns::default();
        self.pending.retain(|e| e.check == Check::Spam);
        self.frames.clear();
        self.clicks = Cadence::default();
        self.rotated = false;
        self.pitch = Runs::default();
        self.motion = Motion::default();
        self.reach = Runs::default();
        self.aim = Runs::default();
    }
    pub fn context(&mut self, fast: bool, special: bool) {
        if special || fast != self.fast || special != self.special {
            self.patterns = patterns::Patterns::default();
            self.motion = Motion::default();
        }
        self.fast = fast;
        self.special = special;
    }
    pub fn impulse(&mut self, v: [f64; 3], now: u64) {
        if !v.iter().all(|n| n.is_finite()) {
            return;
        }
        let m = &mut self.motion;
        m.start = None;
        m.path = 0.;
        m.samples = 0;
        m.fast_windows = 0;
        m.hover_start = None;
        m.grace = now.saturating_add(1100);
        let horizontal = v[0].hypot(v[2]);
        m.impulse = (horizontal >= 0.25 && v[1] >= 0.20).then_some(Response {
            start: now,
            last_sample: None,
            horizontal,
            vertical: v[1],
            traveled: 0.,
            rise: 0.,
            samples: 0,
        });
    }

    pub fn movement(&mut self, from: [f64; 3], to: [f64; 3], ground: bool, now: u64, ping: u64) {
        if self.special
            || ping >= LAG_MS
            || now < self.lag_until
            || !from.iter().chain(&to).all(|n| n.is_finite())
        {
            self.motion = Motion::default();
            return;
        }
        let horizontal = (to[0] - from[0]).hypot(to[2] - from[2]);
        let dy = to[1] - from[1];
        // Do not infer motion across a network stall, a teleport or a clock reset.
        if self
            .motion
            .last
            .is_some_and(|last| now < last || now - last > 500)
        {
            self.motion = Motion::default();
        }
        self.traversal(from, to, ground, now, ping);
        self.motion.last = Some(now);
        if let Some(response) = &mut self.motion.impulse {
            // The input timestamp was captured on receipt, not when this
            // packet reached the simulation. Old queued motion cannot be a
            // reaction to a newer server impulse.
            if now < response.start {
                return;
            }
            response.traveled += horizontal;
            response.rise += dy.max(0.);
            let elapsed = now.saturating_sub(response.start);
            if elapsed >= ping
                && response
                    .last_sample
                    .is_none_or(|t| now.saturating_sub(t) >= 30)
            {
                response.samples = response.samples.saturating_add(1);
                response.last_sample = Some(now);
            }
            if elapsed >= 300 + ping
                && let Some(v) = self.motion.impulse.take()
            {
                if elapsed <= 900 && v.samples >= 4 && v.traveled < 0.08 && v.rise < 0.07 {
                    if self.motion.weak.add(now, 12000, 3) {
                        self.report(Check::Impulse,now,||format!("3 schwache Reaktionen in 12 s · Impuls XZ {:.2}, Y {:.2} · Weg {:.2}, Höhe {:.2} in {elapsed} ms · {ping} ms · Wände und Decke prüfen",v.horizontal,v.vertical,v.traveled,v.rise));
                    }
                } else {
                    self.motion.weak = Runs::default();
                }
            }
        }
        if now < self.motion.grace {
            return;
        }
        let m = &mut self.motion;
        let elapsed = now.saturating_sub(*m.start.get_or_insert(now));
        // The first displacement began before this observation window.
        // Including it biases the first speed estimate after a pause.
        if elapsed > 0 {
            m.path += horizontal;
        }
        m.samples = m.samples.saturating_add(1);
        let mut speed_event = None;
        if elapsed >= 1000 {
            let bps = m.path * 1000. / elapsed as f64;
            let limit = (if self.fast { 13. } else { 9.5 }) + ping as f64 * 0.004;
            if m.samples >= 10 && bps > limit {
                m.fast_windows += 1;
                if m.fast_windows >= 2 {
                    speed_event = Some((bps, limit, m.samples));
                    m.fast_windows = 0;
                }
            } else {
                m.fast_windows = 0;
            }
            m.path = 0.;
            m.samples = 0;
            m.start = Some(now);
        }
        // A fall, jump apex or sporadic stationary updates cannot by themselves
        // produce a hover notice. Require sustained lateral motion at level Y.
        let mut hover_event = None;
        if ground || dy.abs() > 0.012 {
            m.hover_start = None;
        } else {
            if m.hover_start.is_none() {
                m.hover_samples = 0;
                m.hover_path = 0.;
            }
            let time = now.saturating_sub(*m.hover_start.get_or_insert(now));
            m.hover_path += horizontal;
            m.hover_samples = m.hover_samples.saturating_add(1);
            if time >= 1750 && m.hover_samples >= 20 && m.hover_path >= 1.5 {
                hover_event = Some((time, m.hover_samples, m.hover_path));
                m.hover_start = None;
            }
        }
        if let Some((bps, limit, count)) = speed_event {
            self.report(Check::Speed,now,||format!("2 schnelle Abschnitte · {bps:.1} Blöcke/s bei Schwelle {limit:.1} · {count} Messungen · {ping} ms · Eis und Effekte prüfen"));
        }
        if let Some((time, count, path)) = hover_event {
            self.report(Check::Hover,now,||format!("Gleiche Höhe ohne Bodenkontakt für {time} ms · Weg {path:.1} · {count} Messungen · {ping} ms · Blockkanten prüfen"));
        }
    }
}

#[cfg(test)]
fn tick(players: &mut [Player], now: u64) {
    drain(players, now, None, |_| None)
}

pub(super) fn review(
    players: &mut [Player],
    now: u64,
    moderation: &mut super::moderation::Moderation,
    replay: impl Fn(i32) -> Option<(String, u64)>,
) {
    super::diagnostics::sample(players, now, &replay);
    moderation.refresh_staff(players);
    drain(players, now, Some(moderation), replay)
}

fn drain(
    players: &mut [Player],
    now: u64,
    moderation: Option<&super::moderation::Moderation>,
    replay: impl Fn(i32) -> Option<(String, u64)>,
) {
    use std::io::Write;
    let mut first = None;
    let mut count = 0usize;
    for p in players.iter_mut() {
        p.watch.link(now, p.latency);
        let interrupted = p.pending || p.dead || !p.ready || p.spectating || p.celebrating;
        if interrupted || now < p.watch.lag_until {
            p.watch.reset_motion();
        } else {
            p.watch.rotation(p.pitch, now);
            let frames = &mut p.watch.frames;
            if frames.back().is_none_or(|f| now.saturating_sub(f.t) >= 100) {
                if frames.len() >= 40 {
                    frames.pop_front();
                }
                frames.push_back(Frame {
                    t: now,
                    x: p.pos[0],
                    y: p.pos[1],
                    z: p.pos[2],
                    yaw: p.yaw,
                    pitch: p.pitch,
                    hp: p.hp,
                    ground: p.ground,
                    ping: p.latency,
                });
            }
        }
        if p.watch.pending.is_empty() {
            continue;
        }
        let world: String = p
            .world
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect();
        for e in std::mem::take(&mut p.watch.pending) {
            if e.check != Check::Spam && (interrupted || p.latency >= LAG_MS) {
                continue;
            }
            if let Some(store) = moderation {
                store.flag(
                    p,
                    &format!("{:?}", e.check),
                    &e.detail,
                    replay(p.id),
                    e.time,
                );
            }
            let summary = format!("{} #{} {:?} | {}", p.name, p.id, e.check, e.detail);
            // Context is sampled when the simulation drains the report.
            let _ = writeln!(
                std::io::stderr().lock(),
                "[watch t={}ms] {} | world={} pos={:.2},{:.2},{:.2} yaw={:.1} pitch={:.1} ping={}ms ground={} sprint={} sneak={} speed_effect={} teleport_pending={} corrections={}",
                e.time,
                summary,
                world,
                p.pos[0],
                p.pos[1],
                p.pos[2],
                p.yaw,
                p.pitch,
                p.latency,
                p.ground,
                p.sprint,
                p.sneak,
                p.fast,
                p.pending,
                p.diagnostics.corrections
            );
            count += 1;
            first.get_or_insert(summary);
        }
    }
    let Some(summary) = first else { return };
    let extra = if count > 1 {
        format!(" (+{} weitere im Protokoll)", count - 1)
    } else {
        String::new()
    };
    let packet = ui::notice(&format!("Watch · Bitte prüfen · {summary}{extra}"));
    for p in players {
        if (p.admin || p.staff_access)
            && p.watch.alerts
            && p.ready
            && !p.closed
            && now >= p.watch.next_alert
        {
            // Player::emit marks a player closed if their queue is full.
            // Telemetry is optional, so discard this notification on pressure.
            let _ = p.out.try_send(packet.clone());
            p.watch.next_alert = now.saturating_add(750);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raised(w: &Watch, c: Check) -> bool {
        w.pending.iter().any(|e| e.check == c)
    }
    #[test]
    fn attack_patterns_require_repetition_and_ignore_yaw_wrap() {
        let mut w = Watch::default();
        for n in 0..15 {
            w.contact(
                (n % 2) as i32,
                if n % 2 == 0 { 179. } else { -179. },
                0.,
                n * 60,
                40,
            );
        }
        assert!(!raised(&w, Check::KillAura));
        for n in 0..8 {
            w.contact(
                (n % 2) as i32,
                if n % 2 == 0 { 100. } else { 0. },
                0.,
                1200 + n * 60,
                40,
            );
        }
        assert!(raised(&w, Check::KillAura));
        for n in 0..16 {
            w.contact(3, n as f32 * 2., n as f32, 2000 + n * 70, 40);
        }
        assert!(raised(&w, Check::AimAssist));
    }

    #[test]
    fn sustained_traversal_and_placement_only() {
        let mut w = Watch::default();
        for n in 0..20 {
            w.movement([0.; 3], [0., 0.24, 0.], false, n * 50, 40);
        }
        assert!(!raised(&w, Check::Fly)); // repeated displacements without altitude gain
        w.reset_motion();
        for n in 0..20 {
            let y = n as f64 * 0.25;
            w.movement([0., y, 0.], [0., y + 0.25, 0.], false, n * 50, 40);
        }
        assert!(raised(&w, Check::Fly));
        w.slow(true);
        for n in 20..40 {
            w.movement([0.; 3], [0.29, 0., 0.], true, n * 50, 40);
        }
        assert!(raised(&w, Check::NoSlow));
        for n in 0..10 {
            w.place([n as f64, 65., 0.], [n, 64, 0], 70., n as u64 * 100, 30);
        }
        assert!(!raised(&w, Check::Scaffold));
        for n in 0..10 {
            w.place(
                [n as f64, 65., 0.],
                [n, 64, 0],
                5.,
                1200 + n as u64 * 100,
                30,
            );
        }
        assert!(raised(&w, Check::Scaffold));
    }
    #[test]
    fn timer_grace_discards_queued_motion_and_ping_spikes() {
        let mut w = Watch::default();
        w.link(0, 40);
        w.link(50, 180);
        assert_eq!(w.lag_until, 1050);
        w.queued(250, 100);
        for t in [300, 600, 900] {
            w.clock_sample(30, 1000, t)
        }
        assert!(!raised(&w, Check::Timer));
        for t in [2500, 3500, 4500] {
            w.clock_sample(30, 1000, t)
        }
        assert!(raised(&w, Check::Timer));
        w.link(6000, 180);
        assert_eq!(w.lag_until, 7000);
    }
    #[test]
    fn pitch_needs_distinct_updates_and_accepts_vertical_look() {
        let mut w = Watch::default();
        w.packet(31, 0);
        for n in 0..5 {
            w.rotation(91., n * 50);
        }
        assert!(w.pending.is_empty());
        w.packet(32, 300);
        w.rotation(-90., 300);
        for n in 1..=3 {
            w.packet(32, 300 + n * 50);
            w.rotation(120., 300 + n * 50);
        }
        assert!(raised(&w, Check::Pitch));
    }
    #[test]
    fn distinguishes_clock_ticks_from_mechanical_cadence() {
        let mut w = Watch::default();
        for n in 0..100 {
            w.packet(1, n * 50);
            w.packet(46, n * 50);
        }
        assert!(w.pending.is_empty());
        for n in 0..100 {
            w.packet(1, 6000 + n * 67);
        }
        assert!(raised(&w, Check::Cadence));
        assert_eq!(w.pending.len(), 1);
    }
    #[test]
    fn gaps_and_high_ping_do_not_count_as_reach_or_aim() {
        let mut w = Watch::default();
        for n in 0..10 {
            w.hit(5., 3., true, n * 100, 500);
        }
        for n in 0..10 {
            w.hit(4., 3., true, 1000 + n * 1000, 30);
        }
        assert!(w.pending.is_empty());
        w.reset_motion();
        for n in 0..5 {
            w.hit(4., 3., true, 12000 + n * 100, 30);
        }
        assert!(raised(&w, Check::Reach));
        for n in 0..9 {
            w.hit(2., 3., false, 13000 + n * 100, 30);
        }
        assert!(raised(&w, Check::Aim));
    }
    #[test]
    fn aim_is_only_judged_within_the_rewind_window() {
        let mut w = Watch::default();
        for n in 0..20 {
            w.hit(1.36, 3., false, n * 100, 265);
        }
        assert!(w.pending.is_empty());
        for n in 20..30 {
            w.hit(1.36, 3., false, n * 100, 150);
        }
        assert!(raised(&w, Check::Aim));
        // Reach has its own latency allowance and stays active.
        for n in 30..34 {
            w.hit(5., 3., true, n * 100, 265);
        }
        assert!(raised(&w, Check::Reach));
    }
    #[test]
    fn normal_jump_and_lag_are_not_hover() {
        let mut w = Watch::default();
        for n in 0..60 {
            w.movement([0., 65., 0.], [0.25, 65.1, 0.], false, n * 50, 0);
        }
        assert!(w.pending.is_empty());
        w.context(false, true);
        for n in 60..100 {
            w.movement([0.; 3], [0.9, 0., 0.], false, n * 50, 20);
        }
        assert!(w.pending.is_empty());
        w.context(false, false);
        for n in 100..150 {
            w.movement([0.; 3], [0.7, 0., 0.], false, n * 50, 20);
        }
        assert!(raised(&w, Check::Speed));
        assert!(raised(&w, Check::Hover));
    }
    #[test]
    fn multiple_velocity_windows_are_required() {
        let mut w = Watch::default();
        for n in 0..3 {
            let t = n * 700;
            w.impulse([0.4, 0.3, 0.], t);
            for k in 1..=7 {
                w.movement([0.; 3], [0.; 3], true, t + 50 * k, 40);
            }
            assert_eq!(raised(&w, Check::Impulse), n == 2);
        }
        w.reset_motion();
        assert!(w.motion.impulse.is_none());
        assert_eq!(w.motion.weak.count, 0);
    }

    #[test]
    fn batched_attempts_do_not_manufacture_reach_or_aim_runs() {
        let mut w = Watch::default();
        for dt in 0..15 {
            w.hit(5., 3., true, 100 + dt, 60);
            w.hit(2., 3., false, 200 + dt, 60);
        }
        assert!(w.pending.is_empty());
        for tick in 1..=4 {
            w.hit(5., 3., true, 1000 + tick * 50, 60);
        }
        assert!(raised(&w, Check::Reach));
    }

    #[test]
    fn queued_movement_is_not_evidence_of_ignored_knockback() {
        let mut w = Watch::default();
        for start in [500, 1400, 2300, 3200] {
            w.impulse([0.4, 0.3, 0.], start);
            for dt in [0, 20, 40, 100, 100, 100, 490, 490, 490] {
                w.movement([0.; 3], [0.; 3], true, start + dt, 170);
            }
        }
        assert!(!raised(&w, Check::Impulse));
    }
    #[test]
    fn movement_evidence_is_bounded_and_resets_on_transfer() {
        let mut p = Player::new(
            1,
            [0; 16],
            "test".into(),
            std::sync::mpsc::sync_channel(1).0,
            [0.; 3],
        );
        p.ready = true;
        p.pending = false;
        for n in 0..80 {
            tick(std::slice::from_mut(&mut p), n * 50);
        }
        assert_eq!(p.watch.frames.len(), 40);
        assert_eq!(p.watch.frames.front().unwrap().t, 0);
        p.watch.report(Check::Reach, 4000, String::new);
        p.watch.reset_motion();
        assert!(p.watch.frames.is_empty());
        assert!(p.watch.pending.is_empty());
    }

    #[test]
    fn spam_is_bounded_and_only_subscribed_admins_get_alerts() {
        use std::sync::mpsc::sync_channel;
        let mut receivers = Vec::new();
        let mut players = Vec::new();
        for id in 0..4 {
            let (tx, rx) = sync_channel(1);
            let mut p = Player::new(id, [0; 16], format!("test{id}"), tx, [0.; 3]);
            p.ready = true;
            p.admin = id != 0;
            if id != 1 {
                p.watch.toggle();
            }
            if id == 3 {
                p.out.try_send((0, vec![])).unwrap();
            }
            players.push(p);
            receivers.push(rx);
        }
        for n in 0..3000 {
            players[0].watch.packet(1, n / 10);
        }
        assert!(raised(&players[0].watch, Check::Spam));
        assert!(raised(&players[0].watch, Check::ClickRate));
        assert_eq!(players[0].watch.pending.len(), 2);
        tick(&mut players, 300);
        assert!(receivers[0].try_recv().is_err());
        assert!(receivers[1].try_recv().is_err());
        assert_eq!(receivers[2].try_recv().unwrap().0, 125);
        assert!(!players[3].closed);
        assert!(players[0].watch.pending.is_empty());
    }
}
