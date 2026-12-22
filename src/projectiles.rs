//! Server-owned transient entities. Advance once per world tick (20 Hz).
use crate::{
    blocks::{Blocks, Medium},
    players,
    stack::{Item, Stack},
    wire::{Packet, var},
};
type Point = [f64; 3];
#[derive(Clone)]
pub struct Target {
    pub id: i32,
    pub pos: Point,
    pub world: String,
    pub velocity: Point,
    pub sneak: bool,
    pub holding_rod: bool,
}

pub enum Event {
    Packet(String, Packet),
    Explosion {
        owner: i32,
        world: String,
        pos: Point,
    },
    Hit {
        owner: i32,
        target: i32,
        damage: f32,
        velocity: Point,
    },
    Teleport {
        owner: i32,
        pos: Point,
    },
    Pickup {
        id: i32,
        player: i32,
        stack: Stack,
    },
    Splash {
        owner: i32,
        target: i32,
        item: Item,
        strength: f32,
    },
}

/// Falloff and visibility for the kit fireball. The caller applies PvP and
/// self-damage rules, so jump impulses use the same geometry as combat.
pub fn blast(blocks: &Blocks, world: &str, pos: Point, feet: Point) -> Option<(f32, Point)> {
    let target = offset(feet, 0.9);
    let d = distance(pos, target);
    if !d.is_finite() || d >= 4. || !blocks.clear(world, pos, target) {
        return None;
    }
    let strength = 1. - d / 4.;
    let mut velocity = std::array::from_fn(|i| (target[i] - pos[i]) * strength / d.max(0.25));
    velocity[1] = (velocity[1] + 0.35 * strength).min(0.95);
    Some(((3. * strength) as f32, velocity))
}

#[derive(Default)]
pub struct Projectiles {
    serial: i32,
    active: Vec<Body>,
    ticks: u64,
    previous: TargetPositions,
}
type TargetPositions = std::collections::HashMap<i32, (String, Point)>;
struct Body {
    id: i32,
    owner: i32,
    world: String,
    pos: Point,
    v: Point,
    age: u32,
    stack: Stack,
    dropped: bool,
    hooked: Option<i32>,
    resting: bool,
    embedded: Option<[i32; 3]>,
    pickup_at: u32,
    // Fully drawn arrows roll extra damage on impact.
    critical: bool,
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}
fn offset(mut pos: Point, dy: f64) -> Point {
    pos[1] += dy;
    pos
}
fn cell(p: Point) -> [i32; 3] {
    p.map(|n| n.floor() as i32)
}
fn rod_push(owner: Point, target: Point, travel: Point) -> Point {
    let mut x = target[0] - owner[0];
    let mut z = target[2] - owner[2];
    // At identical centers there is no separation vector. Keep the cast
    // direction for this case only, never after crossing the target.
    if x == 0. && z == 0. {
        x = travel[0];
        z = travel[2];
    }
    let scale = 0.37 / x.hypot(z).max(1e-6);
    [x * scale, 0.29, z * scale]
}
/// Resolve the player's feet on the exposed side of the impact. A glancing
/// throw may need to travel many blocks backwards to gain 0.3 of clearance
/// along the ray. Probe the contacted face before the bounded corner search.
fn pearl_destination(blocks: &Blocks, world: &str, pos: Point, v: Point) -> Option<Point> {
    if !blocks.clear(world, pos, pos) {
        return None;
    }
    if !blocks.collides(world, pos) {
        return Some(pos);
    }
    for axis in [0, 2, 1] {
        if v[axis].abs() < 1e-8 || (axis == 1 && v[axis] < 0.) {
            continue;
        }
        let mut probe = pos;
        probe[axis] += v[axis].signum() * 0.001;
        if !blocks.clear(world, pos, probe) {
            let mut candidate = pos;
            candidate[axis] -= v[axis].signum() * if axis == 1 { 1.8 } else { 0.3 };
            if !blocks.collides(world, candidate) && blocks.clear(world, pos, candidate) {
                return Some(candidate);
            }
        }
    }
    let speed = distance(v, [0.; 3]).max(1e-8);
    for n in 1..=32 {
        let candidate = along(pos, v, -f64::from(n) * 0.0625 / speed);
        if !blocks.clear(world, pos, candidate) {
            break;
        }
        if !blocks.collides(world, candidate) {
            return Some(candidate);
        }
    }
    None
}
fn direction(yaw: f32, pitch: f32, speed: f64) -> Point {
    let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
    [-sy * cp * speed, -sp * speed, cy * cp * speed]
}
// Bias only the vertical component. Rotating the whole look vector by -20°
// introduces sideways drift when a potion is thrown straight down.
fn bottle_direction(yaw: f32, pitch: f32) -> Point {
    let mut d = direction(yaw, pitch, 1.);
    d[1] = -f64::from(pitch - 20.).to_radians().sin();
    let length = distance(d, [0.; 3]).max(1e-8);
    d.map(|n| n * 0.5 / length)
}
fn along(pos: Point, v: Point, t: f64) -> Point {
    std::array::from_fn(|i| pos[i] + v[i] * t)
}

// Fraction of a tick at which a projectile enters the expanded hitbox.
// Order by distance on the flight segment, independent of player order.
fn intersection(origin: Point, v: Point, target: &Target) -> Option<f64> {
    let mut enter = 0_f64;
    let mut leave = 1_f64;
    for i in 0..3 {
        let (lo, hi) = if i == 1 {
            (-0.1, if target.sneak { 1.6 } else { 1.9 })
        } else {
            (-0.4, 0.4)
        };
        let start = origin[i] - target.pos[i];
        if v[i].abs() < 1e-10 {
            if !(lo..=hi).contains(&start) {
                return None;
            }
        } else {
            let a = (lo - start) / v[i];
            let b = (hi - start) / v[i];
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
            if leave < enter {
                return None;
            }
        }
    }
    Some(enter)
}

impl Body {
    /// Sweep relative to the target's observed displacement over the same
    /// tick. A new shot starts at the current pose. Never sweep teleports or
    /// world transfers, and reject a padded hitbox that protrudes through cover.
    fn contact(&self, t: &Target, previous: &TargetPositions, blocks: &Blocks) -> Option<f64> {
        let delta = if self.age > 1
            && let Some((world, pos)) = previous.get(&t.id)
            && world == &t.world
            && distance(t.pos, *pos) <= 2.
        {
            std::array::from_fn(|i| t.pos[i] - pos[i])
        } else {
            [0.; 3]
        };
        let time = intersection(along(self.pos, delta, 1.), along(self.v, delta, -1.), t)?;
        let feet = along(t.pos, delta, time - 1.);
        let impact = along(self.pos, self.v, time);
        let height = if t.sneak { 1.5 } else { 1.8 };
        let center = offset(feet, (impact[1] - feet[1]).clamp(0.01, height - 0.01));
        if !blocks.clear(&self.world, impact, center) {
            return None;
        }
        if self.stack.item == Item::FishingRod
            && !self.dropped
            && !blocks.clear(
                &self.world,
                center,
                offset(t.pos, if t.sneak { 0.8 } else { 1. }),
            )
        {
            return None;
        }
        Some(time)
    }

