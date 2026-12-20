//! Arena physics. Distances are blocks, velocities are per game tick,
//! timestamps are monotonic milliseconds. No client ground flag is trusted.
use crate::blocks::{Blocks, Medium};
use std::collections::VecDeque;

type Vec3 = [f64; 3];
const EPS: f64 = 1e-7;
const R: f64 = 0.3;
const SAFE_DROP: f64 = 3.;
const JUMP_LIMIT: f64 = 1.35;
const STEP_HEIGHT: f64 = 0.6;

#[derive(Debug)]
pub struct Step {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub ground: bool,
    pub damage: f32,
}

#[derive(Default, Debug, Clone)]
pub struct Motion {
    history: VecDeque<(u64, Vec3, bool)>,
    last: Option<u64>,
    budget: f64,
    impulse: Option<(u64, Vec3)>,
    airborne: Option<(u64, f64)>,
    bounce: f64,
    // Independent of the movement budget, which a knockback impulse can reset.
    fall: Option<Fall>,
}

#[derive(Debug, Clone)]
struct Fall {
    start: f64,
    peak: f64,
}

fn bounds([x, y, z]: Vec3, sneak: bool) -> (Vec3, Vec3) {
    (
        [x - R, y, z - R],
        [x + R, y + if sneak { 1.5 } else { 1.8 }, z + R],
    )
}

/// Walk the cells intersecting a player's bounding box. Exclude cells whose
/// faces merely touch the surface of the box (e.g. the block below the feet).
fn cells(pos: Vec3, sneak: bool) -> impl Iterator<Item = [i32; 3]> {
    let (lo, hi) = bounds(pos, sneak);
    let range = move |i: usize| (lo[i] + EPS).floor() as i32..=(hi[i] - EPS).floor() as i32;
    range(0).flat_map(move |x| range(1).flat_map(move |y| range(2).map(move |z| [x, y, z])))
}

pub fn touches(blocks: &Blocks, world: &str, pos: Vec3, sneak: bool, kind: Medium) -> bool {
    cells(pos, sneak).any(|cell| blocks.medium(world, cell) == kind)
}

fn medium(blocks: &Blocks, world: &str, pos: Vec3, sneak: bool) -> Medium {
    // A neighbouring ladder must not cancel damage merely because the
    // player's shoulder grazes it. Climbing uses the feet cell.
    if blocks.medium(world, pos.map(|v| v.floor() as i32)) == Medium::Ladder {
        return Medium::Ladder;
    }
    cells(pos, sneak)
        .map(|p| blocks.medium(world, p))
        .find(|v| matches!(v, Medium::Water | Medium::Lava | Medium::Web))
        .unwrap_or(Medium::Other)
}

pub fn can_crit(blocks: &Blocks, world: &str, pos: Vec3, sneak: bool) -> bool {
    medium(blocks, world, pos, sneak) == Medium::Other
}

fn surface(blocks: &Blocks, world: &str, [x, y, z]: Vec3) -> Medium {
    blocks.medium(
        world,
        [
            x.floor() as i32,
            (y - 0.01).floor() as i32,
            z.floor() as i32,
        ],
    )
}

fn supported(blocks: &Blocks, world: &str, pos: Vec3) -> bool {
    clip(blocks, world, pos, true, 1, -STEP_HEIGHT - EPS * 2.) >= -STEP_HEIGHT - EPS
}

// Limit voluntary crouched steps to the last supported point. This does not
// apply to jumps or knockback and never snaps an airborne player up a ledge.
fn edge(blocks: &Blocks, world: &str, pos: Vec3, axis: usize, mut amount: f64) -> f64 {
    let mut test = pos;
    while amount.abs() > EPS {
        test[axis] = pos[axis] + amount;
        if supported(blocks, world, test) {
            return amount;
        }
        amount = amount.signum() * (amount.abs() - 0.05).max(0.);
    }
    0.
}

