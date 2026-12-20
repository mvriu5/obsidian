//! Tick-local membership, sorted broad phase and reusable world scratch.
//! No worker receives Player, connections, plugins, or mutable block state.
use super::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub(in crate::arena) struct Spatial {
    groups: BTreeMap<String, Group>,
    ids: HashMap<i32, usize>,
    reduction: i32,
    healthy: u8,
}

#[derive(Default)]
struct Group {
    members: Vec<usize>,
    bodies: Vec<Body>,
    occupants: Vec<[f64; 3]>,
    views: Vec<[i32; 2]>,
    due: bool,
    debug: bool,
}

#[derive(Clone, Copy, Default)]
struct Body {
    id: i32,
    index: usize,
    pos: [f64; 3],
    sneak: bool,
    pending: bool,
    push: bool,
    debug: bool,
    impulse: [f64; 3],
    seen: [Option<usize>; 4],
}

impl Group {
    // Sweep an X slab; Z rejects narrow-phase work before any square roots.
    // The full Y test remains in push_pair for sneaking and vertical overlaps.
    fn solve(&mut self) {
        if self.bodies.len() < 2 {
            return;
        }
        self.bodies
            .sort_unstable_by(|a, b| a.pos[0].total_cmp(&b.pos[0]).then(a.id.cmp(&b.id)));
        for i in 0..self.bodies.len() {
            let a = self.bodies[i];
            if !a.push && !a.debug {
                continue;
            }
            let reach = if a.debug { 16. } else { 1. };
            let first = self.bodies.partition_point(|b| b.pos[0] < a.pos[0] - reach);
            let mut seen = [None; 4];
            let mut n = 0;
            let mut impulse = [0.; 3];
            for b in &self.bodies[first..] {
                let dx = b.pos[0] - a.pos[0];
                if dx > reach {
                    break;
                }
                let dz = b.pos[2] - a.pos[2];
                if b.id == a.id || dz.abs() > reach {
                    continue;
                }
                if a.debug && n < 4 && dx * dx + dz * dz < 256. {
                    seen[n] = Some(b.index);
                    n += 1;
                    if n == 4 && !a.push {
                        break;
                    }
                }
                if a.push && !b.pending && dx.abs() < 1. && dz.abs() < 1. {
                    let delta = physics::push_pair(a.id, a.pos, a.sneak, b.id, b.pos, b.sneak);
                    impulse[0] += delta[0];
                    impulse[2] += delta[2];
                }
            }
            self.bodies[i].seen = seen;
            self.bodies[i].impulse = impulse;
        }
    }
}