    fn entity_type(&self) -> i32 {
        if self.dropped {
            return 74;
        }
        match self.stack.item {
            Item::Bow => 6,
            Item::Egg => 40,
            Item::EnderPearl => 45,
            Item::Snowball => 125,
            Item::FishingRod => 162,
            item if item.name() == "fire_charge" => 53,
            _ => 110,
        }
    }
    fn spawn(&self) -> Vec<Packet> {
        self.spawn_for(self.owner, self.hooked)
    }
    fn spawn_for(&self, owner: i32, hooked: Option<i32>) -> Vec<Packet> {
        let mut b = vec![];
        var(&mut b, self.id);
        b.extend((0x6f6273696469416e8000000000000000_u128 | self.id as u128).to_be_bytes());
        var(&mut b, self.entity_type());
        b.extend(self.pos.into_iter().flat_map(f64::to_be_bytes));
        // The entity spawn embeds the same LP vector as Set Entity Motion.
        b.extend_from_slice(&players::velocity(0, self.v).1[1..]);
        let [yaw, pitch] = self.angles();
        let angle = |v: f32| ((v * 256. / 360.) as i32) as u8;
        b.extend([angle(pitch), angle(yaw), angle(yaw)]);
        var(
            &mut b,
            if !self.dropped && matches!(self.stack.item, Item::FishingRod | Item::Bow) {
                owner
            } else {
                0
            },
        );
        let mut out = vec![(1, b)];
        if self.dropped || self.entity_type() == 110 {
            out.push(self.stack_packet());
        }
        if let Some(target) = hooked {
            out.push(self.hook_packet(target));
        }
        out
    }
    fn angles(&self) -> [f32; 2] {
        let [x, y, z] = self.v;
        [
            x.atan2(z).to_degrees() as f32,
            y.atan2(x.hypot(z)).to_degrees() as f32,
        ]
    }
    fn stack_packet(&self) -> Packet {
        let mut data = vec![];
        var(&mut data, self.id);
        data.extend([8, 7]);
        self.stack.encode(&mut data);
        data.push(255);
        (102, data)
    }
    fn hook_packet(&self, target: i32) -> Packet {
        let mut data = vec![];
        var(&mut data, self.id);
        data.extend([8, 1]);
        var(&mut data, target + 1);
        data.push(255);
        (102, data)
    }
    fn pickup(&self) -> Option<Stack> {
        if self.dropped {
            Some(self.stack)
        } else if self.embedded.is_some() && self.stack.item == Item::Bow {
            Some(Stack::new(Item::Arrow, 1))
        } else {
            None
        }
    }
    fn splash_fx(&self, item: Item) -> Event {
        let (effect, color): (i32, i32) = match item {
            Item::SplashHealing => (2007, 0xf82423),
            Item::SplashSpeed => (2002, 0x33ebff),
            _ => (2002, 0x87a363),
        };
        let [x, y, z] = cell(self.pos).map(i64::from);
        let packed = (x << 38) | ((z & 0x3ff_ffff) << 12) | (y & 4095);
        let mut b = effect.to_be_bytes().to_vec();
        b.extend(packed.to_be_bytes());
        b.extend(color.to_be_bytes());
        b.push(0);
        self.packet((48, b))
    }
    fn packet(&self, p: Packet) -> Event {
        Event::Packet(self.world.clone(), p)
    }
    fn destroy(&self) -> Event {
        let mut b = vec![1];
        var(&mut b, self.id);
        self.packet((79, b))
    }
    fn impact(
        &mut self,
        hit: Option<i32>,
        targets: &[Target],
        blocks: &Blocks,
        out: &mut Vec<Event>,
    ) -> bool {
        let owner = self.owner;
        match self.stack.item {
            item if item.name() == "fire_charge" => {
                out.push(Event::Explosion {
                    owner,
                    world: self.world.clone(),
                    pos: self.pos,
                });
            }
            Item::EnderPearl => {
                if let Some(pos) = pearl_destination(blocks, &self.world, self.pos, self.v) {
                    out.push(Event::Teleport { owner, pos });
                }
            }
            item @ (Item::SplashHealing | Item::SplashSpeed | Item::SplashPoison) => {
                out.push(self.splash_fx(item));
                for t in targets.iter().filter(|t| t.world == self.world) {
                    let d = distance(t.pos, self.pos);
                    let strength = if hit == Some(t.id) {
                        1.0
                    } else {
                        (1. - d / 4.) as f32
                    };
                    if strength > 0.
                        && (hit == Some(t.id)
                            || blocks.clear(&self.world, self.pos, offset(t.pos, 0.8)))
                    {
                        out.push(Event::Splash {
                            owner,
                            target: t.id,
                            item,
                            strength,
                        })
                    }
                }
            }
            item => {
                if matches!(item, Item::Egg | Item::Snowball) {
                    let mut data = self.id.to_be_bytes().to_vec();
                    data.push(3);
                    out.push(self.packet((35, data)));
                }
                if let Some(target) = hit {
                    let speed = distance(self.v, [0.; 3]);
                    let h = self.v[0].hypot(self.v[2]).max(1e-8);
                    let damage = if item == Item::Bow {
                        let bonus = if self.stack.power == 0 {
                            0.
                        } else {
                            0.5 * (1. + f64::from(self.stack.power.min(5)))
                        };
                        let damage = (speed * (2. + bonus)).ceil() as u32;
                        let extra = if self.critical {
                            rand::random::<u32>() % (damage / 2 + 2)
                        } else {
                            0
                        };
                        (damage + extra) as f32
                    } else {
                        0.
                    };
                    let strength = if item == Item::Bow {
                        0.4 + 0.6 * f64::from(self.stack.punch.min(2))
                    } else {
                        0.4
                    };
                    let velocity = if item == Item::FishingRod {
                        let player =
                            |id| targets.iter().find(|t| t.id == id && t.world == self.world);
                        let (Some(a), Some(b)) = (player(owner), player(target)) else {
                            return false;
                        };
                        // The angler can move behind cover during flight. Test
                        // the tether before applying the first impulse too.
                        if !blocks.clear(
                            &self.world,
                            offset(a.pos, if a.sneak { 1.27 } else { 1.62 }),
                            offset(b.pos, if b.sneak { 0.8 } else { 1. }),
                        ) {
                            return false;
                        }
                        rod_push(a.pos, b.pos, self.v)
                    } else {
                        [self.v[0] * strength / h, 0.35, self.v[2] * strength / h]
                    };
                    out.push(Event::Hit {
                        owner,
                        target,
                        damage,
                        velocity,
                    });
                }
                if item == Item::FishingRod {
                    self.hooked = hit;
                    if let Some(target) = hit {
                        if let Some(t) = targets
                            .iter()
                            .find(|t| t.id == target && t.world == self.world)
                        {
                            self.pos = offset(t.pos, if t.sneak { 0.8 } else { 1. });
                        }
                        out.push(self.packet(self.hook_packet(target)))
                    }
                    self.resting = true;
                    self.v = [0.; 3];
                    for packet in players::movement(self.id, self.pos, 0., 0., true) {
                        out.push(self.packet(packet));
                    }
                    out.push(self.packet(players::velocity(self.id, self.v)));
                    return true;
                }
            }
        }
        false
    }
    fn step(
        &mut self,
        targets: &[Target],
        previous: &TargetPositions,
        blocks: &Blocks,
        out: &mut Vec<Event>,
    ) -> bool {
        self.age += 1;
        if self.age
            >= if self.dropped {
                6000
            } else if self.entity_type() == 53 {
                100
            } else if self.embedded.is_some() {
                1200
            } else {
                600
            }
            || self.pos[1] < -64.
        {
            return false;
        }
        if let Some(id) = self.hooked {
            let Some(t) = targets.iter().find(|t| t.id == id && t.world == self.world) else {
                return false;
            };
            self.pos = offset(t.pos, if t.sneak { 0.8 } else { 1. });
        }
        // Check the refreshed hook position. A player can teleport between
        // ticks and must not be pulled across the arena by the old line.
        if !self.dropped
            && self.stack.item == Item::FishingRod
            && !targets.iter().any(|t| {
                t.id == self.owner
                    && t.holding_rod
                    && t.world == self.world
                    && distance(t.pos, self.pos) < 32.
                    && (self.hooked.is_none()
                        || blocks.clear(
                            &self.world,
                            offset(t.pos, if t.sneak { 1.27 } else { 1.62 }),
                            self.pos,
                        ))
            })
        {
            return false;
        }
        if self.embedded.is_some_and(|p| !blocks.solid(&self.world, p)) {
            self.resting = false;
            self.embedded = None;
            self.v = [0., -0.05, 0.];
        }
        if self.age >= self.pickup_at
            && let Some(stack) = self.pickup()
        {
            // Only offer to one player at a time. Inventory commits via collect().
            let count = targets.len().max(1);
            if let Some(t) = targets
                .iter()
                .cycle()
                .skip(self.age as usize % count)
                .take(count)
                .find(|t| {
                    t.world == self.world
                        && distance(offset(t.pos, 0.8), self.pos) < 1.55
                        && blocks.clear(&self.world, offset(t.pos, 0.8), self.pos)
                })
            {
                out.push(Event::Pickup {
                    id: self.id,
                    player: t.id,
                    stack,
                });
            }
        }
        if self.dropped && self.resting && !blocks.solid(&self.world, cell(offset(self.pos, -0.13)))
        {
            self.resting = false;
        }
        if !self.resting {
            let hit = if self.dropped {
                None
            } else {
                targets
                    .iter()
                    .filter(|t| t.world == self.world && t.id != self.owner)
                    .filter_map(|t| self.contact(t, previous, blocks).map(|time| (time, t.id)))
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            };
            let end = along(self.pos, self.v, hit.map_or(1., |h| h.0));
            if !blocks.clear(&self.world, self.pos, end) {
                // Bisect the swept segment to the last unobstructed point.
                let mut lo = self.pos;
                let mut hi = end;
                for _ in 0..14 {
                    let mid = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
                    if blocks.clear(&self.world, self.pos, mid) {
                        lo = mid
                    } else {
                        hi = mid
                    }
                }
                self.pos = lo;
                if self.dropped {
                    self.resting =
                        self.v[1] <= 0. && blocks.solid(&self.world, cell(offset(self.pos, -0.13)));
                    self.v = [0.; 3];
                } else if self.stack.item == Item::Bow {
                    self.resting = true;
                    self.embedded = Some(cell(hi));
                    self.pickup_at = self.age + 5;
                    self.v = [0.; 3];
                    out.push(self.packet(players::velocity(self.id, self.v)));
                } else {
                    if self.stack.item == Item::FishingRod {
                        self.embedded = Some(cell(hi));
                    }
                    return self.impact(None, targets, blocks, out);
                }
            } else {
                self.pos = end;
                if let Some((_, id)) = hit {
                    return self.impact(Some(id), targets, blocks, out);
                }
            }
            let gravity = if self.entity_type() == 53 {
                0.
            } else if self.dropped {
                0.04
            } else if matches!(self.entity_type(), 6 | 110) {
                0.05
            } else {
                0.03
            };
            let wet = blocks.medium(&self.world, cell(self.pos)) == Medium::Water;
            let drag = if self.entity_type() == 53 {
                1.
            } else if wet && !self.dropped {
                if self.stack.item == Item::Bow {
                    0.6
                } else {
                    0.8
                }
            } else if self.dropped {
                0.98
            } else {
                0.99
            };
            if self.stack.item == Item::FishingRod && !self.dropped && !wet {
                // Legacy hooks fall first and then lose 8% of their speed.
                self.v[1] -= 0.04;
                self.v = self.v.map(|x| x * 0.92);
            } else {
                self.v = self.v.map(|x| x * drag);
            }
            if !self.resting && (wet || self.dropped || self.stack.item != Item::FishingRod) {
                if wet && (self.dropped || self.stack.item == Item::FishingRod) {
                    self.v[1] = (self.v[1] + 0.02).min(0.1);
                } else {
                    self.v[1] -= gravity;
                }
            }
        } else if self.hooked.is_none() {
            return true;
        }
        let [yaw, pitch] = self.angles();
        for packet in players::movement(self.id, self.pos, yaw, pitch, self.resting) {
            out.push(self.packet(packet))
        }
        true
    }
}
type ReplayBody = (i32, String, Point, i32, [f32; 2], Vec<Packet>);