// Sweep a box along a single axis and clip its leading face to the closest
// occupied voxel. Sampling the destination alone would allow tunnelling.
fn clip(blocks: &Blocks, world: &str, pos: Vec3, sneak: bool, axis: usize, delta: f64) -> f64 {
    if delta == 0. {
        return 0.;
    }
    let (mut lo, mut hi) = bounds(pos, sneak);
    let face = if delta > 0. { hi[axis] } else { lo[axis] };
    lo[axis] = face + delta.min(0.);
    hi[axis] = face + delta.max(0.);
    let range = |i: usize| (lo[i] + EPS).floor() as i32..=(hi[i] - EPS).floor() as i32;
    let mut allowed = delta;
    for x in range(0) {
        for y in range(1) {
            for z in range(2) {
                let cell = [x, y, z];
                for (min, max) in blocks.shapes(world, cell) {
                    if (0..3).any(|i| hi[i] <= min[i] + EPS || lo[i] >= max[i] - EPS) {
                        continue;
                    }
                    allowed = if delta > 0. {
                        allowed.min((min[axis] - face).max(0.))
                    } else {
                        allowed.max((max[axis] - face).min(0.))
                    };
                }
            }
        }
    }
    allowed
}

/// When blocked horizontally, try walking up to the nearest traversable
/// surface. Require headroom along both the lift and the horizontal sweep.
fn step_up(
    blocks: &Blocks,
    world: &str,
    pos: Vec3,
    sneak: bool,
    axis: usize,
    amount: f64,
) -> Option<Vec3> {
    let up = clip(blocks, world, pos, sneak, 1, STEP_HEIGHT);
    if up <= EPS {
        return None;
    }
    let mut next = pos;
    next[1] += up;
    if (clip(blocks, world, next, sneak, axis, amount) - amount).abs() > EPS {
        return None;
    }
    next[axis] += amount;
    next[1] += clip(blocks, world, next, sneak, 1, -up);
    (next[1] > pos[1] + EPS).then_some(next)
}

pub fn grounded(blocks: &Blocks, world: &str, pos: Vec3) -> bool {
    clip(blocks, world, pos, false, 1, -1e-5).abs() < EPS
}

/// Soft entity collision: the other player receives the opposite impulse.
pub fn push(a: Vec3, b: Vec3) -> Vec3 {
    let [x, y, z] = std::array::from_fn(|i| a[i] - b[i]);
    let length = x.hypot(z);
    if x.abs() >= 2. * R || z.abs() >= 2. * R || y.abs() >= 1.8 || length < EPS {
        return [0.; 3];
    }
    [0.05 * x / length, 0., 0.05 * z / length]
}

#[allow(clippy::too_many_arguments)]
impl Motion {
    pub fn record(&mut self, now: u64, pos: Vec3, sneak: bool) {
        if self.history.back().is_some_and(|&(t, ..)| t == now) {
            self.history.pop_back();
        }
        self.history.push_back((now, pos, sneak));
        while self.history.len() > 32 {
            self.history.pop_front();
        }
    }

    pub fn impulse(&mut self, v: Vec3, now: u64) {
        self.impulse = Some((now, v));
        if v[1] > 0. {
            self.airborne = None;
        }
    }

    pub fn recent_impulse(&self, now: u64) -> bool {
        self.impulse
            .is_some_and(|(t, _)| now.saturating_sub(t) < 350)
    }

