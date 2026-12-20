use super::*;
use crate::{
    projectiles::{Event as Flight, Target},
    stack::Stack,
};

impl Player {
    fn target(&self) -> Target {
        Target {
            id: self.id,
            pos: self.pos,
            velocity: self.velocity,
            ground: self.ground,
            sneak: self.sneak,
            holding_rod: (0..=1)
                .any(|hand| self.inventory.held(hand).item == crate::stack::Item::FishingRod),
            world: self.world.clone(),
        }
    }
    pub(super) fn drop_stack(&mut self, stack: Stack, rt: &mut Runtime) {
        rt.events.extend(
            rt.projectiles
                .drop_item(&self.target(), self.yaw, self.pitch, stack),
        )
    }
    pub(super) fn launch(&mut self, stack: Stack, power: f64, rt: &mut Runtime, now: u64) {
        let mut source = self.target();
        if now.saturating_sub(self.last_move) > 100 {
            source.velocity = [0.; 3];
        }
        rt.events.extend(
            rt.projectiles
                .launch(&source, self.yaw, self.pitch, stack, power),
        )
    }
    pub(super) fn mitigate(&mut self, damage: f32) {
        let armor = self.inventory.armor().min(20);
        let protection = self.inventory.protection().min(20);
        let net = damage * f32::from(25 - armor) * f32::from(25 - protection) / 625.;
        if armor > 0 {
            self.inventory.wear_armor((damage / 4.).max(1.) as u16);
            self.batch(self.inventory.resync());
        }
        self.take_damage(net);
    }
    pub(super) fn knockout(
        &mut self,
        others: &mut [Player],
        target: i32,
        rt: &mut Runtime,
        fx: &mut Vec<Packet>,
    ) {
        let Some(b) = others.iter_mut().find(|b| b.id == target) else {
            return;
        };
        let flags = rt.plugins.event(4, self.id, target, 0);
        if flags & 8 != 0 {
            self.score += 1;
        }
        let score = format!("{} {} - {} {}", self.name, self.score, b.score, b.name);
        if flags & 4 == 0 {
            b.die(&format!("{} was slain by {}", b.name, self.name));
            self.gain(7);
        }
        if flags & 4 != 0 {
            self.close_workbench(rt);
            self.reset();
            for player in others.iter_mut() {
                if player.world != self.world {
                    continue;
                }
                player.close_workbench(rt);
                player.reset();
                self.batch(player.movement());
            }
        }
        if flags & 8 != 0 {
            println!("{score}");
            fx.push(message(125, &score));
        }
        if flags & 4 != 0 {
            fx.extend(self.movement());
        }
    }
    pub(super) fn land(&mut self, damage: f32, others: &mut [Player]) {
        if damage > 0. {
            // Fall-specific protection contributes three points per level,
            // sharing the same cap as general Protection.
            let protection = self
                .inventory
                .protection()
                .saturating_add(3 * self.inventory.feather_falling())
                .min(20);
            self.environment(damage * f32::from(25 - protection) / 25., others);
        }
    }
    fn environment(&mut self, damage: f32, others: &mut [Player]) {
        if damage <= 0. {
            return;
        }
        self.take_damage(damage);
        let [x, y, z] = self.pos;
        let fx = vec![
            p::hurt(self.id),
            ui::sound(self.pos, ui::Sound::Hurt),
            ui::particles([x, y + 1., z], ui::Effect::Damage),
        ];
        self.batch(fx.clone());
        self.broadcast(others, fx);
        if self.hp <= 0. {
            self.die("You died")
        } else {
            self.emit(self.vitals())
        }
    }
    pub(super) fn correct(&mut self) {
        self.ticket = self.ticket.wrapping_add(1);
        self.pending = true;
        self.diagnostics.corrections += 1;
        self.emit(join::correction(
            self.pos,
            self.ticket,
            self.yaw,
            self.pitch,
        ))
    }
    fn step(&mut self, others: &mut [Player], rt: &mut Runtime, now: u64) {
        if self.closed || !self.ready || self.dead || self.spectating || self.celebrating {
            return;
        }
        self.physics.record(now, self.pos, self.sneak);
        self.check_workbench(rt);
        let lobby = rt.cfg.lobby() && self.world == "lobby";
        if lobby && self.pos[1] < 80. {
            self.teleport(self.home);
            self.broadcast(others, self.movement());
            return;
        }
        if self.pos[1] < -120. && rt.worlds.is_void(&self.world) {
            self.die("Fell into the void");
            return;
        }
        let using = self.using_item();
        let damage = self.item_tick(now, &rt.blocks, others);
        if using != self.using_item() {
            self.broadcast(
                others,
                vec![self.use_flags(), self.inventory.full_equipment(self.id)],
            )
        }
        if !lobby && !practice::points_only(rt.practice.kit(self.id)) {
            self.environment(damage, others);
        }
        if self.dead {
            return;
        }
        if self.fast != self.items.speed() {
            self.fast = self.items.speed();
            self.emit(visuals::speed(self.id, self.sprint, self.fast))
        }
        self.ground = physics::grounded(&rt.blocks, &self.world, self.pos);
        if !self.pending
            && !self.ground
            && self.physics.recover_idle(now, self.last_move, self.latency)
        {
            // A stale client displacement isn't an instruction to keep flying
            // forward. Resolve idle falls vertically within the world border.
            let vertical = self.velocity[1].min(-0.0784);
            let s = self.physics.simulate(
                &rt.blocks,
                &self.world,
                self.pos,
                [0., vertical, 0.],
                [0.; 2],
                false,
                false,
                self.sneak,
            );
            let moved = self.pos != s.pos;
            self.pos = s.pos;
            self.ground = s.ground;
            self.velocity = s.velocity;
            if moved {
                // Allow the client time to resume movement after an absolute
                // correction. Do not send a new teleport on every ACK.
                self.correct();
                if !self.ground {
                    self.emit(p::velocity(self.id, self.velocity));
                }
                self.broadcast(others, self.movement());
            }
            if !lobby && !practice::points_only(rt.practice.kit(self.id)) {
                self.land(s.damage, others);
            }
            if self.dead {
                return;
            }
        }

        let mut drawn = 0;
        let mut separation = [0_f64; 3];
        let resolve = !lobby
            && !self.pending
            && self.ground
            && (now / 50).is_multiple_of(4)
            && !self.physics.recent_impulse(now);
        // Most ticks need neither collision pairs nor debug geometry.
        let debug = self.hitboxes && (now / 50).is_multiple_of(5);
        if !resolve && !debug {
            return;
        }
        for b in others.iter() {
            if !self.sees(b) || !b.sees(self) || !b.ready || b.dead || b.closed {
                continue;
            }
            if debug && drawn < 4 && (self.pos[0] - b.pos[0]).hypot(self.pos[2] - b.pos[2]) < 16. {
                self.batch(visuals::hitbox(b.pos, b.sneak));
                drawn += 1;
            }
            if resolve && !b.pending {
                let push = physics::push(self.pos, b.pos);
                separation[0] += push[0];
                separation[2] += push[2];
            }
        }
        if separation != [0.; 3] {
            let scale = 0.1 / separation[0].hypot(separation[2]).max(0.1);
            for axis in [0, 2] {
                let momentum = if now.saturating_sub(self.last_move) < 100 {
                    self.velocity[axis]
                } else {
                    0.
                };
                separation[axis] = momentum + separation[axis] * scale;
            }
            self.emit(p::velocity(self.id, separation));
        }
    }
    fn projectile_hit(
        &mut self,
        others: &mut [Player],
        target: i32,
        damage: f32,
        v: [f64; 3],
        rt: &mut Runtime,
        now: u64,
    ) {
        let (pvp, _, c) = rt.rules(&self.world);
        if !pvp
            || self.spectating
            || (self.before_match.is_some() && !rt.practice.can_hit(self.id, target))
        {
            return;
        }
        let Some(b) = others.iter_mut().find(|b| {
            b.id == target && b.world == self.world && !b.dead && !b.pending && !b.closed
        }) else {
            return;
        };
        if rt
            .plugins
            .event(15, self.id, target, (damage * 100.) as i32)
            & 1
            != 0
            || rt.plugins.event(3, self.id, target, (damage * 100.) as i32) & 1 != 0
        {
            return;
        }
        if damage <= 0. {
            b.impulse(v, now);
            return;
        }
        let Some((applied, fresh)) = b.immunity.hit_ms(&c, now, damage) else {
            return;
        };
        let before = b.hp;
        b.mitigate(applied);
        practice::hit(rt, self.id, target, before - b.hp);
        let mut fx = vec![b.inventory.full_equipment(target)];
        if fresh {
            let [x, y, z] = b.pos;
            fx.push(p::hurt_from(target, b.pos, b.yaw, [x - v[0], y, z - v[2]]));
            fx.push(ui::sound(b.pos, ui::Sound::ArrowHit));
            fx.push(ui::sound(b.pos, ui::Sound::Hurt));
            fx.push(ui::particles([x, y + 1., z], ui::Effect::Damage));
        }
        if b.hp <= 0. {
            self.knockout(others, target, rt, &mut fx)
        } else {
            b.emit(b.vitals());
            if fresh {
                b.impulse(v, now)
            }
        }
        self.batch(fx.clone());
        self.broadcast(others, fx)
    }
}

