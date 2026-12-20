//! Multi-sample patterns only. No cancellations, punishments or damage edits.
use super::{Check, LAG_MS, Runs, Watch};

#[derive(Default)]
pub(super) struct Patterns {
    last: Option<(i32, f32, f32, u64)>,
    switches: Runs,
    smooth: Runs,
    last_step: f32,
    places: Runs,
    previous_block: Option<[i32; 3]>,
    slow: bool,
    slowed: Runs,
    rising: Runs,
    rise_start: Option<f64>,
    fast_clock: u8,
}

impl Watch {
    pub(in crate::arena) fn slow(&mut self, active: bool) {
        self.patterns.slow = active;
        if !active {
            self.patterns.slowed = Runs::default();
        }
    }

    pub(in crate::arena) fn contact(
        &mut self,
        target: i32,
        yaw: f32,
        pitch: f32,
        now: u64,
        ping: u64,
    ) {
        if ping >= LAG_MS || now < self.lag_until || !yaw.is_finite() || !pitch.is_finite() {
            return;
        }
        let p = &mut self.patterns;
        let Some((old, prev_y, prev_p, t)) = p.last.replace((target, yaw, pitch, now)) else {
            return;
        };
        let dt = now.saturating_sub(t);
        let turn = ((yaw - prev_y + 180.).rem_euclid(360.) - 180.).abs();
        let step = turn.hypot(pitch - prev_p);
        let switch = target != old && (30..=130).contains(&dt) && turn >= 85.;
        let aura = switch && p.switches.add(now, 1400, 6);
        if !switch {
            p.switches = Runs::default();
        }
        // Sustained, near-identical nonzero angular travel while both axes
        // change. Constant aim and a single snap are intentionally ignored.
        let regular = target == old
            && (35..=160).contains(&dt)
            && (1.5..=30.).contains(&step)
            && (pitch - prev_p).abs() > 0.15
            && turn > 0.5
            && (step - p.last_step).abs() < 0.015;
        let aim = regular && p.smooth.add(now, 1800, 12);
        if !regular {
            p.smooth = Runs::default();
        }
        p.last_step = step;
        if aura {
            self.report(Check::KillAura,now,||format!("6 schnelle Zielwechsel mit Drehung ≥85° in 1,4 s · zuletzt {turn:.1}° in {dt} ms"));
        }
        if aim {
            self.report(Check::AimAssist,now,||format!("12 nahezu identische Winkeländerungen beim Zielen · zuletzt {step:.2}° · Mausauflösung prüfen"));
        }
    }

    pub(in crate::arena) fn place(
        &mut self,
        pos: [f64; 3],
        block: [i32; 3],
        pitch: f32,
        now: u64,
        ping: u64,
    ) {
        let p = &mut self.patterns;
        if ping >= LAG_MS
            || now < self.lag_until
            || pitch > 20.
            || self.special
            || !(0.9..=1.6).contains(&(pos[1] - block[1] as f64))
            || (pos[0] - block[0] as f64 - 0.5).hypot(pos[2] - block[2] as f64 - 0.5) > 1.65
        {
            p.places = Runs::default();
            p.previous_block = None;
            return;
        }
        let last = p.previous_block.replace(block);
        if last == Some(block) {
            return;
        }
        if last.is_some_and(|b| {
            b[1] != block[1] || b[0].abs_diff(block[0]) + b[2].abs_diff(block[2]) != 1
        }) {
            p.places = Runs::default();
        }
        if p.places.add(now, 1800, 7) {
            self.report(Check::Scaffold,now,||format!("7 benachbarte Blöcke unter den Füßen ohne Blick nach unten · zuletzt {pitch:.1}°"));
        }
    }

    pub(super) fn traversal(
        &mut self,
        from: [f64; 3],
        to: [f64; 3],
        ground: bool,
        now: u64,
        ping: u64,
    ) {
        let p = &mut self.patterns;
        let dt = self.motion.last.map_or(0, |t| now.saturating_sub(t));
        let dy = to[1] - from[1];
        if now < self.motion.grace || !(35..=125).contains(&dt) || ping >= LAG_MS {
            p.rising = Runs::default();
            p.rise_start = None;
            p.slowed = Runs::default();
            return;
        }
        let bps = (to[0] - from[0]).hypot(to[2] - from[2]) * 1000. / dt as f64;
        let slow =
            ground && p.slow && !self.fast && dy.abs() < 0.02 && bps > 4.5 + ping as f64 * 0.004;
        if !slow {
            p.slowed = Runs::default();
        }
        let noslow = slow && p.slowed.add(now, 1300, 15);
        let mut fly = false;
        if ground || dy < 0.08 {
            p.rising = Runs::default();
            p.rise_start = None;
        } else {
            let origin = *p.rise_start.get_or_insert(from[1]);
            if p.rising.add(now, 1800, 16) {
                fly = to[1] - origin > 3.5;
                p.rise_start = None;
            }
        }
        if noslow {
            self.report(Check::NoSlow, now, || {
                format!("15 schnelle Bodenbewegungen bei Itemnutzung · {bps:.1} Blöcke/s")
            });
        }
        if fly {
            self.report(Check::Fly, now, || {
                "16 aufsteigende Flugbewegungen ohne Bodenkontakt · über 3,5 Blöcke".into()
            });
        }
    }
    pub(super) fn clock_sample(&mut self, moves: u64, elapsed: u64, now: u64) {
        let p = &mut self.patterns;
        if (1000..=1250).contains(&elapsed) && (25..=55).contains(&moves) && now >= self.lag_until {
            p.fast_clock += 1;
            if p.fast_clock >= 3 {
                p.fast_clock = 0;
                self.report(Check::Timer, now, || {
                    format!("3 schnelle Bewegungsfenster · zuletzt {moves} Pakete/s")
                });
            }
        } else {
            p.fast_clock = 0;
        }
    }
}