    fn landing(
        &mut self,
        blocks: &Blocks,
        world: &str,
        from: Vec3,
        to: Vec3,
        mut velocity: Vec3,
        sneak: bool,
        ground: bool,
        in_medium: bool,
    ) -> Step {
        // Compute rebound from drop height, since the landing packet carries
        // only the final clipped displacement. Never cancel damage on sneak.
        let floor = if ground {
            surface(blocks, world, to)
        } else {
            Medium::Other
        };
        if !sneak && !in_medium && floor == Medium::Slime && to[1] < from[1] {
            let peak = self.fall.as_ref().map_or(from[1], |f| f.peak);
            self.bounce = (((peak - to[1]).max(0.) * 0.16).sqrt() * 0.88 - 0.04).clamp(0., 3.92);
            velocity[1] = self.bounce;
            self.fall = None;
            self.airborne = None;
            return Step {
                pos: to,
                velocity,
                ground,
                damage: 0.,
            };
        }
        if in_medium || ground {
            self.bounce = 0.;
        }
        if in_medium {
            self.fall = None;
            self.airborne = None;
            return Step {
                pos: to,
                velocity,
                ground,
                damage: 0.,
            };
        }
        let mut step = self.finish(from, to, velocity, ground);
        if floor == Medium::Hay {
            step.damage = (step.damage * 0.2).ceil();
        }
        step
    }

    fn finish(&mut self, from: Vec3, pos: Vec3, velocity: Vec3, ground: bool) -> Step {
        // A normal jump adds no height to the drop. Higher launches still
        // count from their peak. Never add up separate downward segments.
        let fall = self.fall.get_or_insert(Fall {
            start: from[1],
            peak: from[1],
        });
        fall.peak = fall.peak.max(pos[1]);
        let mut damage = 0.;
        if ground {
            let origin = if fall.peak > fall.start + JUMP_LIMIT {
                fall.peak
            } else {
                fall.start
            };
            damage = (origin - pos[1] - SAFE_DROP - EPS).ceil().max(0.) as f32;
            self.fall = None;
            self.airborne = None;
        }
        Step {
            pos,
            velocity,
            ground,
            damage,
        }
    }

    /// Validate client-predicted movement. A small token bucket tolerates
    /// packet bursts without giving every packet a fresh speed allowance.
    pub fn validate(
        &mut self,
        blocks: &Blocks,
        world: &str,
        from: Vec3,
        to: Vec3,
        now: u64,
        sprint: bool,
        sneak: bool,
        has_speed: bool,
    ) -> Option<Step> {
        if !from
            .into_iter()
            .chain(to)
            .all(|n| n.is_finite() && n.abs() < 30_000_000.)
        {
            return None;
        }
        let delta: Vec3 = std::array::from_fn(|i| to[i] - from[i]);
        let horizontal = delta[0].hypot(delta[2]);
        let boost = self
            .impulse
            .filter(|(t, _)| now.saturating_sub(*t) < 650)
            .map_or([0.; 3], |(_, v)| v);
        // Horizontal momentum survives a change of stance in midair.
        let floor = surface(blocks, world, from);
        let rate = if matches!(floor, Medium::Ice | Medium::BlueIce) {
            0.8
        } else if self.airborne.is_some() {
            0.43
        } else if sneak {
            0.19
        } else if sprint {
            0.43
        } else {
            0.36
        };
        let elapsed = self.last.map_or(4., |t| now.saturating_sub(t) as f64 / 50.);
        let speed = rate * if has_speed { 1.4 } else { 1. } + boost[0].hypot(boost[2]);
        let budget = (self.budget + elapsed * speed).min(4. * speed);
        if horizontal > budget + EPS
            || horizontal > 5.
            || delta[1] < -4.1
            || delta[1] > STEP_HEIGHT + EPS + boost[1].max(self.bounce)
        {
            return None;
        }
        let mut pos = from;
        // Resolve the longer horizontal axis first, as the client does when
        // sliding diagonally around block corners.
        let axes = if delta[0].abs() < delta[2].abs() {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        };
        for axis in axes {
            let d = clip(blocks, world, pos, sneak, axis, delta[axis]);
            if (d - delta[axis]).abs() > EPS {
                return None;
            }
            pos[axis] = to[axis];
        }
        let ground = grounded(blocks, world, to);
        let contact = medium(blocks, world, to, sneak);
        let in_medium = contact != Medium::Other;
        if sneak
            && !ground
            && !in_medium
            && delta[1].abs() < EPS
            && boost == [0.; 3]
            && grounded(blocks, world, from)
            && !supported(blocks, world, to)
        {
            return None;
        }
        let (start, original_y) = self.airborne.unwrap_or((now, from[1]));
        // Keep the launch allowance until landing. An impulse can still be
        // near its apex after the horizontal allowance has expired.
        let launch = self
            .impulse
            .filter(|(t, _)| *t <= start && start - *t <= 650)
            .map_or(0., |(_, v)| v[1]);
        let jump_limit = JUMP_LIMIT + launch.max(self.bounce).powi(2) / 0.14;
        if !in_medium
            && (to[1] > original_y + jump_limit
                || (!ground
                    && now.saturating_sub(start) > 1500 + (launch.max(self.bounce) * 700.) as u64
                    && delta[1] >= -0.01))
        {
            return None;
        }
        self.airborne = Some((start, original_y));
        self.budget = (budget - horizontal).max(0.);
        self.last = Some(now);
        Some(self.landing(blocks, world, from, to, delta, sneak, ground, in_medium))
    }