fn with_player(players: &mut [Player], id: i32, f: impl FnOnce(&mut Player, &mut [Player])) {
    if let Some(i) = players
        .iter()
        .position(|a| a.id == id && !a.dead && !a.closed)
    {
        players.swap(0, i);
        let (a, others) = players.split_first_mut().unwrap();
        f(a, others);
        players.swap(0, i);
    }
}

pub(super) fn tick(players: &mut [Player], rt: &mut Runtime, now: u64) {
    rt.blocks.next_tick();
    super::containers::tick(players, rt);
    let active: std::collections::BTreeSet<_> = players.iter().map(|a| a.world.as_str()).collect();
    let limit = 32 / active.len().max(1);
    for w in active
        .into_iter()
        .filter(|w| rt.blocks.due(w))
        .map(str::to_owned)
        .collect::<Vec<_>>()
    {
        let occupants: Vec<_> = players
            .iter()
            .filter(|a| a.world == w && !a.dead && !a.spectating)
            .map(|a| a.pos)
            .collect();
        let changes = rt.blocks.advance(&w, &occupants, limit.max(1));
        if changes.is_empty() {
            continue;
        }
        for a in players.iter_mut().filter(|a| a.world == w) {
            for &([x, _, z], ref frame) in &changes {
                if a.chunks.has_column([x.div_euclid(16), z.div_euclid(16)]) {
                    a.emit(frame.clone())
                }
            }
        }
    }
    for i in 0..players.len() {
        players.swap(0, i);
        let (a, others) = players.split_first_mut().unwrap();
        let _cost = profiler::player(a.id);
        a.step(others, rt, now);
        players.swap(0, i);
    }
    if !rt.projectiles.is_empty() {
        let targets: Vec<_> = players
            .iter()
            .filter(|a| {
                a.ready && !a.celebrating && !a.spectating && !a.dead && !a.closed && !a.pending
            })
            .map(Player::target)
            .collect();
        rt.events.extend(rt.projectiles.tick(&targets, &rt.blocks));
    }
    let mut queue = std::mem::take(&mut rt.events)
        .into_iter()
        .collect::<std::collections::VecDeque<_>>();
    while let Some(event) = queue.pop_front() {
        match event {
            Flight::Packet(world, packet) => {
                for a in players.iter_mut().filter(|a| a.world == world) {
                    a.emit(packet.clone())
                }
            }
            Flight::Explosion { owner, world, pos } => with_player(players, owner, |a, others| {
                if a.world != world
                    || a.dead
                    || a.spectating
                    || !rt.rules(&world).0
                    || !rt.practice.fighting(owner)
                {
                    return;
                }
                let fx = vec![
                    ui::particles(pos, ui::Effect::Spark),
                    ui::sound(pos, ui::Sound::Break),
                ];
                a.batch(fx.clone());
                a.broadcast(others, fx);
                if let Some((_, v)) = projectiles::blast(&rt.blocks, &world, pos, a.pos)
                    && rt.plugins.event(15, owner, owner, 0) & 1 == 0
                {
                    a.impulse(v, now);
                }
                let impacts: Vec<_> = others
                    .iter()
                    .filter(|b| b.world == world && !b.spectating && !b.dead)
                    .filter_map(|b| {
                        projectiles::blast(&rt.blocks, &world, pos, b.pos)
                            .map(|(d, v)| (b.id, d, v))
                    })
                    .collect();
                for (id, d, v) in impacts {
                    a.projectile_hit(others, id, d, v, rt, now);
                }
            }),
            Flight::Hit {
                owner,
                target,
                damage,
                velocity,
            } => with_player(players, owner, |a, others| {
                a.projectile_hit(others, target, damage, velocity, rt, now)
            }),
            Flight::Teleport { owner, mut pos } => with_player(players, owner, |a, others| {
                if a.spectating {
                    return;
                }
                if !rt.worlds.is_void(&a.world) {
                    pos[1] = pos[1].max(64.);
                }
                if rt.blocks.collides(&a.world, pos) {
                    pos[1] = pos[1].ceil()
                }
                if rt.worlds.inside(&a.world, pos) && !rt.blocks.collides(&a.world, pos) {
                    a.close_workbench(rt);
                    let fx = vec![
                        ui::particles(a.pos, ui::Effect::Portal),
                        ui::particles(pos, ui::Effect::Portal),
                        ui::sound(pos, ui::Sound::Teleport),
                    ];
                    a.teleport(pos);
                    a.batch(fx.clone());
                    a.broadcast(others, fx);
                    a.broadcast(others, a.movement());
                    a.environment(5., others)
                }
            }),
            Flight::Splash {
                owner,
                target,
                item,
                strength,
            } => {
                if let Some(b) = players.iter_mut().find(|a| !a.dead && a.id == target)
                    && (owner == target || rt.rules(&b.world).0)
                {
                    b.splash(item, now, strength);
                    let [x, y, z] = b.pos;
                    let fx = match item {
                        crate::stack::Item::SplashHealing => ui::Effect::Heal,
                        crate::stack::Item::SplashPoison => ui::Effect::Poison,
                        _ => ui::Effect::Cloud,
                    };
                    b.emit(ui::particles([x, y + 1., z], fx));
                }
            }
            Flight::Pickup { id, player, stack } => with_player(players, player, |a, others| {
                let mut inventory = a.inventory.clone();
                let accepted = stack.count.saturating_sub(inventory.insert(stack).count);
                if accepted > 0 {
                    let events = rt.projectiles.collect(id, player, accepted);
                    if !events.is_empty() {
                        queue.extend(events);
                        a.inventory = inventory;
                        a.batch(a.inventory.resync());
                        a.emit(ui::sound(a.pos, ui::Sound::Pickup));
                        a.broadcast(others, vec![a.inventory.full_equipment(a.id)])
                    }
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Item;
    #[test]
    fn correction_preserves_drop_but_teleport_clears_it() {
        for teleport in [false, true] {
            let (out, _rx) = std::sync::mpsc::sync_channel(256);
            let mut a = Player::new(1, [0; 16], "Test".into(), out, [0., 70., 0.]);
            let blocks = Blocks::default();
            let middle = [0., 66., 0.];
            let first = a
                .physics
                .validate(&blocks, "world", a.pos, middle, 50, false, false, false)
                .unwrap();
            assert_eq!(first.damage, 0.);
            a.pos = middle;
            if teleport {
                a.teleport(middle)
            } else {
                a.correct()
            }
            let last = a
                .physics
                .validate(
                    &blocks,
                    "world",
                    middle,
                    [0., 64., 0.],
                    100,
                    false,
                    false,
                    false,
                )
                .unwrap();
            assert_eq!(last.damage, if teleport { 0. } else { 3. });
        }
    }
    #[test]
    fn feather_falling_applies_to_boots_after_equipping_only() {
        let (out, _rx) = std::sync::mpsc::sync_channel(256);
        let mut a = Player::new(1, [0; 16], "Test".into(), out, [0., 64., 0.]);
        a.inventory.insert(Stack::new(Item::DiamondBoots, 1));
        assert!(a.inventory.enchant("feather_falling", 4));
        a.land(1., &mut []);
        assert_eq!(a.hp, 19.);
        assert!(a.inventory.equip(0));
        a.land(1., &mut []);
        assert!((a.hp - 18.48).abs() < 0.00001);
    }

    #[test]
    fn fall_protection_ignores_base_armor() {
        let (out, _rx) = std::sync::mpsc::sync_channel(256);
        let mut a = Player::new(1, [0; 16], "Test".into(), out, [0., 64., 0.]);
        a.inventory.insert(Stack::new(Item::DiamondBoots, 1));
        assert!(a.inventory.equip(0));
        a.land(1., &mut []);
        assert_eq!(a.hp, 19.);
        a.inventory.insert(Stack::new(Item::DiamondHelmet, 1));
        assert!(a.inventory.enchant("protection", 4));
        assert!(a.inventory.equip(0));
        a.land(1., &mut []);
        assert!((a.hp - 18.16).abs() < 0.00001);
    }
}