impl Projectiles {
    /// Recorded spawns must never refer to a live entity. The replay camera uses
    /// a private world and the same ghost IDs for owners and hooked targets.
    pub(crate) fn replay(&self, world: &str, roster: &[i32]) -> Vec<ReplayBody> {
        let ghost = |id: i32| {
            roster
                .iter()
                .position(|&n| n == id)
                .map(|i| 1_780_000_000 + i as i32)
        };
        self.active
            .iter()
            .filter(|b| b.world == world)
            .map(|b| {
                let packets = b.spawn_for(ghost(b.owner).unwrap_or(0), b.hooked.and_then(ghost));
                (
                    b.id,
                    b.stack.item.name().to_owned(),
                    b.pos,
                    b.owner,
                    b.angles(),
                    packets,
                )
            })
            .collect()
    }
    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }
    pub fn count(&self, w: &str) -> usize {
        self.active.iter().filter(|e| e.world == w).count()
    }
    pub fn remove_world(&mut self, world: &str) {
        self.previous.retain(|_, (w, _)| w != world);
        self.active.retain(|e| e.world != world)
    }
    pub fn hide(&self, world: &str) -> Packet {
        let mut b = vec![];
        let entities = self.active.iter().filter(|e| e.world == world);
        var(&mut b, entities.clone().count() as i32);
        for e in entities {
            var(&mut b, e.id)
        }
        (79, b)
    }
    pub fn visible(&self, world: &str) -> Vec<Packet> {
        self.active
            .iter()
            .filter(|e| e.world == world)
            .flat_map(Body::spawn)
            .collect()
    }
    fn create(&mut self, owner: &Target, stack: Stack, v: Point, dropped: bool) -> Vec<Event> {
        if self.active.len() >= 4096 || stack.is_empty() || !v.iter().all(|n| n.is_finite()) {
            return vec![];
        }
        self.serial = self.serial.wrapping_add(1) & 0x3fff_ffff;
        let body = Body {
            id: i32::MAX - self.serial,
            world: owner.world.clone(),
            owner: owner.id,
            pos: offset(
                owner.pos,
                (if dropped { 1.3 } else { 1.52 }) - if owner.sneak { 0.35 } else { 0. },
            ),
            v,
            stack,
            dropped,
            age: 0,
            resting: false,
            hooked: None,
            embedded: None,
            pickup_at: 20,
            critical: false,
        };
        let out = body.spawn().into_iter().map(|p| body.packet(p)).collect();
        // Retain the launch even if the first physics step consumes this
        // projectile before the next replay sample.
        crate::arena::replays::created(
            &body.world,
            body.owner,
            body.id,
            stack.item.name(),
            body.pos,
            body.angles(),
            |owner| body.spawn_for(owner, None),
        );
        self.active.push(body);
        out
    }
    pub fn launch(
        &mut self,
        owner: &Target,
        yaw: f32,
        pitch: f32,
        stack: Stack,
        power: f64,
    ) -> Vec<Event> {
        // Legacy throws start at the look vector alone. The thrower's own
        // movement was only added to projectiles in later versions.
        let v = match stack.item {
            Item::Bow if power >= 0.1 => direction(yaw, pitch, 3. * power.min(1.)),
            Item::FishingRod => {
                if let Some(i) = self.active.iter().position(|e| {
                    e.owner == owner.id && !e.dropped && e.stack.item == Item::FishingRod
                }) {
                    let rod = self.active.swap_remove(i);
                    // PvP rods push on contact only. Reeling never moves a player.
                    return vec![rod.destroy()];
                }
                direction(yaw, pitch, 1.5)
            }
            Item::EnderPearl | Item::Snowball | Item::Egg => direction(yaw, pitch, 1.5),
            item if item.name() == "fire_charge" => direction(yaw, pitch, 1.2),
            Item::SplashHealing | Item::SplashSpeed | Item::SplashPoison => {
                bottle_direction(yaw, pitch)
            }
            _ => return vec![],
        };
        let before = self.active.len();
        let out = self.create(owner, stack, v, false);
        if let Some(body) = self.active.get_mut(before) {
            body.critical = stack.item == Item::Bow && power >= 1.;
        }
        out
    }
    pub fn drop_item(&mut self, owner: &Target, yaw: f32, pitch: f32, stack: Stack) -> Vec<Event> {
        self.create(owner, stack, offset(direction(yaw, pitch, 0.3), 0.1), true)
    }
    /// Run before player pickup offers and merges. Only dropped item entities
    /// are candidates. A rejected or partial insert leaves the remainder live.
    pub fn gather_drops(
        &mut self,
        mut accept: impl FnMut(&str, [i32; 3], Stack) -> u8,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        self.active.retain_mut(|body| {
            if !body.dropped {
                return true;
            }
            let count = accept(&body.world, cell(body.pos), body.stack);
            if count == 0 || count > body.stack.count {
                return true;
            }
            body.stack.count -= count;
            if body.stack.is_empty() {
                events.push(body.destroy());
                false
            } else {
                events.push(body.packet(body.stack_packet()));
                true
            }
        });
        events
    }
    pub fn collect(&mut self, id: i32, player: i32, accepted: u8) -> Vec<Event> {
        let Some(i) = self.active.iter().position(|e| {
            e.id == id
                && e.pickup()
                    .is_some_and(|s| accepted > 0 && accepted <= s.count)
        }) else {
            return vec![];
        };
        let e = &mut self.active[i];
        let mut b = vec![];
        var(&mut b, id);
        var(&mut b, player);
        var(&mut b, i32::from(accepted));
        if e.dropped && accepted < e.stack.count {
            e.stack.count -= accepted;
            return vec![e.packet((128, b)), e.packet(e.stack_packet())];
        }
        let e = self.active.swap_remove(i);
        vec![e.packet((128, b)), e.destroy()]
    }
    pub fn rod_cost(&self, owner: i32) -> u16 {
        match self
            .active
            .iter()
            .find(|e| e.owner == owner && !e.dropped && e.stack.item == Item::FishingRod)
        {
            Some(e) if e.hooked.is_some() => 3,
            Some(e) if e.resting => 2,
            _ => 0,
        }
    }
    pub fn cancel_rod(&mut self, owner: i32) -> Vec<Event> {
        let mut out = vec![];
        self.active.retain(|e| {
            if e.owner == owner && !e.dropped && e.stack.item == Item::FishingRod {
                out.push(e.destroy());
                false
            } else {
                true
            }
        });
        out
    }
    pub fn remove_owner(&mut self, id: i32) -> Vec<Event> {
        let mut out = vec![];
        self.active.retain(|e| {
            if !e.dropped && (e.owner == id || e.hooked == Some(id)) {
                out.push(e.destroy());
                false
            } else {
                true
            }
        });
        out
    }
    // Merge before offering stacks for pickup, so the inventory always sees
    // the same count that collect() will commit. Keep labels and enchantments.
    fn merge(&mut self, blocks: &Blocks) -> Vec<Event> {
        let mut candidates = std::collections::HashMap::new();
        let mut out = vec![];
        for i in 0..self.active.len() {
            let (prior, rest) = self.active.split_at_mut(i);
            let a = &mut rest[0];
            if !a.dropped || !a.resting || a.stack.count >= a.stack.max_stack() {
                continue;
            }
            let mut item = a.stack;
            item.count = 1;
            let key = (a.world.clone(), cell(a.pos), item);
            if let Some(&j) = candidates.get(&key) {
                let b: &mut Body = &mut prior[j];
                if distance(a.pos, b.pos) <= 0.75 && blocks.clear(&a.world, a.pos, b.pos) {
                    let moved = (b.stack.max_stack() - b.stack.count).min(a.stack.count);
                    b.stack.count += moved;
                    a.stack.count -= moved;
                    b.age = b.age.min(a.age);
                    out.push(b.packet(b.stack_packet()));
                    if a.stack.is_empty() {
                        out.push(a.destroy());
                        if b.stack.count == b.stack.max_stack() {
                            candidates.remove(&key);
                        }
                        continue;
                    }
                    out.push(a.packet(a.stack_packet()));
                }
            }
            candidates.insert(key, i);
        }
        self.active.retain(|a| !a.stack.is_empty());
        out
    }
    pub fn tick(&mut self, targets: &[Target], blocks: &Blocks) -> Vec<Event> {
        if self.active.is_empty() {
            return Vec::new();
        }
        self.ticks = self.ticks.wrapping_add(1);
        let mut events = if self.ticks.is_multiple_of(10) {
            self.merge(blocks)
        } else {
            Vec::new()
        };
        // Bin candidates per world and horizontal chunk. The halo covers
        // arrow flight, or potion range plus movement.
        let mut bins = std::collections::BTreeMap::new();
        let tile = |v: f64| (v.floor() as i32).div_euclid(16);
        if targets.len() > 8 {
            for t in targets {
                for x in tile(t.pos[0] - 8.)..=tile(t.pos[0] + 8.) {
                    for z in tile(t.pos[2] - 8.)..=tile(t.pos[2] + 8.) {
                        bins.entry(t.world.as_str())
                            .or_insert_with(std::collections::BTreeMap::new)
                            .entry((x, z))
                            .or_insert_with(Vec::new)
                            .push(t.clone());
                    }
                }
            }
        }
        // A pearl can fly far beyond its owner's spatial bin. Validate the
        // owner against the full tick snapshot, including the launch world.
        let mut current = std::collections::HashMap::new();
        if self.active.iter().any(|e| !e.dropped && !e.resting) {
            current.extend(targets.iter().map(|t| (t.id, t.world.as_str())));
        }
        let previous = &self.previous;
        let update = |batch: &mut [Body]| {
            let mut out = Vec::new();
            for e in batch {
                let nearby = if bins.is_empty() || e.stack.item == Item::FishingRod {
                    targets
                } else {
                    bins.get(e.world.as_str())
                        .and_then(|chunks| chunks.get(&(tile(e.pos[0]), tile(e.pos[2]))))
                        .map_or(&[][..], Vec::as_slice)
                };
                let stale_pearl = !e.dropped
                    && e.stack.item == Item::EnderPearl
                    && current.get(&e.owner).copied() != Some(e.world.as_str());
                if stale_pearl || !e.step(nearby, previous, blocks, &mut out) {
                    out.push(e.destroy());
                    e.age = u32::MAX
                }
            }
            out
        };
        // Isolated bodies only read the immutable terrain and player snapshot.
        // Commit effects in spawn order even if workers finish out of order.
        let n = self.active.len();
        let out = if n >= 256 {
            std::thread::scope(|scope| {
                let jobs: Vec<_> = self
                    .active
                    .chunks_mut(n.div_ceil(4))
                    .map(|batch| scope.spawn(move || update(batch)))
                    .collect();
                jobs.into_iter()
                    .flat_map(|job| job.join().expect("projectile worker"))
                    .collect()
            })
        } else {
            update(&mut self.active)
        };
        self.active.retain(|e| e.age != u32::MAX);
        if self.active.iter().any(|e| !e.dropped && !e.resting) {
            self.previous.retain(|id, _| current.contains_key(id));
            for t in targets {
                let prev = self.previous.entry(t.id).or_default();
                if prev.0 != t.world {
                    prev.0.clone_from(&t.world);
                }
                prev.1 = t.pos;
            }
        } else {
            self.previous.clear();
        }
        events.extend(out);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn player(id: i32, z: f64) -> Target {
        Target {
            id,
            pos: [0., 64., z],
            world: "main".into(),
            velocity: [0.; 3],
            sneak: false,
            holding_rod: true,
        }
    }
    #[test]
    fn arrow_catches_crossing_target_without_sweeping_teleports() {
        let b = Blocks::default();
        for (x, expected) in [(0.8, true), (4., false)] {
            let mut shots = Projectiles::default();
            let mut t = player(2, 4.5);
            t.pos[0] = -x;
            shots.launch(&player(1, 0.), 0., 0., Stack::new(Item::Bow, 1), 1.);
            shots.tick(std::slice::from_ref(&t), &b);
            t.pos[0] = x;
            let events = shots.tick(&[t], &b);
            assert_eq!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::Hit { target: 2, .. })),
                expected
            );
        }
    }

    #[test]
    fn replay_hook_references_ghosts_only() {
        let mut shots = Projectiles::default();
        let a = player(1, 0.);
        shots.launch(&a, 0., 0., Stack::new(Item::FishingRod, 1), 1.);
        shots.tick(&[a, player(2, 1.)], &Blocks::default());
        let frames = shots.replay("main", &[1, 2]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].3, 1);
        assert_eq!(
            frames[0].5,
            shots.active[0].spawn_for(1_780_000_000, Some(1_780_000_001))
        );
        assert!(shots.replay("lobby", &[1, 2]).is_empty());
    }

    #[test]
    fn vertical_potions_land_at_feet_regardless_of_yaw() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.5);
        owner.pos[0] = 0.5;
        let blocks = Blocks::default();
        for yaw in [0., 90., 135., -90.] {
            p.launch(&owner, yaw, 90., Stack::new(Item::SplashHealing, 1), 1.);
            let [x, y, z] = p.active[0].v;
            assert!(x.hypot(z) < 1e-8 && (y + 0.5).abs() < 1e-8);
            let events: Vec<_> = (0..4)
                .flat_map(|_| p.tick(std::slice::from_ref(&owner), &blocks))
                .collect();
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e,Event::Splash{target:1,strength,..} if *strength>0.999))
            );
            assert!(p.active.is_empty());
        }
    }

    #[test]
    fn glancing_pearl_keeps_tangential_position_and_rejects_enclosed_landings() {
        let mut blocks = Blocks::default();
        blocks.restore("main", &[([1, 65, 0], 1)]).unwrap();
        let contact = [0.99999, 65.2, 0.5];
        let v = [0.05, 0., 1.4];
        let dest = pearl_destination(&blocks, "main", contact, v).unwrap();
        assert!((dest[0] - 0.7).abs() < 0.001);
        assert_eq!(dest[2], contact[2]);
        assert!(!blocks.collides("main", dest));
        blocks
            .restore(
                "main",
                &[([0, 66, 0], 1), ([0, 65, -1], 1), ([1, 65, 0], 1)],
            )
            .unwrap();
        assert!(pearl_destination(&blocks, "main", contact, v).is_none());
    }

    #[test]
    fn changing_world_cancels_pending_pearl() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.);
        p.launch(&owner, 0., 90., Stack::new(Item::EnderPearl, 1), 1.);
        let blocks = Blocks::default();
        p.tick(std::slice::from_ref(&owner), &blocks);
        owner.world = "lobby".into();
        let events = p.tick(&[owner], &blocks);
        assert!(p.is_empty());
        assert!(!events.iter().any(|e| matches!(e, Event::Teleport { .. })));
    }

    #[test]
    fn ceiling_pearl_has_headroom_and_no_wall_crossing() {
        let mut blocks = Blocks::default();
        blocks.restore("main", &[([0, 66, 0], 1)]).unwrap();
        let mut owner = player(1, 0.5);
        owner.pos[0] = 0.5;
        let mut p = Projectiles::default();
        p.launch(&owner, 0., -90., Stack::new(Item::EnderPearl, 1), 1.);
        let events = p.tick(&[owner], &blocks);
        assert!(
            events
                .iter()
                .any(|event| matches!(event,Event::Teleport{owner:1,pos} if
            (64.0..=64.2).contains(&pos[1]) && !blocks.collides("main",*pos)))
        );
    }

    #[test]
    fn rod_releases_mined_support_without_offering_arrow_pickup() {
        let mut blocks = Blocks::default();
        blocks.restore("main", &[([0, 65, 1], 1)]).unwrap();
        let mut p = Projectiles::default();
        let owner = player(1, 0.);
        p.launch(&owner, 0., 0., Stack::new(Item::FishingRod, 1), 1.);
        let targets = std::slice::from_ref(&owner);
        p.tick(targets, &blocks);
        assert_eq!(p.rod_cost(1), 2);
        assert!(p.active[0].pickup().is_none());
        let y = p.active[0].pos[1];
        blocks.restore("main", &[]).unwrap();
        p.tick(targets, &blocks);
        assert!(p.active[0].pos[1] < y);
        assert_eq!(p.rod_cost(1), 0);
    }

    #[test]
    fn fireball_single_impact_and_shielded_blast() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.5);
        owner.pos[0] = 0.5;
        let mut b = Blocks::default();
        b.restore("main", &[([0, 65, 2], 1), ([0, 64, 2], 1)])
            .unwrap();
        let charge = Stack::new(Item::from_name("fire_charge").unwrap(), 1);
        p.launch(&owner, 0., 0., charge, 1.);
        assert_eq!(p.active[0].entity_type(), 53);
        p.tick(&[], &b);
        let events = p.tick(&[], &b);
        let impacts: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Explosion {
                    owner: 1,
                    world,
                    pos,
                } if world == "main" => Some(*pos),
                _ => None,
            })
            .collect();
        assert_eq!(impacts.len(), 1);
        let pos = impacts[0];
        assert!((pos[2] - 2.).abs() < 0.001);
        assert!(p.active.is_empty());
        assert!(blast(&b, "main", pos, [0.5, 64., 3.5]).is_none());
        let (damage, v) = blast(&b, "main", pos, owner.pos).unwrap();
        assert!(damage > 0. && damage <= 3. && v[2] < 0.);
        assert!(blast(&b, "main", [0.5, 64.01, 0.5], owner.pos).unwrap().1[1] > 0.75);
        assert!(blast(&b, "main", pos, [0.5, 64., -6.]).is_none());
    }

    #[test]
    fn rod_breaks_when_target_moves_behind_wall() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.);
        let mut victim = player(2, 1.);
        owner.pos[0] = 0.5;
        victim.pos[0] = 0.5;
        let mut b = Blocks::default();
        b.restore("main", &[([0, 65, 2], 1)]).unwrap();
        p.launch(&owner, 0., 0., Stack::new(Item::FishingRod, 1), 1.);
        p.tick(&[owner.clone(), victim.clone()], &b);
        assert_eq!(p.active[0].hooked, Some(2));
        victim.pos[2] = 3.5;
        p.tick(&[owner, victim], &b);
        assert!(p.active.is_empty());
    }

    #[test]
    fn rod_tether_expires_at_distance() {
        let mut p = Projectiles::default();
        let owner = player(1, 0.);
        let mut victim = player(2, 1.);
        let blocks = Blocks::default();
        p.launch(&owner, 0., 0., Stack::new(Item::FishingRod, 1), 1.);
        p.tick(&[owner.clone(), victim.clone()], &blocks);
        assert_eq!(p.active[0].hooked, Some(2));
        victim.pos[2] = 40.;
        let events = p.tick(&[owner, victim], &blocks);
        assert!(p.active.is_empty());
        assert!(matches!(events.as_slice(), [Event::Packet(_, (79, _))]));
    }

    #[test]
    fn rod_swap_destroys_hook_without_pull() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.);
        let victim = player(2, 1.);
        let cast = Stack::new(Item::FishingRod, 1);
        p.launch(&owner, 0., 0., cast, 1.);
        let events = p.tick(&[owner.clone(), victim.clone()], &Blocks::default());
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Hit {
                target: 2,
                damage: 0.,
                ..
            }
        )));
        assert_eq!(p.rod_cost(1), 3);
        owner.holding_rod = false;
        let events = p.tick(&[owner.clone(), victim], &Blocks::default());
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], Event::Packet(_, (79, _))));
        assert_eq!(p.rod_cost(1), 0);
        p.launch(&owner, 0., 0., cast, 1.);
        assert_eq!(p.cancel_rod(1).len(), 1);
        assert!(p.active.is_empty());
    }
    #[test]
    fn movement_and_bow_bonuses() {
        let mut p = Projectiles::default();
        let mut owner = player(1, 0.);
        owner.velocity = [0., -0.1, 0.2];
        let mut bow = Stack::new(Item::Bow, 1);
        bow.power = 2;
        bow.punch = 1;
        p.launch(&owner, 0., 0., bow, 1.);
        assert_eq!(p.active[0].v, [0., 0., 3.]);
        let events = p.tick(&[player(2, 3.), player(3, 2.)], &Blocks::default());
        assert!(
            events.iter().any(
                |e| matches!(e,Event::Hit{target:3,damage,velocity,..}if (11.0..=17.).contains(damage) && velocity[2]>0.99)
            )
        );
    }
    #[test]
    fn hooks_and_throws_follow_legacy_flight() {
        let b = Blocks::default();
        let mut owner = player(1, 0.);
        owner.velocity = [0.2, 0.3, 0.28];
        // Position after five ticks of the 1.7.10 update order.
        for (item, drag, gravity, falls_first) in [
            (Item::FishingRod, 0.92, 0.04, true),
            (Item::EnderPearl, 0.99, 0.03, false),
        ] {
            let mut p = Projectiles::default();
            p.launch(&owner, 0., 0., Stack::new(item, 1), 1.);
            let [mut y, mut z] = [65.52, 0.];
            let [mut vy, mut vz] = [0., 1.5];
            for _ in 0..5 {
                p.tick(std::slice::from_ref(&owner), &b);
                y += vy;
                z += vz;
                vy = if falls_first {
                    (vy - gravity) * drag
                } else {
                    vy * drag - gravity
                };
                vz *= drag;
            }
            let pos = p.active[0].pos;
            assert!(pos[0].abs() < 1e-9);
            assert!((pos[1] - y).abs() < 1e-9 && (pos[2] - z).abs() < 1e-9);
        }
    }
    #[test]
    fn only_full_draws_roll_bonus_damage() {
        let hits = |power| {
            let mut p = Projectiles::default();
            for _ in 0..200 {
                p.launch(&player(1, 0.), 0., 0., Stack::new(Item::Bow, 1), power);
            }
            let mut seen: Vec<_> = p
                .tick(&[player(2, 2.)], &Blocks::default())
                .into_iter()
                .filter_map(|e| match e {
                    Event::Hit { damage, .. } => Some(damage as i32),
                    _ => None,
                })
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen
        };
        assert_eq!(hits(1.), [6, 7, 8, 9, 10]);
        assert_eq!(hits(0.9), [6]);
    }
    #[test]
    fn wall_intercepts_arrows_and_permits_recovery() {
        let mut blocks = Blocks::default();
        blocks.restore("main", &[([0, 65, 1], 1)]).unwrap();
        let mut p = Projectiles::default();
        let owner = player(1, 0.);
        p.launch(&owner, 0., 0., Stack::new(Item::Bow, 1), 1.);
        let events = p.tick(&[player(2, 2.)], &blocks);
        assert!(!events.iter().any(|e| matches!(e, Event::Hit { .. })));
        assert!(p.active[0].embedded.is_some());
        for _ in 0..4 {
            p.tick(std::slice::from_ref(&owner), &blocks);
        }
        let events = p.tick(&[owner], &blocks);
        assert!(
            events
                .iter()
                .any(|e| matches!(e,Event::Pickup{stack,..}if stack.item==Item::Arrow))
        );
    }
    #[test]
    fn eggs_and_snowballs_knock_back_without_damage() {
        let mut p = Projectiles::default();
        let owner = player(1, 0.);
        for item in [Item::Egg, Item::Snowball] {
            p.launch(&owner, 0., 0., Stack::new(item, 1), 1.);
            let events = p.tick(&[player(2, 1.)], &Blocks::default());
            assert!(events.iter().any(
                |e| matches!(e,Event::Hit{target:2,damage:0.,velocity,..} if velocity[2]>0.39)
            ));
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::Packet(_, (35, _))))
            );
            assert_eq!(p.count("main"), 0);
        }
    }

    #[test]
    fn wall_prevents_splash_and_pearl_clipping() {
        let mut b = Blocks::default();
        b.restore("main", &[([0, 64, 1], 1), ([0, 65, 1], 1)])
            .unwrap();
        let mut owner = player(1, 0.);
        owner.pos[0] = 0.5;
        let mut victim = player(2, 2.4);
        victim.pos[0] = 0.5;
        let mut p = Projectiles::default();
        p.launch(&owner, 0., 0., Stack::new(Item::EnderPearl, 1), 1.);
        let targets = [owner.clone(), victim];
        let events = p.tick(&targets, &b);
        assert!(events.iter().any(
            |e| matches!(e,Event::Teleport{pos,..} if pos[2]<=0.7 && !b.collides("main",*pos))
        ));
        p.launch(&owner, 0., 20., Stack::new(Item::SplashPoison, 1), 1.);
        let events: Vec<_> = (0..4).flat_map(|_| p.tick(&targets, &b)).collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Splash { target: 1, .. }))
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Splash { target: 2, .. }))
        );
    }

    #[test]
    fn hopper_collection_precedes_pickup_offers_and_ignores_projectiles() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        p.drop_item(&a, 0., 0., Stack::new(Item::Bread, 7));
        p.launch(&a, 0., 0., Stack::new(Item::Snowball, 1), 1.);
        let updates = p.gather_drops(|world, cell, stack| {
            assert_eq!(world, "main");
            assert_eq!(cell, [0, 65, 0]);
            assert_eq!(stack.item, Item::Bread);
            3
        });
        assert!(matches!(updates.as_slice(), [Event::Packet(_, (102, _))]));
        assert_eq!(p.active[0].stack.count, 4);
        assert!(p.gather_drops(|_, _, _| 5).is_empty());
        assert_eq!(p.active[0].stack.count, 4);
        let updates = p.gather_drops(|_, _, s| s.count);
        assert!(matches!(updates.as_slice(), [Event::Packet(_, (79, _))]));
        assert_eq!(p.active.len(), 1);
        assert_eq!(p.active[0].stack.item, Item::Snowball);
    }

    #[test]
    fn merge_without_loss_and_partial_collection() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        for stack in [
            Stack::new(Item::Bread, 60),
            Stack::new(Item::Bread, 10),
            Stack::new(Item::Bread, 1).with_name("test"),
        ] {
            p.drop_item(&a, 0., 90., stack);
        }
        for _ in 0..20 {
            p.tick(&[], &Blocks::default());
        }
        assert_eq!(
            p.active.iter().map(|b| b.stack.count).collect::<Vec<_>>(),
            [64, 6, 1]
        );
        let id = p.active[1].id;
        assert!(!p.collect(id, 2, 4).is_empty());
        assert_eq!(p.active[1].stack.count, 2);
        assert!(p.collect(id, 3, 4).is_empty());
        assert!(!p.collect(id, 3, 2).is_empty());
        assert_eq!(p.active.len(), 2);
    }
    #[test]
    fn parallel_world_updates_match_serial_targets() {
        let mut p = Projectiles::default();
        let b = Blocks::default();
        let owner = player(1, 0.);
        for _ in 0..256 {
            p.launch(&owner, 0., 0., Stack::new(Item::Bow, 1), 1.);
        }
        let mut targets = vec![player(2, 2.)];
        for i in 3..13 {
            let mut far = player(i, 2.);
            far.world = "other".into();
            targets.push(far)
        }
        let events = p.tick(&targets, &b);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Hit { target: 2, .. }))
                .count(),
            256
        );
        assert!(p.active.is_empty())
    }
    #[test]
    fn floor_impact_and_pickup_delay() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        let targets = std::slice::from_ref(&a);
        let blocks = Blocks::default();
        p.launch(&a, 0., 90., Stack::new(Item::EnderPearl, 1), 1.);
        p.tick(targets, &blocks);
        assert!(p.tick(targets, &blocks).iter().any(|e| matches!(e,
            Event::Teleport { owner:1, pos } if (64.0..64.2).contains(&pos[1]))));
        p.drop_item(&a, 0., 90., Stack::new(Item::Bread, 2));
        for _ in 0..19 {
            assert!(
                !p.tick(targets, &blocks)
                    .iter()
                    .any(|e| matches!(e, Event::Pickup { .. }))
            );
        }
        assert!(p.tick(targets, &blocks).iter().any(|e| matches!(e,
            Event::Pickup{player:1,stack,..} if stack.count==2)));
    }

    #[test]
    fn direct_splash_and_world_isolation() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        let mut other = player(2, 0.5);
        other.world = "remote".into();
        p.launch(&a, 0., 20., Stack::new(Item::SplashHealing, 1), 1.);
        let events = p.tick(&[a, other, player(3, 0.5)], &Blocks::default());
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Splash {
                target: 3,
                strength: 1.,
                ..
            }
        )));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Splash { target: 2, .. }))
        );
    }

    #[test]
    fn arrow_cannot_skip_target() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        let mut ghost = player(2, 1.);
        ghost.world = "other".into();
        p.launch(&a, 0., 0., Stack::new(Item::Bow, 1), 1.);
        let events = p.tick(&[a, ghost, player(3, 2.)], &Blocks::default());
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Hit {
                target: 3,
                damage,
                ..
            } if (6.0..=10.).contains(damage)
        )));
        assert!(p.active.is_empty());
    }
    #[test]
    fn rod_cannot_push_through_cover_when_angler_steps_behind_wall() {
        let mut b = Blocks::default();
        b.restore("main", &[([0, 64, 0], 1), ([0, 65, 0], 1)])
            .unwrap();
        let mut p = Projectiles::default();
        let mut owner = player(1, 1.5);
        owner.pos[0] = 0.5;
        let mut target = player(2, 4.);
        target.pos[0] = 0.5;
        p.launch(&owner, 0., 0., Stack::new(Item::FishingRod, 1), 1.);
        p.tick(&[owner.clone(), target.clone()], &b);
        owner.pos[2] = -0.5;
        let events = p.tick(&[owner, target], &b);
        assert!(p.is_empty());
        assert!(!events.iter().any(|e| matches!(e, Event::Hit { .. })));
    }

    #[test]
    fn rod_to_sword_combo_only_pushes_once_before_reel() {
        let b = Blocks::default();
        let mut p = Projectiles::default();
        let targets = [player(1, 0.), player(2, 0.)];
        let cast = Stack::new(Item::FishingRod, 1);
        p.launch(&targets[0], 0., 0., cast, 1.);
        let mut events = p.tick(&targets, &b);
        events.extend(p.tick(&targets, &b));
        events.extend(p.launch(&targets[0], 0., 0., cast, 1.));
        let hits: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Hit {
                    target: 2,
                    velocity,
                    damage: 0.,
                    ..
                } => Some(*velocity),
                _ => None,
            })
            .collect();
        assert_eq!(hits.len(), 1);
        let [x, y, z] = hits[0];
        assert!(x.abs() < 1e-8 && (z - 0.37).abs() < 1e-8 && y == 0.29);
        let next = obsidian_combat::Config::default().knockback(hits[0], [0., 1.], false, 0);
        assert!((next[2] - 0.585).abs() < 1e-8);
        assert_eq!(next[1], 0.4);
    }

    #[test]
    fn rod_points_away_even_after_crossing() {
        for x in [-2., 0., 2.] {
            for z in [-2., 0., 2.] {
                let v = rod_push([x, 65., z], [0., 65., 0.], [0., 0., 1.]);
                assert!(v[0] * x + v[2] * z <= 0.);
                assert!(v[0].hypot(v[2]) <= 0.371);
            }
        }
    }
    #[test]
    fn rod_retracts_and_drops_survive_disconnect() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        let rod = Stack::new(Item::FishingRod, 1);
        p.launch(&a, 0., 0., rod, 1.);
        let hit = p.tick(&[a.clone(), player(2, 1.)], &Blocks::default());
        assert!(hit.iter().any(
            |e| matches!(e,Event::Hit{target:2,velocity,..} if velocity[2]>0.36 && velocity[2]<0.38 && velocity[1]==0.29)
        ));
        assert!(matches!(
            p.launch(&a, 0., 0., rod, 1.).as_slice(),
            [Event::Packet(_, (79, _))]
        ));
        p.drop_item(&a, 0., 0., rod);
        p.remove_owner(1);
        assert_eq!(p.active.len(), 1);
        let id = p.active[0].id;
        assert_eq!(p.collect(id, 2, 1).len(), 2);
        assert!(p.collect(id, 2, 1).is_empty());
    }
}