    /// Advance one server-controlled actor by one 50 ms tick. Wish is the
    /// requested movement vector in world X/Z coordinates.
    pub fn simulate(
        &mut self,
        blocks: &Blocks,
        world: &str,
        pos: Vec3,
        mut velocity: Vec3,
        wish: [f64; 2],
        jump: bool,
        sprint: bool,
        sneak: bool,
    ) -> Step {
        let on_floor = grounded(blocks, world, pos);
        let magnitude = wish[0].hypot(wish[1]).max(1.);
        let sprint = sprint && !sneak;
        let speed = if sprint {
            1.3
        } else if sneak {
            0.3
        } else {
            1.
        };
        let contact = medium(blocks, world, pos, sneak);
        let floor = if on_floor {
            surface(blocks, world, pos)
        } else {
            Medium::Other
        };
        let liquid = matches!(contact, Medium::Water | Medium::Lava);
        let ladder = contact == Medium::Ladder;
        let slip: f64 = match floor {
            Medium::Slime => 0.8,
            Medium::Ice => 0.98,
            Medium::BlueIce => 0.989,
            _ => 0.6,
        };
        let acceleration = if on_floor && !liquid {
            0.1 * (0.6 / slip).powi(3)
        } else {
            0.02
        };
        let jump_now = on_floor && jump && !liquid && !ladder;
        if jump_now {
            velocity[1] = 0.42;
        } else if liquid {
            velocity[1] += if jump {
                0.04
            } else if sneak {
                -0.04
            } else {
                0.
            };
        } else if ladder {
            velocity[1] = if jump {
                0.2
            } else if sneak {
                0.
            } else {
                velocity[1].max(-0.15)
            };
        }
        for (i, d) in [(0, wish[0]), (2, wish[1])] {
            velocity[i] +=
                d / magnitude * (speed * acceleration + if jump_now && sprint { 0.2 } else { 0. });
            if ladder {
                velocity[i] = velocity[i].clamp(-0.15, 0.15);
            }
        }
        if contact == Medium::Web {
            velocity[0] *= 0.25;
            velocity[1] *= 0.05;
            velocity[2] *= 0.25;
        }
        let mut next = pos;
        let mut side_hit = false;
        let axes = if velocity[0].abs() < velocity[2].abs() {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        };
        for i in axes {
            let mut amount = velocity[i].clamp(-5., 5.);
            if i != 1
                && on_floor
                && sneak
                && !jump_now
                && !liquid
                && !ladder
                && velocity[i].abs() < 0.2
            {
                amount = edge(blocks, world, next, i, amount);
            }
            let distance = clip(blocks, world, next, sneak, i, amount);
            if i != 1 && (distance - amount).abs() > EPS {
                if on_floor
                    && !jump_now
                    && next[1] <= pos[1] + EPS
                    && let Some(higher) = step_up(blocks, world, next, sneak, i, amount)
                {
                    next = higher;
                    continue;
                }
                side_hit = true;
            }
            next[i] += distance;
            if (distance - velocity[i]).abs() > EPS {
                velocity[i] = 0.;
            }
        }
        let friction = match contact {
            Medium::Water if sprint => 0.9,
            Medium::Water => 0.8,
            Medium::Lava => 0.5,
            Medium::Web => 0.,
            _ if floor == Medium::SoulSand => 0.4 * slip * 0.91,
            _ if on_floor => slip * 0.91,
            _ => 0.91,
        };
        velocity[0] *= friction;
        velocity[2] *= friction;
        velocity[1] = if contact == Medium::Web {
            -0.0784
        } else if ladder && side_hit && !sneak {
            0.2
        } else if liquid && side_hit && clip(blocks, world, next, sneak, 1, 0.6) >= 0.6 {
            0.3
        } else if liquid {
            velocity[1] * friction - 0.02
        } else if ladder && sneak && !jump {
            0.
        } else {
            (velocity[1] - 0.08) * 0.98
        };
        self.landing(
            blocks,
            world,
            pos,
            next,
            velocity,
            sneak,
            grounded(blocks, world, next),
            medium(blocks, world, next, sneak) != Medium::Other,
        )
    }