impl Spatial {
    // One observation per five-second window. Ramp up more slowly than down.
    pub(in crate::arena) fn observe(&mut self, mspt: f64) {
        if mspt >= 42. {
            self.reduction = (self.reduction + 1).min(10);
            self.healthy = 0;
        } else if mspt < 28. {
            self.healthy += 1;
            if self.healthy >= 3 {
                self.healthy = 0;
                self.reduction = (self.reduction - 1).max(0);
            }
        } else {
            self.healthy = 0
        }
    }
    pub(in crate::arena) fn radius(&self, configured: i32) -> i32 {
        (configured.clamp(2, 12) - self.reduction).max(2)
    }
    pub(super) fn index(&mut self, players: &[Player]) {
        self.ids.clear();
        for group in self.groups.values_mut() {
            group.members.clear();
            group.debug = false;
        }
        for (i, p) in players.iter().enumerate() {
            if p.closed {
                continue;
            }
            self.ids.insert(p.id, i);
            if !self.groups.contains_key(&p.world) {
                self.groups.insert(p.world.clone(), Group::default());
            }
            let g = self.groups.get_mut(&p.world).unwrap();
            g.members.push(i);
            g.debug |= p.hitboxes;
        }
        self.groups.retain(|_, g| !g.members.is_empty());
    }
    pub(super) fn members(&self, w: &str) -> &[usize] {
        self.groups.get(w).map_or(&[], |g| g.members.as_slice())
    }
    pub(super) fn slot(&self, id: i32) -> Option<usize> {
        self.ids.get(&id).copied()
    }
    pub(super) fn dynamics(&mut self, players: &mut [Player], blocks: &mut Blocks, cfg: &Settings) {
        let mut due = 0;
        for (w, g) in &mut self.groups {
            g.due = blocks.due(w) && cfg.world_rules(w).physics;
            due += usize::from(g.due);
        }
        if due == 0 {
            return;
        }
        let limit = (32 / due).max(1);
        let reduction = self.reduction;
        for (w, g) in &mut self.groups {
            if !g.due {
                continue;
            }
            g.occupants.clear();
            g.occupants.extend(
                g.members
                    .iter()
                    .map(|&i| &players[i])
                    .filter(|a| !a.dead && !a.spectating)
                    .map(|a| a.pos),
            );
            let radius = (cfg.world_rules(w).view_distance.clamp(2, 12) - reduction).max(2);
            g.views.clear();
            g.views.extend(g.members.iter().map(|&i| {
                let [x, _, z] = players[i].pos;
                [x, z].map(|v| (v.floor() as i32).div_euclid(16))
            }));
            let changes = blocks.advance_near(w, &g.occupants, limit, &g.views, radius);
            if changes.is_empty() {
                continue;
            }
            for &i in &g.members {
                let a = &mut players[i];
                for &([x, _, z], ref frame) in &changes {
                    if a.chunks.has_column([x.div_euclid(16), z.div_euclid(16)]) {
                        a.emit(frame.clone());
                    }
                }
            }
        }
    }
    pub(super) fn contacts(
        &mut self,
        players: &mut [Player],
        blocks: &Blocks,
        cfg: &Settings,
        now: u64,
    ) {
        let push = (now / 50).is_multiple_of(4);
        let debug = (now / 50).is_multiple_of(5);
        if !push && !debug {
            return;
        }
        let mut tasks = Vec::new();
        for (w, g) in &mut self.groups {
            let lobby = cfg.lobby() && w == "lobby";
            let resolve = push && !lobby && cfg.world_rules(w).player_collision;
            if g.members.len() < 2 || !(resolve || debug && g.debug) {
                continue;
            }
            g.bodies.clear();
            for &i in &g.members {
                let a = &players[i];
                if !a.ready
                    || a.closed
                    || a.dead
                    || a.spectating
                    || a.celebrating
                    || (a.hidden && w == "lobby")
                {
                    continue;
                }
                g.bodies.push(Body {
                    id: a.id,
                    index: i,
                    pos: a.pos,
                    sneak: a.sneak,
                    pending: a.pending,
                    push: resolve && !a.pending && a.ground && !a.physics.recent_impulse(now),
                    debug: debug && a.hitboxes,
                    ..Default::default()
                });
            }
            if g.bodies.len() > 1 {
                tasks.push(g)
            }
        }
        // Avoid scheduling overhead for ordinary duels. With multiple large
        // worlds, run independent collision solves concurrently and join before
        // emitting any authoritative velocities or hitbox packets.
        if tasks.len() > 1
            && tasks.iter().filter(|g| g.bodies.len() >= 64).count() > 1
            && std::thread::available_parallelism().is_ok_and(|n| n.get() > 1)
        {
            let largest = tasks
                .iter()
                .enumerate()
                .max_by_key(|(_, g)| g.bodies.len())
                .unwrap()
                .0;
            tasks.swap(0, largest);
            let (first, rest) = tasks.split_first_mut().unwrap();
            std::thread::scope(|scope| {
                scope.spawn(move || first.solve());
                for group in rest {
                    group.solve()
                }
            });
        } else {
            for group in &mut tasks {
                group.solve()
            }
        }
        for group in tasks {
            for body in &group.bodies {
                for &index in body.seen.iter().flatten() {
                    let b = &players[index];
                    let packets = visuals::hitbox(b.pos, b.sneak);
                    players[body.index].batch(packets);
                }
                let mut v = body.impulse;
                if v == [0.; 3] {
                    continue;
                }
                let a = &mut players[body.index];
                let scale = 0.1 / v[0].hypot(v[2]).max(0.1);
                for axis in [0, 2] {
                    v[axis] *= scale;
                    if now.saturating_sub(a.last_move) < 100 {
                        v[axis] += a.velocity[axis];
                    }
                }
                let clipped = physics::clip_impulse(blocks, &a.world, a.pos, a.sneak, v);
                a.emit(p::velocity(a.id, clipped));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn radius_recovers_gradually() {
        let mut s = Spatial::default();
        for _ in 0..20 {
            s.observe(50.)
        }
        assert_eq!(s.radius(12), 2);
        s.observe(20.);
        s.observe(20.);
        assert_eq!(s.radius(12), 2);
        s.observe(20.);
        assert_eq!(s.radius(12), 3);
        assert_eq!(s.radius(2), 2);
    }
    #[test]
    fn sweep_filters_far_and_vertical_neighbors() {
        let mut g = Group::default();
        for (i, pos) in [
            [-0.1, 64., 0.],
            [0.1, 64., 0.],
            [0., 68., 0.],
            [0., 64., 3.],
            [17., 64., 0.],
        ]
        .into_iter()
        .enumerate()
        {
            g.bodies.push(Body {
                id: i as i32,
                index: i,
                pos,
                push: true,
                debug: true,
                ..Default::default()
            });
        }
        g.solve();
        let a = g.bodies.iter().find(|b| b.id == 0).unwrap();
        assert!((a.impulse[0] + 0.05).abs() < 1e-12);
        assert_eq!(a.impulse[1..], [0., 0.]);
        assert_eq!(a.seen.iter().flatten().count(), 3);
        assert_eq!(g.bodies.last().unwrap().impulse, [0.; 3]);
    }
}
