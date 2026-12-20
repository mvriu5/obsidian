//! Server-owned transient entities. Advance once per world tick (20 Hz).
use crate::{
    blocks::Blocks,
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
}

pub enum Event {
    Packet(String, Packet),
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

#[derive(Default)]
pub struct Projectiles {
    serial: i32,
    active: Vec<Body>,
}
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
fn direction(yaw: f32, pitch: f32, speed: f64) -> Point {
    let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
    [-sy * cp * speed, -sp * speed, cy * cp * speed]
}
impl Body {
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
            _ => 110,
        }
    }
    fn spawn(&self) -> Vec<Packet> {
        let mut b = vec![];
        var(&mut b, self.id);
        b.extend((0x6f6273696469416e8000000000000000_u128 | self.id as u128).to_be_bytes());
        var(&mut b, self.entity_type());
        b.extend(self.pos.into_iter().flat_map(f64::to_be_bytes));
        // The entity spawn embeds the same LP vector as Set Entity Motion.
        b.extend_from_slice(&players::velocity(0, self.v).1[1..]);
        b.extend([0; 3]);
        var(
            &mut b,
            if !self.dropped && matches!(self.stack.item, Item::FishingRod | Item::Bow) {
                self.owner
            } else {
                0
            },
        );
        let mut out = vec![(1, b)];
        if self.dropped || self.entity_type() == 110 {
            let mut data = vec![];
            var(&mut data, self.id);
            data.extend([8, 7]);
            self.stack.encode(&mut data);
            data.push(255);
            out.push((102, data));
        }
        out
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
            Item::EnderPearl => {
                if !blocks.collides(&self.world, self.pos) {
                    out.push(Event::Teleport {
                        owner,
                        pos: self.pos,
                    });
                }
            }
            item @ (Item::SplashHealing | Item::SplashSpeed | Item::SplashPoison) => {
                for t in targets.iter().filter(|t| t.world == self.world) {
                    let d = distance(t.pos, self.pos);
                    let strength = if hit == Some(t.id) {
                        1.0
                    } else {
                        (1. - d / 4.) as f32
                    };
                    if strength > 0. {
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
                if let Some(target) = hit {
                    let speed = distance(self.v, [0.; 3]);
                    let h = self.v[0].hypot(self.v[2]).max(1e-8);
                    let damage = if item == Item::Bow {
                        (speed * 2.).ceil() as f32
                    } else {
                        0.
                    };
                    out.push(Event::Hit {
                        owner,
                        target,
                        damage,
                        velocity: [self.v[0] * 0.4 / h, 0.35, self.v[2] * 0.4 / h],
                    });
                }
                if item == Item::FishingRod {
                    self.hooked = hit;
                    self.resting = true;
                    self.v = [0.; 3];
                    out.push(self.packet(players::velocity(self.id, self.v)));
                    return true;
                }
            }
        }
        false
    }
    fn step(&mut self, targets: &[Target], blocks: &Blocks, out: &mut Vec<Event>) -> bool {
        self.age += 1;
        if self.age >= if self.dropped { 6000 } else { 600 } || self.pos[1] < -64. {
            return false;
        }
        if !self.dropped
            && self.stack.item == Item::FishingRod
            && !targets.iter().any(|t| {
                t.id == self.owner && t.world == self.world && distance(t.pos, self.pos) < 32.
            })
        {
            return false;
        }
        if let Some(id) = self.hooked {
            let Some(t) = targets.iter().find(|t| t.id == id && t.world == self.world) else {
                return false;
            };
            self.pos = offset(t.pos, 1.);
        }
        if self.dropped && self.age >= 20 {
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
                    stack: self.stack,
                });
            }
        }
        if self.dropped && self.resting && !blocks.solid(&self.world, cell(offset(self.pos, -0.13)))
        {
            self.resting = false;
        }
        if !self.resting {
            // Resolve blocks before players at most 1/8 block apart even for fast arrows.
            let steps = (distance(self.v, [0.; 3]) * 8.).ceil().max(1.);
            for _ in 0..steps as usize {
                let next = std::array::from_fn(|i| self.pos[i] + self.v[i] / steps);
                if blocks.solid(&self.world, cell(next)) {
                    if self.dropped {
                        self.resting = self.v[1] <= 0.
                            && blocks.solid(&self.world, cell(offset(self.pos, -0.13)));
                        self.v = [0.; 3];
                        break;
                    }
                    return self.impact(None, targets, blocks, out);
                }
                self.pos = next;
                if !self.dropped
                    && let Some(t) = targets.iter().find(|t| {
                        t.world == self.world
                            && (t.id != self.owner || self.age > 5)
                            && (0..3).all(|i| {
                                (-0.4..=if i == 1 { 1.9 } else { 0.4 })
                                    .contains(&(next[i] - t.pos[i]))
                            })
                    })
                {
                    return self.impact(Some(t.id), targets, blocks, out);
                }
            }
            let gravity = if self.dropped {
                0.04
            } else if matches!(self.entity_type(), 6 | 110) {
                0.05
            } else {
                0.03
            };
            self.v = self.v.map(|x| x * if self.dropped { 0.98 } else { 0.99 });
            if !self.resting {
                self.v[1] -= gravity;
            }
        } else if self.hooked.is_none() {
            return true;
        }
        for packet in players::movement(self.id, self.pos, 0., 0., self.resting) {
            out.push(self.packet(packet))
        }
        true
    }
}
impl Projectiles {
    pub fn count(&self, w: &str) -> usize {
        self.active.iter().filter(|e| e.world == w).count()
    }
    pub fn remove_world(&mut self, world: &str) {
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
            pos: offset(owner.pos, if dropped { 1.3 } else { 1.52 }),
            v,
            stack,
            dropped,
            age: 0,
            resting: false,
            hooked: None,
        };
        let out = body.spawn().into_iter().map(|p| body.packet(p)).collect();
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
        let (speed, angle) = match stack.item {
            Item::Bow if power >= 0.1 => (3. * power.min(1.), pitch),
            Item::FishingRod => {
                if let Some(i) = self.active.iter().position(|e| {
                    e.owner == owner.id && !e.dropped && e.stack.item == Item::FishingRod
                }) {
                    let rod = self.active.swap_remove(i);
                    let mut out = vec![rod.destroy()];
                    if let Some(target) = rod.hooked
                        && rod.world == owner.world
                    {
                        let velocity = std::array::from_fn(|i| {
                            ((owner.pos[i] - rod.pos[i]) * 0.1).clamp(-1., 1.)
                        });
                        out.push(Event::Hit {
                            owner: owner.id,
                            target,
                            damage: 0.,
                            velocity,
                        });
                    }
                    return out;
                }
                (1.2, pitch)
            }
            Item::EnderPearl | Item::Snowball | Item::Egg => (1.5, pitch),
            Item::SplashHealing | Item::SplashSpeed | Item::SplashPoison => (0.5, pitch - 20.),
            _ => return vec![],
        };
        self.create(owner, stack, direction(yaw, angle, speed), false)
    }
    pub fn drop_item(&mut self, owner: &Target, yaw: f32, pitch: f32, stack: Stack) -> Vec<Event> {
        self.create(owner, stack, offset(direction(yaw, pitch, 0.3), 0.1), true)
    }
    pub fn collect(&mut self, id: i32, player: i32) -> Vec<Event> {
        let Some(i) = self.active.iter().position(|e| e.id == id && e.dropped) else {
            return vec![];
        };
        let e = self.active.swap_remove(i);
        let mut b = vec![];
        var(&mut b, id);
        var(&mut b, player);
        var(&mut b, i32::from(e.stack.count));
        vec![e.packet((128, b)), e.destroy()]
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
    pub fn tick(&mut self, targets: &[Target], blocks: &Blocks) -> Vec<Event> {
        if self.active.is_empty() {
            return Vec::new();
        }
        // Bin candidates per world and horizontal chunk. At most three blocks
        // of horizontal flight plus four blocks of splash fit in this halo.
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
                if !e.step(nearby, blocks, &mut out) {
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
        out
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
        }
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
                damage: 6.,
                ..
            }
        )));
        assert!(p.active.is_empty());
    }
    #[test]
    fn rod_retracts_and_drops_survive_disconnect() {
        let mut p = Projectiles::default();
        let a = player(1, 0.);
        let rod = Stack::new(Item::FishingRod, 1);
        p.launch(&a, 0., 0., rod, 1.);
        p.tick(&[a.clone(), player(2, 1.)], &Blocks::default());
        assert!(
            p.launch(&a, 0., 0., rod, 1.)
                .iter()
                .any(|e| matches!(e, Event::Hit { target: 2, .. }))
        );
        p.drop_item(&a, 0., 0., rod);
        p.remove_owner(1);
        assert_eq!(p.active.len(), 1);
        let id = p.active[0].id;
        assert_eq!(p.collect(id, 2).len(), 2);
        assert!(p.collect(id, 2).is_empty());
    }
}
