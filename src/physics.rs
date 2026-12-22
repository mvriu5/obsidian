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
pub const MAX_REWIND_MS: u64 = 200;
const CLIENT_EPS: f64 = 1e-5;
const AIR_DRAG: f64 = 0.91;
const INPUT_DAMPING: f64 = 0.98;
const STOP_THRESHOLD: f64 = 0.003;

fn discontinuity(a: Vec3, b: Vec3) -> bool {
    (a[0] - b[0]).hypot(a[2] - b[2]) > 5. || (a[1] - b[1]).abs() > 5.
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Miss {
    Invalid,
    Aim,
    Reach,
    Obstructed,
}

impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid position, angles or reach",
            Self::Aim => "aim missed hitbox",
            Self::Reach => "hitbox beyond reach",
            Self::Obstructed => "block obstructs line of sight",
        })
    }
}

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
    carry: f64,
    last_recovery: Option<u64>,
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

/// Movement telemetry assumes ordinary traction. Ice and slime can produce
/// high legitimate speeds even when a falling player is eligible for a crit.
pub fn special_motion(blocks: &Blocks, world: &str, pos: Vec3, sneak: bool) -> bool {
    !can_crit(blocks, world, pos, sneak)
        || matches!(
            surface(blocks, world, pos),
            Medium::Ice | Medium::BlueIce | Medium::Slime
        )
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
    // A fence's shape extends half a block into the cell above its owner.
    // Probe the lower cell only when the swept box overlaps that extension.
    let range = |i: usize| {
        let extension = if i == 1 { 0.5 } else { 0. };
        (lo[i] - extension + EPS).floor() as i32..=(hi[i] - EPS).floor() as i32
    };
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

/// Clip the next displacement before emitting velocity. Preserve the
/// tangential component of glancing hits, including at a ceiling.
pub fn clip_impulse(blocks: &Blocks, world: &str, mut pos: Vec3, sneak: bool, mut v: Vec3) -> Vec3 {
    if !v.iter().all(|n| n.is_finite()) {
        return [0.; 3];
    }
    let order = if v[0].abs() < v[2].abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    for axis in order {
        v[axis] = clip(blocks, world, pos, sneak, axis, v[axis].clamp(-5., 5.));
        pos[axis] += v[axis];
    }
    v
}

/// When the horizontal centers coincide choose a consistent opposite push for
/// each side of the pair. A crouched player's head may be below the other feet.
pub fn push_pair(id: i32, a: Vec3, sneak: bool, other: i32, b: Vec3, other_sneak: bool) -> Vec3 {
    if id == other || bounds(a, sneak).1[1] <= b[1] || bounds(b, other_sneak).1[1] <= a[1] {
        return [0.; 3];
    }
    if (a[0] - b[0]).hypot(a[2] - b[2]) < EPS {
        return [if id < other { -0.05 } else { 0.05 }, 0., 0.];
    }
    push(a, b)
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
    /// Only run fallback gravity after a genuine gap in movement updates.
    /// Corrections do not count as player inputs for combat or critical hits.
    pub fn recover_idle(&mut self, now: u64, last_move: u64, latency: u64) -> bool {
        let rtt = latency.min(300);
        if self.recent_impulse(now)
            || now.saturating_sub(last_move) <= 1000 + rtt
            || self
                .last_recovery
                .is_some_and(|t| now.saturating_sub(t) < 100 + rtt)
        {
            return false;
        }
        self.last_recovery = Some(now);
        true
    }

    pub fn record(&mut self, now: u64, pos: Vec3, sneak: bool) {
        // A non-monotonic sample would invalidate interpolation brackets.
        if !pos.into_iter().all(f64::is_finite)
            || self.history.back().is_some_and(|&(t, ..)| t > now)
        {
            return;
        }
        // Never allow pre-warp samples to form a valid bracket after a
        // discontinuity, even if the player immediately returns nearby.
        if self
            .history
            .back()
            .is_some_and(|&(_, p, _)| discontinuity(p, pos))
        {
            self.history.clear();
        } else if self.history.back().is_some_and(|&(t, ..)| t == now) {
            self.history.pop_back();
        }
        self.history.push_back((now, pos, sneak));
        while self.history.len() > 32 {
            self.history.pop_front();
        }
    }

    pub fn impulse(&mut self, v: Vec3, now: u64) {
        self.impulse = Some((now, v));
        // A hit and its first client response can be delivered in the same
        // packet burst. Reserve one displacement at most; repeated impulses
        // replace this floor rather than accumulating travel credit.
        self.budget = self.budget.max(v[0].hypot(v[2]).min(5.));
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
            damage = (origin - pos[1] - SAFE_DROP - CLIENT_EPS).ceil().max(0.) as f32;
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
        mut to: Vec3,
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
        // Movement packets can arrive together. Bound the total displacement
        // over time, including the momentum left by a sprint or ice slide.
        // Never derive credit from an untrusted displacement itself.
        let base: f64 = rate * if has_speed { 1.4 } else { 1. };
        let drag = if self.airborne.is_some() || matches!(floor, Medium::Ice | Medium::BlueIce) {
            AIR_DRAG
        } else {
            0.546
        };
        let carry = base.max(self.carry * drag.powf(elapsed.min(20.)));
        let impulse_speed = boost[0].hypot(boost[2]);
        let speed = carry + impulse_speed;
        let jump_bonus = if delta[1] > 0. && self.airborne.is_none() && sprint && !sneak {
            0.2
        } else {
            0.
        };
        let budget = (self.budget + elapsed * speed + jump_bonus).min(4. * speed + jump_bonus);
        if horizontal > budget + EPS
            || horizontal > 5.
            || delta[1] < -4.1
            || delta[1] > STEP_HEIGHT + CLIENT_EPS + boost[1].max(self.bounce)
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
        // A coalesced update can contain both the horizontal step off a
        // ledge and the descent to the next slab. Sweep the outgoing path
        // before descending only for a short ground-to-ground transition.
        let axes = if (-STEP_HEIGHT..-CLIENT_EPS).contains(&delta[1])
            && grounded(blocks, world, from)
            && grounded(blocks, world, to)
        {
            [axes[1], axes[2], 1]
        } else {
            axes
        };
        for axis in axes {
            let d = clip(blocks, world, pos, sneak, axis, delta[axis]);
            if (d - delta[axis]).abs() > CLIENT_EPS {
                return None;
            }
            pos[axis] += d;
            to[axis] = pos[axis];
        }
        // Resolve sub-pixel rounding at contact locally, without a teleport.
        if delta[1] <= 0. {
            let down = clip(blocks, world, to, sneak, 1, -CLIENT_EPS);
            if down > -CLIENT_EPS {
                to[1] += down;
            }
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
        self.carry = carry;
        self.last = Some(now);
        self.last_recovery = None;
        let actual = std::array::from_fn(|i| to[i] - from[i]);
        Some(self.landing(blocks, world, from, to, actual, sneak, ground, in_medium))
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
        // Normalize strafe and forward input together. Residual momentum
        // remains in world coordinates during turns and direction changes.
        let magnitude = wish[0].hypot(wish[1]).max(1.);
        for i in [0, 2] {
            if velocity[i].abs() < STOP_THRESHOLD {
                velocity[i] = 0.;
            }
        }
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
            velocity[i] += d / magnitude
                * (INPUT_DAMPING * speed * acceleration
                    + if jump_now && sprint { 0.2 } else { 0. });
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
            _ if floor == Medium::SoulSand => 0.4 * slip * AIR_DRAG,
            _ if on_floor => slip * AIR_DRAG,
            _ => AIR_DRAG,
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
    ) -> Result<(f64, u64), Miss> {
        if !attacker.into_iter().chain(target).all(f64::is_finite)
            || !yaw.is_finite()
            || !pitch.is_finite()
            || !(-90.0..=90.0).contains(&pitch)
            || !reach.is_finite()
            || reach <= 0.
        {
            return Err(Miss::Invalid);
        }
        let mut eye = attacker;
        eye[1] += if sneak { 1.27 } else { 1.62 };
        let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
        let direction = [-sy * cp, -sp, cy * cp];
        let intersects = |pos, crouching| {
            let (lo, hi) = bounds(pos, crouching);
            let mut near = 0_f64;
            // Find the forward ray intersection without a distance limit
            // first, so that aiming past a target differs from a long hit.
            let mut far = f64::INFINITY;
            for i in 0..3 {
                if direction[i].abs() < EPS {
                    if eye[i] < lo[i] || eye[i] > hi[i] {
                        return Err(Miss::Aim);
                    }
                } else {
                    let a = (lo[i] - eye[i]) / direction[i];
                    let b = (hi[i] - eye[i]) / direction[i];
                    near = near.max(a.min(b));
                    far = far.min(a.max(b));
                    if far + EPS < near {
                        return Err(Miss::Aim);
                    }
                }
            }
            if near > reach + EPS {
                return Err(Miss::Reach);
            }
            blocks
                .clear(
                    world,
                    eye,
                    std::array::from_fn(|i| eye[i] + direction[i] * near),
                )
                .then_some(near)
                .ok_or(Miss::Obstructed)
        };
        let current = match intersects(target, target_sneak) {
            Ok(distance) => return Ok((distance, 0)),
            Err(reason) => reason,
        };
        if latency_ms == 0 {
            return Err(current);
        }
        let expected = now.saturating_sub(latency_ms.min(MAX_REWIND_MS));
        // The current position may be newer than the most recent recorded
        // tick. Include it as a final interpolation endpoint for low RTTs.
        let valid = self
            .history
            .iter()
            .copied()
            // A sample slightly outside the rewind window can bracket the
            // requested instant, but must never become the hit pose itself.
            .filter(|(t, ..)| *t < now && now - *t <= MAX_REWIND_MS + 100)
            .chain(std::iter::once((now, target, target_sneak)));
        let before = valid.clone().rfind(|(t, ..)| *t <= expected);
        let after = valid.clone().find(|(t, ..)| *t >= expected);
        if let (Some((t0, a, pose)), Some((t1, b, _))) = (before, after)
            && t1 > t0
            && t1 - t0 <= 100
        {
            // Never fabricate a target while interpolating a teleport or
            // a movement segment that crosses solid terrain.
            let body = |[x, y, z]: Vec3| [x, y + 0.75, z];
            let weight = (expected - t0) as f64 / (t1 - t0) as f64;
            let point = std::array::from_fn(|i| a[i] + weight * (b[i] - a[i]));
            if discontinuity(a, b)
                || discontinuity(point, target)
                || !blocks.clear(world, body(a), body(b))
            {
                return Err(current);
            }
            return intersects(point, pose).map(|d| (d, now - expected));
        }
        // With missing samples, never turn a stale pose into additional
        // rewind time. Accept only the next pose within half a game tick.
        let (t, p, pose) = after.filter(|(t, ..)| *t - expected <= 25).ok_or(current)?;
        if discontinuity(p, target) {
            return Err(current);
        }
        intersects(p, pose).map(|d| (d, now - t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGIN: Vec3 = [0., 64., 0.];

    #[test]
    fn hundred_jumps_per_latency_match_reference_arc_without_corrections() {
        // Fixed reference trajectory above the starting surface, 20 Hz.
        // A second Motion independently validates each client packet with
        // occasional delayed delivery and up to four packets arriving together.
        const ARC: [f64; 12] = [
            0.42, 0.7532, 1.001336, 1.166109, 1.249187, 1.252203, 1.176759, 1.024424, 0.796736,
            0.495201, 0.121297, 0.,
        ];
        let b = Blocks::default();
        for latency in [0_u64, 30, 60, 100, 150] {
            let mut simulation = Motion::default();
            let mut validator = Motion::default();
            let mut pos = ORIGIN;
            let mut velocity = [0.; 3];
            let mut received = 0;
            for jump in 0..100 {
                let wish = match (jump / 5) % 4 {
                    0 => [1., 0.],
                    1 => [1., 1.],
                    2 => [-1., 0.],
                    _ => [0., -1.],
                };
                for (tick, height) in ARC.iter().enumerate() {
                    let crouch = jump % 3 == 0 && (4..9).contains(&tick);
                    let sprint = jump % 4 != 3 && !crouch;
                    let predicted = simulation.simulate(
                        &b,
                        "world",
                        pos,
                        velocity,
                        wish,
                        tick == 0,
                        sprint,
                        crouch,
                    );
                    assert!((predicted.pos[1] - 64. - height).abs() < 1e-6);
                    let sent = (jump * 12 + tick) as u64 * 50;
                    let jitter = if tick == 4 { latency } else { 0 };
                    received = received.max(sent + latency + jitter);
                    let checked = validator
                        .validate(
                            &b,
                            "world",
                            pos,
                            predicted.pos,
                            received,
                            sprint,
                            crouch,
                            false,
                        )
                        .unwrap_or_else(|| {
                            panic!("rejected jump {jump} tick {tick}, RTT {latency}ms")
                        });
                    assert_eq!(checked.ground, tick == 11);
                    assert_eq!(checked.damage, 0.);
                    assert_eq!(checked.pos, predicted.pos);
                    pos = checked.pos;
                    velocity = predicted.velocity;
                }
            }
        }
    }

    #[test]
    fn hundred_pillar_jumps_preserve_three_block_rule() {
        for n in 0..100 {
            let height = if n % 2 == 0 { 3 } else { 4 };
            let mut blocks = Blocks::default();
            let pillar: Vec<_> = (64..64 + height).map(|y| ([0, y, 0], 1)).collect();
            blocks.restore("test", &pillar).unwrap();
            let mut m = Motion::default();
            let mut pos = [0.5, 64. + f64::from(height), 0.5];
            let latency = [0, 30, 60, 100, 150][(n / 2) % 5];
            let mut dy = 0.42;
            let mut landed = false;
            for tick in 0..30 {
                let next = [pos[0] + 0.22, (pos[1] + dy).max(64.), 0.5];
                let step = m
                    .validate(
                        &blocks,
                        "test",
                        pos,
                        next,
                        tick * 50 + latency,
                        false,
                        false,
                        false,
                    )
                    .unwrap();
                if step.ground {
                    assert_eq!(step.pos[1], 64.);
                    assert_eq!(step.damage, (height - 3) as f32);
                    landed = true;
                    break;
                }
                assert_eq!(step.damage, 0.);
                dy = (dy - 0.08) * 0.98;
                pos = step.pos;
            }
            assert!(landed);
        }
    }

    #[test]
    fn diagonal_input_does_not_accelerate_faster_and_turns_keep_inertia() {
        let b = Blocks::default();
        let mut m = Motion::default();
        let mut velocity = [0.; 3];
        let mut pos = ORIGIN;
        for _ in 0..20 {
            let step = m.simulate(&b, "world", pos, velocity, [1., 0.], false, false, false);
            velocity = step.velocity;
            pos = step.pos;
        }
        let speed = velocity[0] / 0.546;
        assert!((speed - 0.098 / (1. - 0.546)).abs() < 0.00001);
        let turn = m.simulate(&b, "world", pos, velocity, [0., 1.], false, false, false);
        assert!(turn.pos[0] > pos[0] && turn.pos[2] > pos[2]);
        let diagonal = m.simulate(&b, "world", ORIGIN, [0.; 3], [1., 1.], false, false, false);
        assert!((diagonal.pos[0].hypot(diagonal.pos[2]) - 0.098).abs() < EPS);
        for _ in 0..12 {
            let stop = m.simulate(&b, "world", pos, velocity, [0.; 2], false, false, false);
            velocity = stop.velocity;
            pos = stop.pos;
        }
        assert_eq!(velocity[0], 0.);
    }

    #[test]
    fn small_contact_roundoff_snaps_without_allowing_floor_penetration() {
        let mut m = Motion::default();
        let blocks = Blocks::default();
        for y in [64. + 1e-6, 64. - 1e-6] {
            let step = m
                .validate(
                    &blocks,
                    "world",
                    [0., 64.1, 0.],
                    [0., y, 0.],
                    100,
                    false,
                    false,
                    false,
                )
                .unwrap();
            assert_eq!(step.pos, ORIGIN);
            assert!(step.ground);
        }
        assert!(
            m.validate(
                &blocks,
                "world",
                ORIGIN,
                [0., 63.99, 0.],
                150,
                false,
                false,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn idle_recovery_respects_ping_and_recent_impulses() {
        let mut m = Motion::default();
        assert!(!m.recover_idle(1100, 0, 150));
        assert!(m.recover_idle(1200, 0, 150));
        assert!(!m.recover_idle(1250, 0, 150));
        m.impulse([0.4, 0.4, 0.], 1400);
        assert!(!m.recover_idle(1500, 0, 150));
        assert!(m.recover_idle(1800, 0, 150));
    }

    #[test]
    fn jitter_and_lost_motion_updates_never_extend_reach() {
        let blocks = Blocks::default();
        for ping in [10_u64, 50, 100, 150, 200, 300] {
            for gap in [0_u64, 1, 2, 3] {
                let mut m = Motion::default();
                for (i, t) in [746, 792, 854, 897, 952].into_iter().enumerate() {
                    if i as u64 + gap < 5 {
                        m.record(t, [0., 64., 4.], false);
                    }
                }
                for now in [1000, 1019, 1041] {
                    assert!(
                        m.hit(
                            &blocks,
                            "world",
                            [0., 64., 4.],
                            false,
                            ORIGIN,
                            0.,
                            0.,
                            false,
                            3.,
                            now,
                            ping
                        )
                        .is_err()
                    );
                    let (d, rewind) = m
                        .hit(
                            &blocks,
                            "world",
                            [0., 64., 2.8],
                            false,
                            ORIGIN,
                            0.,
                            0.,
                            false,
                            3.,
                            now,
                            ping,
                        )
                        .unwrap();
                    assert!(d <= 3. && rewind <= 200);
                }
            }
        }
    }

    #[test]
    fn hit_registration_at_six_latencies_uses_interpolated_crossing() {
        let blocks = Blocks::default();
        for latency in [0_u64, 10, 30, 60, 100, 150] {
            let mut m = Motion::default();
            let now = 1000;
            // Near the edge of the hitbox even 10 ms makes a difference.
            let target = |age: u64| [0.26 + (latency as f64 - age as f64) * 0.006, 64., 3.];
            for age in [200, 150, 100, 50] {
                m.record(now - age, target(age), false);
            }
            let (distance, rewind) = m
                .hit(
                    &blocks,
                    "world",
                    target(0),
                    false,
                    ORIGIN,
                    0.,
                    0.,
                    false,
                    3.,
                    now,
                    latency,
                )
                .unwrap();
            assert_eq!(rewind, latency);
            assert!((distance - 2.7).abs() < EPS);
        }
    }

    #[test]
    fn rewind_cannot_resurrect_a_crossing_before_a_warp() {
        let b = Blocks::default();
        let mut m = Motion::default();
        m.record(850, [-0.5, 64., 3.], false);
        m.record(900, [0.5, 64., 3.], false);
        let hit = |motion: &Motion, x| {
            motion.hit(
                &b,
                "main",
                [x, 64., 3.],
                false,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                1000,
                125,
            )
        };
        assert!(hit(&m, 1.).is_ok());
        assert_eq!(hit(&m, 8.), Err(Miss::Aim));
        m.record(925, [8., 64., 3.], false);
        m.record(950, [1., 64., 3.], false);
        assert_eq!(hit(&m, 1.), Err(Miss::Aim));
    }

    #[test]
    fn missing_history_does_not_extend_rewind_or_invent_hits() {
        let blocks = Blocks::default();
        let mut m = Motion::default();
        m.record(820, [0., 64., 3.], false);
        m.record(810, [0., 64., 2.], false);
        m.record(960, [f64::NAN, 64., 2.], false);
        let hit = |ping| {
            m.hit(
                &blocks,
                "world",
                [2., 64., 3.],
                false,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                1000,
                ping,
            )
        };
        assert_eq!(hit(150), Err(Miss::Aim));
        assert_eq!(hit(180).unwrap().1, 180);
        assert!(hit(1000).unwrap().1 <= MAX_REWIND_MS);
    }

    #[test]
    fn reach_and_block_checks_survive_rewind_at_all_pings() {
        for ping in [10_u64, 30, 60, 100, 150] {
            let mut blocks = Blocks::default();
            let mut m = Motion::default();
            m.record(1000 - ping, [0., 64., 3.31], false);
            assert_eq!(
                m.hit(
                    &blocks,
                    "world",
                    [1., 64., 3.],
                    false,
                    ORIGIN,
                    0.,
                    0.,
                    false,
                    3.,
                    1000,
                    ping
                ),
                Err(Miss::Reach)
            );
            blocks.restore("world", &[([0, 65, 1], 1)]).unwrap();
            m.record(1000 - ping, [0., 64., 3.], false);
            assert_eq!(
                m.hit(
                    &blocks,
                    "world",
                    [1., 64., 3.],
                    false,
                    ORIGIN,
                    0.,
                    0.,
                    false,
                    3.,
                    1000,
                    ping
                ),
                Err(Miss::Obstructed)
            );
        }
    }

    #[test]
    fn miss_reasons_are_specific_and_walls_still_block_rewound_hits() {
        let mut blocks = Blocks::default();
        let mut m = Motion::default();
        let hit = |pos, yaw| {
            m.hit(
                &blocks, "world", pos, false, ORIGIN, yaw, 0., false, 3., 300, 0,
            )
        };
        assert_eq!(hit([0., 64., 2.], 180.), Err(Miss::Aim));
        assert_eq!(hit([0., 64., 3.31], 0.), Err(Miss::Reach));
        assert!(hit([0., 64., 3.3], 0.).is_ok());
        assert_eq!(hit([0., 64., 2.], f32::NAN), Err(Miss::Invalid));
        blocks.restore("world", &[([0, 65, 1], 1)]).unwrap();
        m.record(200, [0., 64., 3.], false);
        assert_eq!(
            m.hit(
                &blocks,
                "world",
                [1., 64., 3.],
                false,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                300,
                100
            ),
            Err(Miss::Obstructed)
        );
    }

    fn tile(name: &str) -> Blocks {
        let mut b = Blocks::default();
        b.restore("a", &[([0, 64, 0], crate::blocks::state_id(name).unwrap())])
            .unwrap();
        b
    }

    #[test]
    fn upper_fence_collision_and_ice_exemption() {
        let fence = tile("oak_fence");
        assert!(grounded(&fence, "a", [0.5, 65.5, 0.5]));
        assert!((clip(&fence, "a", [0., 65.2, 0.5], false, 0, 1.) - 0.075).abs() < EPS);
        assert!(special_motion(&tile("ice"), "a", [0.5, 65., 0.5], false));
    }

    #[test]
    fn descending_slab_across_one_packet() {
        let b = tile("oak_slab");
        let step = Motion::default()
            .validate(
                &b,
                "a",
                [0.85, 64.5, 0.5],
                [1.32, 64., 0.5],
                100,
                false,
                false,
                false,
            )
            .unwrap();
        assert!(step.ground);
    }

    #[test]
    fn rewind_interpolates_across_cap() {
        let mut m = Motion::default();
        m.record(775, [-0.5, 64., 3.], false);
        m.record(825, [0.5, 64., 3.], false);
        let hit = m
            .hit(
                &Blocks::default(),
                "a",
                [1., 64., 3.],
                false,
                ORIGIN,
                0.,
                0.,
                false,
                3.,
                1000,
                350,
            )
            .unwrap();
        assert_eq!(hit.1, 200);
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
            assert_eq!(hit.is_ok(), !crouched);
            if let Ok((distance, age)) = hit {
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
            .is_ok()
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
            .is_err()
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
    #[test]
    fn overlapping_pairs_separate_and_respect_stance() {
        let lhs = push_pair(2, ORIGIN, false, 3, ORIGIN, true);
        let rhs = push_pair(3, ORIGIN, true, 2, ORIGIN, false);
        assert_ne!(lhs, [0.; 3]);
        assert_eq!(lhs, rhs.map(|n| -n));
        let above = [0.1, 65.55, 0.];
        assert_eq!(push_pair(2, ORIGIN, true, 3, above, false), [0.; 3]);
        assert_ne!(push_pair(2, ORIGIN, false, 3, above, false), [0.; 3]);
    }
    #[test]
    fn impulse_credit_survives_a_burst_and_does_not_stack() {
        let mut m = Motion {
            last: Some(100),
            ..Motion::default()
        };
        for _ in 0..3 {
            m.impulse([0.9, 0.5, 0.], 100);
        }
        let hit = [0.9, 64.5, 0.];
        let b = Blocks::default();
        assert!(
            m.validate(&b, "a", ORIGIN, hit, 100, false, false, false)
                .is_some()
        );
        assert!(
            m.validate(&b, "a", hit, [1.8, 64.5, 0.], 100, false, false, false)
                .is_none()
        );
    }

    #[test]
    fn fall_threshold_matches_collision_precision() {
        for (height, damage) in [
            (3. + CLIENT_EPS * 0.5, 0.),
            (3. + CLIENT_EPS * 2., 1.),
            (4. + CLIENT_EPS * 0.5, 1.),
        ] {
            let step = Motion::default().finish([0., 64. + height, 0.], ORIGIN, [0.; 3], true);
            assert_eq!(step.damage, damage);
        }
    }
    #[test]
    fn wall_clips_normal_but_preserves_knockback_slide() {
        let b = tile("stone");
        let v = clip_impulse(&b, "a", [-0.3, 64., 0.5], false, [0.4, 0.4, 0.2]);
        assert_eq!(v, [0., 0.4, 0.2]);
        let tangent = clip_impulse(&b, "a", [-0.3, 64., 0.5], false, [-0.4, 0.4, 0.2]);
        assert_eq!(tangent, [-0.4, 0.4, 0.2]);
    }
}