    /// Rewind only the target. Restrict lag compensation to 200 ms and
    /// always check against the actual, current block map.
    pub fn hit(
        &self,
        blocks: &Blocks,
        world: &str,
        target: Vec3,
        target_sneak: bool,
        attacker: Vec3,
        yaw: f32,
        pitch: f32,
        sneak: bool,
        reach: f64,
        now: u64,
        latency_ms: u64,
    ) -> Option<(f64, u64)> {
        if !attacker.into_iter().chain(target).all(f64::is_finite)
            || !yaw.is_finite()
            || !pitch.is_finite()
            || !reach.is_finite()
            || reach <= 0.
        {
            return None;
        }
        let mut eye = attacker;
        eye[1] += if sneak { 1.27 } else { 1.62 };
        let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
        let direction = [-sy * cp, -sp, cy * cp];
        let intersects = |pos, crouching| {
            let (lo, hi) = bounds(pos, crouching);
            let mut near = 0_f64;
            let mut far = reach;
            for i in 0..3 {
                if direction[i].abs() < EPS {
                    if eye[i] < lo[i] || eye[i] > hi[i] {
                        return None;
                    }
                } else {
                    let a = (lo[i] - eye[i]) / direction[i];
                    let b = (hi[i] - eye[i]) / direction[i];
                    near = near.max(a.min(b));
                    far = far.min(a.max(b));
                    if far + EPS < near {
                        return None;
                    }
                }
            }
            blocks
                .clear(
                    world,
                    eye,
                    std::array::from_fn(|i| eye[i] + direction[i] * near),
                )
                .then_some(near)
        };
        if let Some(distance) = intersects(target, target_sneak) {
            return Some((distance, 0));
        }
        if latency_ms == 0 {
            return None;
        }
        let expected = now.saturating_sub(latency_ms.min(200));
        let valid = self
            .history
            .iter()
            .copied()
            .filter(|(t, ..)| *t <= now && now - *t <= 200);
        let before = valid.clone().rfind(|(t, ..)| *t <= expected);
        let after = valid.clone().find(|(t, ..)| *t >= expected);
        if let (Some((t0, a, pose)), Some((t1, b, _))) = (before, after)
            && t1 > t0
            && t1 - t0 <= 100
        {
            let weight = (expected - t0) as f64 / (t1 - t0) as f64;
            return intersects(std::array::from_fn(|i| a[i] + weight * (b[i] - a[i])), pose)
                .map(|d| (d, now - expected));
        }
        valid
            .min_by_key(|(t, ..)| t.abs_diff(expected))
            .filter(|(t, ..)| t.abs_diff(expected) <= 50)
            .and_then(|(t, p, pose)| intersects(p, pose).map(|d| (d, now - t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGIN: Vec3 = [0., 64., 0.];

    fn tile(name: &str) -> Blocks {
        let mut b = Blocks::default();
        b.restore("a", &[([0, 64, 0], crate::blocks::state_id(name).unwrap())])
            .unwrap();
        b
    }

    #[test]
    fn slab_step_and_full_block_obstruction() {
        let origin = [-0.31, 64., 0.5];
        for (name, y) in [
            ("oak_slab", 64.5),
            ("stone", 64.),
            ("iron_trapdoor", 64.1875),
        ] {
            let b = tile(name);
            let step =
                Motion::default().simulate(&b, "a", origin, [0.; 3], [1., 0.], false, false, false);
            assert_eq!(step.pos[1], y, "{name}");
            assert!(step.ground && !b.collides("a", step.pos));
            if name == "stone" {
                assert!((step.pos[0] + 0.3).abs() < EPS);
            }
            let checked = Motion::default()
                .validate(&b, "a", origin, step.pos, 100, false, false, false)
                .unwrap();
            assert!(checked.ground && checked.damage == 0.);
        }
    }

    #[test]
    fn no_step_through_low_ceiling() {
        let mut b = Blocks::default();
        b.restore("a", &[([0, 64, 0], 16005), ([-1, 66, 0], 1)])
            .unwrap();
        let step = Motion::default().simulate(
            &b,
            "a",
            [-0.31, 64., 0.5],
            [0.; 3],
            [1., 0.],
            false,
            false,
            false,
        );
        assert_eq!(step.pos[1], 64.);
        assert!((step.pos[0] + 0.3).abs() < EPS);
    }

    #[test]
    fn walking_down_half_slab_while_sneaking_is_allowed() {
        let mut b = Blocks::default();
        b.restore("a", &[([0, 64, 0], 1), ([1, 64, 0], 16005)])
            .unwrap();
        let mut m = Motion::default();
        let p = [1.29, 65., 0.5];
        let off = [1.34, 65., 0.5];
        assert!(m.validate(&b, "a", p, off, 0, false, true, false).is_some());
        let step = m
            .validate(&b, "a", off, [1.34, 64.5, 0.5], 50, false, true, false)
            .unwrap();
        assert!(step.ground && step.damage == 0.);
    }

    #[test]
    fn ice_preserves_momentum_and_web_stops_fall() {
        let glide = |name| {
            Motion::default()
                .simulate(
                    &tile(name),
                    "a",
                    [0.5, 65., 0.5],
                    [0.2, 0., 0.],
                    [0.; 2],
                    false,
                    false,
                    false,
                )
                .velocity[0]
        };
        assert!(glide("blue_ice") > glide("ice") && glide("ice") > glide("stone"));
        let b = tile("cobweb");
        let step = Motion::default().simulate(
            &b,
            "a",
            [0.5, 64.5, 0.5],
            [0.4, -1., 0.],
            [0.; 2],
            false,
            false,
            false,
        );
        assert!((step.pos[1] - 64.45).abs() < EPS && step.velocity[0] == 0.);
    }

    #[test]
    fn ladder_must_be_at_feet_and_void_is_open() {
        let mut b = tile("ladder");
        assert!(can_crit(&b, "a", [1.1, 64., 0.5], false));
        b.set_void("sky", true);
        let mut m = Motion::default();
        let step = m
            .validate(
                &b,
                "sky",
                [18., 64., 0.],
                [18., 63., 0.],
                50,
                false,
                false,
                false,
            )
            .unwrap();
        assert!(!step.ground && step.damage == 0.);
        assert!(grounded(&b, "sky", [8., 64., 8.]));
    }

    #[test]
    fn hay_absorbs_most_damage_after_long_drop() {
        let mut m = Motion::default();
        let b = tile("hay_block");
        m.validate(
            &b,
            "a",
            [0.5, 73., 0.5],
            [0.5, 69., 0.5],
            0,
            false,
            false,
            false,
        )
        .unwrap();
        let s = m
            .validate(
                &b,
                "a",
                [0.5, 69., 0.5],
                [0.5, 65., 0.5],
                50,
                false,
                false,
                false,
            )
            .unwrap();
        assert_eq!(s.damage, 1.);
    }

    #[test]
    fn crouch_stops_at_edge_but_knockback_can_push_past_it() {
        let b = tile("stone");
        let pos = [1.29, 65., 0.5];
        let mut m = Motion::default();
        let s = m.simulate(&b, "a", pos, [0.; 3], [1., 0.], false, false, true);
        assert!(s.ground && s.pos[0] < 1.3);
        let outside = [1.4, 65., 0.5];
        assert!(
            m.validate(&b, "a", pos, outside, 50, false, true, false)
                .is_none()
        );
        m.impulse([0.3, 0., 0.], 50);
        assert!(
            m.validate(&b, "a", pos, outside, 50, false, true, false)
                .is_some()
        );
    }

    #[test]
    fn medium_contact_clears_drop_and_prevents_criticals() {
        for name in ["water", "lava", "ladder"] {
            let b = tile(name);
            let mut m = Motion::default();
            let pos = [0.5, 64., 0.5];
            assert!(!can_crit(&b, "a", pos, false));
            let s = m
                .validate(&b, "a", [0.5, 68., 0.5], pos, 100, false, false, false)
                .unwrap();
            assert_eq!(s.damage, 0.);
            let next = m.simulate(&b, "a", pos, [0.; 3], [0.; 2], true, false, false);
            assert!(next.pos[1] > 64. && next.pos[1] < 64.25);
        }
    }

    #[test]
    fn slime_rebound_and_crouch_landing() {
        let b = tile("slime_block");
        for sneak in [false, true] {
            let mut m = Motion::default();
            let s = m
                .validate(
                    &b,
                    "a",
                    [0.5, 69., 0.5],
                    [0.5, 65., 0.5],
                    50,
                    false,
                    sneak,
                    false,
                )
                .unwrap();
            assert_eq!(s.damage, if sneak { 1. } else { 0. });
            assert_eq!(s.velocity[1] > 0., !sneak);
        }
    }

    #[test]
    fn rewind_interpolates_and_respects_historical_stance() {
        let b = Blocks::default();
        for crouched in [true, false] {
            let mut m = Motion::default();
            m.record(100, [-0.4, 64., 3.], crouched);
            m.record(150, [0.4, 64., 3.], false);
            let hit = m.hit(
                &b,
                "a",
                [1., 64., 3.],
                false,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                225,
                100,
            );
            assert_eq!(hit.is_some(), !crouched);
            if let Some((distance, age)) = hit {
                assert!((distance - 2.7).abs() < 1e-8);
                assert_eq!(age, 100);
            }
        }
    }

    #[test]
    fn normal_jump_and_walk_off_have_the_same_landing_damage() {
        let blocks = Blocks::default();
        let mut motion = Motion::default();
        for height in [0, 1, 2, 3, 4, 5, 10, 23, 3] {
            for jump in [false, true] {
                let mut pos = [0., 64. + f64::from(height), 0.];
                let mut dy = if jump { 0.42 } else { -0.0784 };
                for tick in 0..100 {
                    let next = [0., (pos[1] + dy).max(64.), 0.];
                    let step = motion
                        .validate(&blocks, "world", pos, next, tick * 50, false, false, false)
                        .unwrap();
                    if step.ground {
                        assert_eq!(
                            step.damage,
                            (height - 3).max(0) as f32,
                            "height={height} jump={jump}"
                        );
                        assert_eq!(motion.finish(next, next, [0.; 3], true).damage, 0.);
                        break;
                    }
                    assert_eq!(step.damage, 0.);
                    dy = (dy - 0.08) * 0.98;
                    pos = next;
                    assert!(tick < 99);
                }
            }
        }
    }

    #[test]
    fn high_launch_counts_peak_and_roundoff_does_not_hurt() {
        let mut m = Motion::default();
        m.finish(ORIGIN, [0., 66., 0.], [0.; 3], false);
        m.finish([0., 66., 0.], [0., 68., 0.], [0.; 3], false);
        assert_eq!(m.finish([0., 68., 0.], ORIGIN, [0.; 3], true).damage, 1.);
        assert_eq!(
            m.finish([0., 67. + 1e-9, 0.], ORIGIN, [0.; 3], true).damage,
            0.
        );
    }

    #[test]
    fn impulse_and_server_fallback_keep_the_original_drop() {
        let mut motion = Motion::default();
        motion.finish([0., 69., 0.], [0., 66., 0.], [0.; 3], false);
        motion.impulse([0., 0.4, 0.], 100);
        motion.finish([0., 66., 0.], [0., 67., 0.], [0.; 3], false);
        let step = motion.simulate(
            &Blocks::default(),
            "world",
            [0., 67., 0.],
            [0., -3., 0.],
            [0.; 2],
            false,
            false,
            false,
        );
        assert_eq!(step.damage, 2.);
    }

    #[test]
    fn jump_lands_and_fall_hurts() {
        let b = Blocks::default();
        let mut m = Motion::default();
        let mut s = m.simulate(&b, "world", ORIGIN, [0.; 3], [1., 0.], true, true, false);
        assert!(s.pos[1] > 64.4 && s.pos[0] > 0.3 && !s.ground);
        for _ in 0..20 {
            s = m.simulate(&b, "world", s.pos, s.velocity, [0.; 2], false, false, false);
            assert_eq!(s.damage, 0.);
        }
        assert!(s.ground);
        assert_eq!(s.pos[1], 64.);
        let landing = m.simulate(
            &b,
            "world",
            [0., 68., 0.],
            [0., -4.1, 0.],
            [0.; 2],
            false,
            false,
            false,
        );
        assert_eq!(landing.damage, 1.);
    }
    #[test]
    fn sprint_jump_and_followup_impulse_pass_client_checks() {
        let b = Blocks::default();
        let mut prediction = Motion::default();
        let mut client = Motion::default();
        let mut pos = ORIGIN;
        let mut velocity = [0.; 3];
        for tick in 0..30 {
            let now = tick * 50;
            if tick == 16 {
                velocity = [0.9, 0.5, 0.];
                client.impulse(velocity, now);
            }
            let step =
                prediction.simulate(&b, "world", pos, velocity, [1., 0.], tick == 0, true, false);
            let checked = client
                .validate(&b, "world", pos, step.pos, now, true, false, false)
                .unwrap();
            assert_eq!(checked.ground, step.ground);
            assert_eq!(checked.damage, step.damage);
            if tick == 9 {
                assert!(step.pos[0] > 2.);
            }
            pos = step.pos;
            velocity = step.velocity;
        }
    }

    #[test]
    fn ray_rewinds_and_expires() {
        let b = Blocks::default();
        let mut m = Motion::default();
        m.record(100, [0., 64., 3.], false);
        let hit = |now, yaw| {
            m.hit(
                &b,
                "world",
                [2., 64., 3.],
                false,
                ORIGIN,
                yaw,
                0.,
                false,
                3.,
                now,
                150,
            )
            .is_some()
        };
        assert!(hit(250, 0.));
        assert!(
            m.hit(
                &b,
                "world",
                [0., 64., 2.],
                true,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                250,
                0
            )
            .is_none()
        );
        assert!(!hit(250, 180.) && !hit(301, 0.));
    }
    #[test]
    fn motion_checks_and_body_push() {
        let b = Blocks::default();
        let mut m = Motion::default();
        let mut check = |to| m.validate(&b, "world", ORIGIN, to, 0, false, false, false);
        assert!(check([0., 63.9, 0.]).is_none());
        assert!(check([0., 65., 0.]).is_none());
        assert!(check([4., 64., 0.]).is_none());
        assert!(check([0.2, 64., 0.]).unwrap().ground);
        assert!(push(ORIGIN, [0.25, 64., 0.])[0] < 0.);
        assert_eq!(push(ORIGIN, [1., 64., 0.]), [0.; 3]);
    }
}
