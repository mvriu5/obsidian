#[path = "diagnostics.rs"]
mod diagnostics;
#[path = "environment.rs"]
mod environment;
#[path = "moderation.rs"]
pub(crate) mod moderation;
#[path = "operations.rs"]
mod operations;
#[path = "profiler.rs"]
pub(crate) mod profiler;
#[path = "replays.rs"]
pub(crate) mod replays;
pub fn restart_requested() -> bool {
    operations::RESTART.load(Relaxed)
}
#[path = "backups.rs"]
mod backups;
#[path = "containers.rs"]
mod containers;
#[path = "control.rs"]
mod control;
#[path = "dashboard_actions.rs"]
pub(crate) mod dashboard_actions;
#[path = "dashboard_runtime.rs"]
mod dashboard_runtime;
#[path = "dashboard_state.rs"]
mod dashboard_state;
#[path = "features.rs"]
mod features;
#[path = "hud.rs"]
mod hud;
#[path = "practice.rs"]
pub(crate) mod practice;
#[path = "practice_ui.rs"]
mod practice_ui;
#[path = "ratings.rs"]
mod ratings;
#[path = "social.rs"]
mod social;
#[path = "storage.rs"]
mod storage;
#[path = "watch.rs"]
mod watch;
use crate::ui;
pub use features::startup;
#[path = "items.rs"]
mod items;
#[path = "simulation.rs"]
mod simulation;
use crate::{
    ONLINE, PACKETS, Relaxed, STOP,
    inventory::Inventory,
    join, players as p,
    plugins::Plugins,
    settings::Settings,
    wire::*,
    world::{self, Worlds},
};
use crate::{blocks::Blocks, physics, projectiles, visuals};
use obsidian_combat::HurtResistance;
use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender},
    time::{Duration, Instant},
};

pub enum Event {
    Join {
        id: i32,
        uuid: [u8; 16],
        name: String,
        properties: Vec<p::Property>,
        out: SyncSender<Packet>,
    },
    Input(i32, Packet, Instant),
    Leave(i32),
    Command(String),
}
struct Player {
    staff_access: bool,
    sprint_lock: bool,
    environment: environment::Client,
    watch: watch::Watch,
    hud: hud::Hud,
    panel: practice_ui::Panel,
    social: social::Settings,
    report: Option<practice_ui::Report>,
    spectating: bool,
    hidden: bool,
    verified: bool,
    before_match: Option<Box<Player>>,
    celebrating: bool,
    admin: bool,
    local_owner: bool,
    debug: bool,
    hitboxes: bool,
    sneak: bool,
    physics: physics::Motion,
    items: items::State,
    properties: Vec<p::Property>,
    chunks: world::Stream,
    diagnostics: features::Diagnostics,
    dead: bool,
    xp: i32,
    container: Option<containers::Window>,
    step_distance: f64,
    trade: Option<(i32, u64)>,
    menu: usize,
    menu_frames: Vec<Packet>,
    npc: bool,
    last_chat: Option<u64>,
    fast: bool,
    id: i32,
    uuid: [u8; 16],
    name: String,
    out: SyncSender<Packet>,
    pos: [f64; 3],
    original_home: [f64; 3],
    home: [f64; 3],
    velocity: [f64; 3],
    yaw: f32,
    pitch: f32,
    ground: bool,
    sprint: bool,
    forward: bool,
    inventory: Inventory,
    hp: f32,
    immunity: HurtResistance,
    ticket: i32,
    pending: bool,
    ready: bool,
    closed: bool,
    score: u32,
    last_move: u64,
    world: String,
    ping: Option<u64>,
    latency: u64,
}
fn message(kind: i32, s: &str) -> Packet {
    let mut b = vec![8];
    b.extend((s.len() as u16).to_be_bytes());
    b.extend(s.as_bytes());
    if kind == 125 {
        b.push(1)
    }
    (kind, b)
}
impl Player {
    fn key(&self) -> String {
        let key = u128::from_be_bytes(self.uuid);
        if self.verified {
            format!("online-{key:032x}")
        } else {
            format!("local-{key:032x}-{}", self.name.to_ascii_lowercase())
        }
    }
    fn sees(&self, other: &Player) -> bool {
        self.world == other.world && !other.spectating && !(self.hidden && self.world == "lobby")
    }
    fn new(id: i32, uuid: [u8; 16], name: String, out: SyncSender<Packet>, home: [f64; 3]) -> Self {
        Self {
            before_match: None,
            celebrating: false,
            report: None,
            social: Default::default(),
            watch: Default::default(),
            hud: Default::default(),
            panel: Default::default(),
            spectating: false,
            hidden: false,
            verified: false,
            staff_access: false,
            sprint_lock: false,
            environment: Default::default(),
            admin: false,
            local_owner: false,
            debug: false,
            hitboxes: false,
            sneak: false,
            physics: Default::default(),
            items: Default::default(),
            properties: vec![],
            chunks: Default::default(),
            diagnostics: Default::default(),
            dead: false,
            xp: 0,
            container: None,
            step_distance: 0.,
            trade: None,
            menu: 0,
            menu_frames: Vec::new(),
            npc: false,
            last_chat: None,
            fast: false,
            id,
            uuid,
            name,
            out,
            pos: home,
            original_home: home,
            home,
            velocity: [0.; 3],
            yaw: 0.,
            pitch: 0.,
            ground: true,
            sprint: false,
            forward: false,
            inventory: Inventory::default(),
            hp: 20.,
            immunity: HurtResistance::default(),
            ticket: 1,
            pending: true,
            ready: false,
            closed: false,
            score: 0,
            last_move: 0,
            world: "world".into(),
            ping: None,
            latency: 0,
        }
    }

    fn chat(&mut self, txt: &str) {
        self.emit(ui::notice(txt))
    }
    fn impulse(&mut self, v: [f64; 3], now: u64) {
        replays::impulse(&self.world, self.id, v);
        self.watch.impulse(v, now);
        self.physics.impulse(v, now);
        self.emit(p::velocity(self.id, v))
    }

    fn emit(&mut self, packet: Packet) {
        replays::observe(self.id, &self.world, &packet);
        profiler::outbound(self.id, packet.0, packet.1.len());
        if self.out.try_send(packet).is_err() {
            self.closed = true
        } else {
            crate::network::queued(self.id);
        }
    }
    fn batch(&mut self, packets: Vec<Packet>) {
        for packet in packets {
            self.emit(packet)
        }
    }
    fn show(&self) -> Vec<Packet> {
        let mut frames = p::spawn_with(self.id, self.uuid, &self.name, self.pos, &self.properties);
        frames.push(self.inventory.full_equipment(self.id));
        frames.push(visuals::pose(self.id, self.sneak, self.sprint));
        frames.extend(self.movement());
        frames
    }
    fn movement(&self) -> Vec<Packet> {
        p::movement(self.id, self.pos, self.yaw, self.pitch, self.ground)
    }
    fn teleport(&mut self, pos: [f64; 3]) {
        self.teleport_facing(pos, 0., 0.)
    }
    fn teleport_facing(&mut self, pos: [f64; 3], yaw: f32, pitch: f32) {
        self.cancel_use();
        self.sprint_lock = false;
        self.environment = Default::default();
        self.forward = false;
        self.step_distance = 0.;
        self.trade = None;
        self.ticket += 1;
        self.pending = true;
        self.watch.reset_motion();
        self.physics = Default::default();
        self.pos = pos;
        self.velocity = [0.; 3];
        self.sprint = false;
        self.ground = world::ground(pos);
        self.yaw = yaw;
        self.pitch = pitch;
        self.emit(join::correction(self.pos, self.ticket, yaw, pitch));
    }
    fn reset(&mut self) {
        self.dead = false;
        self.hp = 20.;
        self.clear_items();
        self.immunity = HurtResistance::default();
        self.teleport(self.home);
        self.emit(self.vitals());
    }
    fn broadcast(&self, others: &mut [Player], packets: Vec<Packet>) {
        for b in others.iter_mut().filter(|b| b.sees(self)) {
            for packet in &packets {
                b.emit(packet.clone());
            }
        }
    }
    fn attack(&mut self, others: &mut [Player], target: i32, now: u64, rt: &mut Runtime) {
        if features::npc_click(self, target, rt) {
            return;
        }

        let mut strike = diagnostics::Attempt::new(self, target, now);
        let (pvp, reach, c) = rt.rules(&self.world);
        if (self.before_match.is_some() && !rt.practice.can_hit(self.id, target))
            || !pvp
            || !self.ready
            || self.pending
            || self.container.is_some()
            || self.inventory.is_open()
            || self.menu != 0
        {
            strike.result("PvP gesperrt oder beschäftigt");
            if self.debug {
                self.chat("Miss | PvP disabled, busy or waiting for teleport");
            }
            return;
        }
        if self.blocking() {
            self.cancel_use();
        }
        let Some(b) = others.iter_mut().find(|b| {
            b.id == target
                && self.sees(b)
                && b.sees(self)
                && b.ready
                && !b.pending
                && !b.dead
                && !b.closed
        }) else {
            return;
        };
        strike.target(b, reach);
        if !rt.cfg.world_rules(&self.world).damage
            || [self.pos, b.pos]
                .iter()
                .any(|pos| rt.cfg.protected(&self.world, pos.map(|x| x.floor() as i32)))
        {
            strike.result("Geschützte Region");
            return;
        }
        practice::attempt(rt, self.id, false);
        let (distance, rewind) = match b.physics.hit(
            &rt.blocks,
            &self.world,
            b.pos,
            b.sneak,
            self.pos,
            self.yaw,
            self.pitch,
            self.sneak,
            reach,
            now,
            crate::network::latency(self.id, self.latency),
        ) {
            Ok(hit) => hit,
            Err(reason) => {
                strike.result(&reason.to_string());
                if matches!(reason, physics::Miss::Reach | physics::Miss::Aim) {
                    let gap = (self.pos[0] - b.pos[0]).hypot(self.pos[2] - b.pos[2]);
                    self.watch.hit(
                        (gap - 0.43).max(0.),
                        reach,
                        !matches!(reason, physics::Miss::Aim),
                        now,
                        self.latency,
                    );
                }
                if self.debug {
                    self.chat(&format!(
                        "Miss | {reason} | max {reach:.2} | ping {} ms",
                        self.latency
                    ));
                }
                return;
            }
        };
        self.watch.hit(distance, reach, true, now, self.latency);
        let dx = b.pos[0] - self.pos[0];
        let dz = b.pos[2] - self.pos[2];
        let crit = physics::can_crit(&rt.blocks, &self.world, self.pos, self.sneak)
            && !self.ground
            && self.velocity[1] < 0.
            && now.saturating_sub(self.last_move) < 150;
        let weapon = self.inventory.held(0);
        self.watch
            .contact(target, self.yaw, self.pitch, now, self.latency);
        let kit = rt.practice.kit(self.id);
        let point_mode = practice::points_only(kit);
        let mut raw = if point_mode {
            1.
        } else {
            c.damage(self.inventory.weapon(), crit, weapon.sharpness)
        };
        let blocked = b.blocking();
        strike.ray(distance, rewind, blocked);
        if blocked {
            raw = obsidian_combat::block_damage(raw)
        }
        if rt.plugins.event(3, self.id, target, (raw * 100.) as i32) & 1 != 0 {
            strike.result("Plugin");
            if self.debug {
                self.chat("Hit blocked | plugin veto");
            }
            return;
        }
        let Some((applied, fresh)) = b.immunity.hit_ms(&c, now, raw) else {
            strike.result("Trefferpause");
            if self.debug {
                self.chat("Hit blocked | hurt resistance");
            }
            return;
        };
        let before = b.hp;
        let shield_broke = blocked && b.damage_shield(applied);
        if !point_mode {
            b.mitigate(applied);
            b.items.ignite(now, weapon.fire_aspect);
        }
        strike.accepted(before - b.hp, fresh);
        let total = practice::hit(rt, self.id, target, before - b.hp);
        if kit == Some(obsidian_practice::Kit::Boxing) {
            let label = format!("{} • {total}/100", self.name);
            self.emit(ui::actionbar(&label));
            b.emit(ui::actionbar(&label));
            if total >= 100 {
                b.die("Boxing");
            }
        }
        let mut broken = false;
        if !point_mode && (weapon.item.is_sword() || weapon.item.is_pickaxe()) {
            self.inventory.damage(0, 1);
            broken = self.inventory.held(0).is_empty();
            self.batch(self.inventory.resync());
        }
        if self.debug {
            self.chat(&format!(
                "Hit {} | ping {} ms | {:.2} HP | damage {:.2} | reach {distance:.2} | rewind {rewind} ms | sprint {} | crit {}",
                b.name,self.latency,
                b.hp,
                before-b.hp,
                self.sprint,
                crit
            ));
        }
        let gear = b.inventory.full_equipment(b.id);

        let mut fx = vec![gear, self.inventory.full_equipment(self.id)];
        if shield_broke {
            fx.push(ui::sound(b.pos, ui::Sound::ShieldBreak));
        }
        if broken {
            fx.push(ui::sound(self.pos, ui::Sound::Break));
        }
        if fresh {
            fx.push(p::hurt_from(target, b.pos, b.yaw, self.pos));
            fx.push(if blocked {
                ui::sound(b.pos, ui::Sound::Block)
            } else if self.sprint && !crit {
                ui::sound(b.pos, ui::Sound::Knockback)
            } else {
                ui::hit_sound(b.pos, crit)
            });
            let [x, y, z] = b.pos;
            if weapon.sharpness > 0 {
                fx.push(ui::particles([x, y + 1., z], ui::Effect::Spark));
            }
            if (self.sprint || weapon.knockback > 0)
                && !self.dead
                && now.saturating_sub(self.last_move) <= 100
            {
                let mut slow = self.velocity;
                slow[0] *= c.attacker_slowdown;
                slow[2] *= c.attacker_slowdown;
                if slow[0].hypot(slow[2]) > 0.001 && c.attacker_slowdown < 1. {
                    self.velocity = slow;
                    self.impulse(slow, now);
                }
            }
        }
        if crit && fresh {
            fx.push(ui::crit_particles(b.pos));
            fx.push(p::animation(target, 4))
        }
        if b.hp <= 0. {
            b.trade = Some((self.id, now));
            self.knockout(others, target, rt, &mut fx);
        } else {
            b.emit(b.vitals());
            if fresh {
                let previous = if now.saturating_sub(b.last_move) <= 100 {
                    b.velocity
                } else {
                    [0.; 3]
                };
                let angle = f64::from(self.yaw).to_radians();
                let facing = [-angle.sin(), angle.cos()];
                let direction = if dx.hypot(dz) < 1e-8 {
                    facing
                } else {
                    [dx, dz]
                };
                let v = c.for_target(b.ground).directed_knockback(
                    previous,
                    direction,
                    facing,
                    self.sprint,
                    weapon.knockback,
                );
                let v = physics::clip_impulse(&rt.blocks, &b.world, b.pos, b.sneak, v);
                if self.debug {
                    self.chat(&format!(
                        "Knockback | X {:.3} Y {:.3} Z {:.3}",
                        v[0], v[1], v[2]
                    ));
                }
                strike.impulse(v);
                b.impulse(v, now);
            }
        }
        if fresh && self.sprint && c.sprint_reset {
            self.sprint_lock = self.forward;
            self.sprint = false;
            self.emit(visuals::speed(self.id, false, self.items.speed()));
            self.broadcast(others, vec![visuals::pose(self.id, self.sneak, false)]);
        }
        self.batch(fx.clone());
        self.broadcast(others, fx)
    }
    fn input(
        &mut self,
        others: &mut [Player],
        (kind, body): Packet,
        now: u64,
        rt: &mut Runtime,
    ) -> io::Result<()> {
        self.diagnostics.packet(kind, body.len());
        // Allow one reciprocal strike received in the lethal hit's 50 ms window.
        // No post-death movement, weapon changes or third-party attacks.
        if self.dead && kind == 1 {
            let mut r = body.as_slice();
            let target = int(&mut r)?;
            if r.is_empty() && obsidian_combat::trade_allowed(self.trade.take(), target, now) {
                self.attack(others, target, now, rt);
            }
            return Ok(());
        }
        if matches!(kind, 41 | 66 | 67)
            && (self.dead
                || self.pending
                || !self.ready
                || self.menu != 0
                || self.container.is_some())
        {
            if self.refuse_action(kind, &body) {
                // The lobby shows menu items instead of the personal hotbar.
                practice_ui::resync(self, rt);
            }
            return Ok(());
        }
        if self.special_input(others, kind, &body, now, rt)?
            || self.container_input(others, kind, &body, rt)?
            || self.item_input(others, kind, &body, now, rt)?
        {
            if rt.cfg.lobby() && self.world == "lobby" && matches!(kind, 18 | 19 | 41 | 66 | 67) {
                practice_ui::refresh(self, rt);
            }
            return Ok(());
        }
        let mut r = body.as_slice();
        match kind {
            0 => {
                let ack = join::confirmation(&mut r)?;
                if self.pending && ack.ticket == self.ticket {
                    // Teleports are absolute. Keep the authoritative target on the server.
                    if !ack.matches(self.pos) {
                        self.correct();
                        return Ok(());
                    }
                    self.yaw = ack.yaw;
                    self.pitch = ack.pitch;
                    self.pending = false;
                    self.broadcast(others, self.movement());
                }
            }
            44 => self.ready = true,
            1 => {
                let target = int(&mut r)?;
                if !r.is_empty() {
                    return Err(invalid());
                }
                self.attack(others, target, now, rt)
            }
            28 => {
                let t = u64::from_be_bytes(bytes(&mut r)?);
                if self.ping != Some(t) {
                    return Err(invalid());
                }
                self.ping = None;
                self.latency = now.saturating_sub(t);
                crate::network::ping(self.id, self.latency);
            }
            42 => {
                if int(&mut r)? == self.id {
                    let previous = self.sprint;
                    match int(&mut r)? {
                        1 => {
                            self.sprint = self.items.can_sprint()
                                && !self.sneak
                                && !self.sprint_lock
                                && !self.blocking()
                        }
                        2 => self.sprint = false,
                        _ => (),
                    }
                    if previous == self.sprint {
                        return Ok(());
                    }
                    self.broadcast(
                        others,
                        vec![visuals::pose(self.id, self.sneak, self.sprint)],
                    );
                    self.emit(visuals::speed(self.id, self.sprint, self.items.speed()));
                }
            }
            43 => {
                let [flags] = bytes(&mut r)?;
                let sneak = flags & 32 != 0;
                // A backwards tap or releasing forward ends the previous sprint.
                // Re-arm only on a fresh forward input with sprint held.
                let (forward, sprinting) = obsidian_combat::sprint_input(
                    flags,
                    self.forward,
                    self.sprint,
                    self.items.can_sprint() && !self.blocking(),
                );
                self.forward = forward;
                if !forward {
                    self.sprint_lock = false;
                }
                if sprinting != self.sprint {
                    self.sprint = sprinting;
                    self.emit(visuals::speed(self.id, self.sprint, self.items.speed()));
                    if sneak == self.sneak {
                        self.broadcast(others, vec![visuals::pose(self.id, sneak, self.sprint)]);
                    }
                }
                if sneak == self.sneak {
                    return Ok(());
                }
                self.sneak = sneak;
                self.broadcast(
                    others,
                    vec![visuals::pose(self.id, self.sneak, self.sprint)],
                );
            }
            46 => {
                // ServerboundPunchPacket is a unit packet in Java 26.4.1.
                if !r.is_empty() {
                    return Err(invalid());
                }
                practice::attempt(rt, self.id, true);
                self.broadcast(others, vec![p::animation(self.id, 0)])
            }
            30..=33 if !self.pending => {
                let old = self.pos;
                if kind <= 31 {
                    let mut next = [0.; 3];
                    for n in &mut next {
                        *n = f64::from_be_bytes(bytes(&mut r)?);
                        if !n.is_finite() {
                            return Err(invalid());
                        }
                    }
                    self.watch.slow(self.using_item());
                    self.watch.context(
                        self.items.speed(),
                        physics::special_motion(&rt.blocks, &self.world, self.pos, self.sneak),
                    );
                    self.watch
                        .movement(self.pos, next, self.ground, now, self.latency);
                    // Rejected destinations must not consume a landing.
                    if rt.worlds.is_void(&self.world) && next[1] < -120. && self.pos[1] < -115. {
                        self.die("Fell into the void");
                        return Ok(());
                    }
                    if (self.before_match.is_some()
                        && !rt.practice.fighting(self.id)
                        && next != self.pos)
                        || rt.practice.map(self.id).is_some_and(|index| {
                            !obsidian_practice::maps::interior(
                                index,
                                next[0].floor() as i32,
                                next[2].floor() as i32,
                            )
                        })
                        || !rt.worlds.inside(&self.world, next)
                        || rt.plugins.event(12, self.id, 0, (next[1] * 100.) as i32) & 1 != 0
                    {
                        self.correct();
                        return Ok(());
                    }
                    let step = self.physics.validate(
                        &rt.blocks,
                        &self.world,
                        self.pos,
                        next,
                        now,
                        self.sprint,
                        self.sneak,
                        self.items.speed(),
                    );
                    let Some(step) = step else {
                        self.correct();
                        return Ok(());
                    };
                    if rt.cfg.world_rules(&self.world).hunger {
                        self.items.travel(step.velocity, self.sprint, self.ground);
                    }
                    self.velocity = step.velocity;
                    self.ground = step.ground;
                    if step.pos != self.pos && practice_ui::editing(self) {
                        practice_ui::moved(self, rt);
                    }
                    self.pos = step.pos;
                    self.last_move = now;
                    self.physics.record(now, self.pos, self.sneak);

                    if rt.cfg.lobby() && self.world == "lobby" {
                        if self.pos[1] < 80. {
                            self.teleport(self.home);
                            self.broadcast(others, self.movement());
                            return Ok(());
                        }
                    } else {
                        if rt.cfg.world_rules(&self.world).damage
                            && rt.cfg.world_rules(&self.world).fall_damage
                            && !practice::points_only(rt.practice.kit(self.id))
                        {
                            self.land(step.damage, others);
                        }
                    }
                }
                if kind == 31 || kind == 32 {
                    self.yaw = f32::from_be_bytes(bytes(&mut r)?);
                    self.pitch = f32::from_be_bytes(bytes(&mut r)?);
                    if !self.yaw.is_finite() || !self.pitch.is_finite() {
                        return Err(invalid());
                    }
                }
                let _flags = bytes::<1>(&mut r)?;
                self.ground = physics::grounded(&rt.blocks, &self.world, self.pos);
                if self.ground && !self.sneak {
                    self.step_distance += (self.pos[0] - old[0]).hypot(self.pos[2] - old[2]);
                    if self.step_distance >= 1.65 {
                        self.step_distance %= 1.65;
                        let [x, y, z] = self.pos;
                        let surface = rt.blocks.material(
                            &self.world,
                            [
                                x.floor() as i32,
                                (y - 0.01).floor() as i32,
                                z.floor() as i32,
                            ],
                        );
                        self.broadcast(others, vec![ui::sound(self.pos, ui::step(surface))]);
                    }
                }
                self.move_observers(others, old, rt.clock)
            }
            _ => return Ok(()),
        }
        if !r.is_empty() && !matches!(kind, 18 | 41 | 42) {
            return Err(invalid());
        }
        Ok(())
    }
}

impl Runtime {
    fn rules(&self, world: &str) -> (bool, f64, obsidian_combat::Config) {
        let (pvp, reach, c) = self.cfg.rules(world);
        let (r, v) = self.overrides.unwrap_or((reach, *c));
        (pvp, r, v)
    }
}
struct Runtime {
    occupied: std::collections::BTreeSet<String>,
    backup: backups::Worker,
    clock: u64,
    spatial: simulation::Spatial,
    permissions: control::Permissions,
    moderation: moderation::Moderation,
    replays: replays::Replays,
    ratings: Option<ratings::Ratings>,
    finishes: std::collections::BTreeMap<usize, practice::Finale>,
    matches: std::collections::BTreeMap<usize, practice::Round>,
    chunk_cache: world::ColumnCache,
    practice: obsidian_practice::Practice,
    practice_time: u64,
    containers: containers::Store,
    access: storage::Access,
    spawns: std::collections::BTreeMap<String, [f64; 3]>,
    writer: storage::Writer,
    blocks: Blocks,
    projectiles: projectiles::Projectiles,
    events: Vec<projectiles::Event>,
    overrides: Option<(f64, obsidian_combat::Config)>,
    cfg: Settings,
    plugins: Plugins,
    worlds: Worlds,
}
fn arrive(a: &mut Player, others: &mut [Player]) {
    for b in others {
        if a.world != b.world {
            continue;
        }
        if b.sees(a) {
            b.batch(a.show());
        }
        if a.sees(b) {
            a.batch(b.show());
        }
    }
}
fn depart(a: &mut Player, others: &mut [Player]) {
    for b in others {
        if a.world != b.world {
            continue;
        }
        b.batch(p::remove(a.id, a.uuid));
        a.batch(p::remove(b.id, b.uuid));
    }
}
fn add(
    players: &mut Vec<Player>,
    rt: &mut Runtime,
    id: i32,
    uuid: [u8; 16],
    name: String,
    out: SyncSender<Packet>,
    properties: Vec<p::Property>,
) {
    let n = &rt.cfg.network;
    let count = players.len();
    if let Some(reason) = rt.moderation.ban(&name, uuid, storage::verified(&rt.cfg)) {
        let _ = out.try_send(message(33, &reason));
        return;
    }
    if !rt.access.allowed(&name) {
        let _ = out.try_send(message(33, "Access denied"));
        return;
    }
    if count >= n.max_players
        || players
            .iter()
            .any(|a| a.uuid == uuid || a.name.eq_ignore_ascii_case(&name))
    {
        let _ = out.try_send(message(33, "Full server or duplicate profile"));
        return;
    }
    let flags = rt.plugins.event(1, id, 0, count as i32);
    if flags & 1 != 0 {
        let _ = out.try_send(message(33, "Join denied by plugin"));
        return;
    }
    let home = (0..64)
        .map(|i| {
            [
                8. + f64::from(i / 8) * 0.8,
                64.,
                6.75 + f64::from(i % 2) * 2.5 + f64::from((i % 8) / 2) * 0.8,
            ]
        })
        .find(|pos| !players.iter().any(|a| a.home == *pos))
        .unwrap_or([8., 64., 8.]);
    let mut a = Player::new(id, uuid, name, out, rt.spawn_point("world", home));
    a.original_home = home;
    a.verified = storage::verified(&rt.cfg);
    if rt.cfg.lobby() {
        a.world = "lobby".into();
        a.home = obsidian_practice::lobby::SPAWN;
        a.pitch = -18.;
        a.pos = a.home;
    }
    let restored = match storage::load_player(&mut a, rt) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("Cannot load player {}: {e}", a.name);
            a.emit(message(
                33,
                "Player data unavailable. Contact the server operator.",
            ));
            rt.plugins.event(2, id, 0, 0);
            return;
        }
    };
    if rt.cfg.practice.enabled {
        social::load(&mut a);
    }
    a.properties = properties;
    a.local_owner = count == 0;
    a.admin = control::admin(&rt.cfg, &a.name, a.local_owner);
    a.staff_access = a.admin || rt.permissions.allows(&a.name, "staff");
    a.apply_world_rules(rt.cfg.world_rules(&a.world));

    if flags & 2 != 0 && !restored {
        a.inventory.sword()
    }
    a.batch(storage::join_packets(&a, n.max_players, n.online_mode));
    a.emit(p::info_with(uuid, &a.name, &a.properties));
    if restored {
        a.close_workbench(rt);
        a.batch(a.inventory.resume_packets());
        a.emit(a.vitals());
        a.gain(0);
    } else {
        a.batch(a.inventory.sync());
        if rt.cfg.lobby() {
            a.emit(a.vitals());
        }
    }
    a.emit(ui::tab("§d§lOBSIDIAN", "§7Java §f26.4.1"));
    if rt.cfg.lobby() {
        a.batch(ui::title("§d§lAstral Court", "§fObsidian §8• §bPractice"));
    }
    if rt.cfg.practice.enabled {
        a.chat("§bPractice §8· §f/duel <Name> §8· §f/profile §8· §f/friends");
    }
    a.emit(ui::border(rt.worlds.radius(&a.world)));

    a.batch(rt.projectiles.visible(&a.world));
    a.emit(crate::commands::tree(
        a.admin,
        &rt.commands(a.admin),
        rt.permissions.nodes(&a.name),
    ));
    a.emit(visuals::speed(a.id, false, false));
    practice_ui::refresh(&mut a, rt);
    arrive(&mut a, players);
    crate::console::log("JOIN", &format!("+ {}", a.name));
    crate::network::joined(a.id);
    players.push(a)
}

#[derive(Default)]
struct Metrics {
    ticks: u64,
    busy: Duration,
    tps: f64,
    mspt: f64,
    peak: f64,
    window_peak: f64,
    queue_ms: f64,
    tick_late_ms: f64,
}
fn command(cmd: &str, players: &mut [Player], rt: &mut Runtime, m: &Metrics) {
    let cmd = cmd.trim().trim_start_matches('/');
    let cmd = cmd.strip_prefix("obsidian ").unwrap_or(cmd);
    let args = cmd.split_whitespace().collect::<Vec<_>>();
    match args.as_slice() {
        [
            "clone" | "schematic" | "save" | "ban" | "unban" | "whitelist" | "spawn" | "template"
            | "reset" | "import" | "export",
            ..,
        ] => match storage::manage(&args, players, rt) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("Rejected: {e}"),
        },
        ["season", "next"] if rt.cfg.practice.enabled => {
            if rt.matches.is_empty()
                && rt.finishes.is_empty()
                && !players.iter().any(|a| rt.practice.queued(a.id))
            {
                if let Some(db) = rt.ratings.as_mut() {
                    match db.rotate() {
                        Ok(msg) => println!("{msg}"),
                        Err(e) => eprintln!("{e}"),
                    }
                }
            } else {
                println!("Finish all matches and queues first.");
            }
        }
        ["backup"] => println!("{:?}", rt.request_backup(players)),
        ["performance"] => crate::console::log("PERF", &m.report()),
        ["plugins"] => println!("{:?}", rt.plugin_names()),
        ["version"] => println!("Obsidian {}", env!("CARGO_PKG_VERSION")),
        ["list"] => {
            println!("players={}", players.len());
            for a in players {
                println!(
                    "{} world={} health={} ping={}ms",
                    a.name, a.world, a.hp, a.latency
                )
            }
        }
        ["stats"] => crate::console::log(
            "STATS",
            &format!(
                "players={} packets={} tps={:.2} mspt={:.3}",
                players.len(),
                PACKETS.load(Relaxed),
                m.tps,
                m.mspt
            ),
        ),
        ["rollback"] => println!("{:?}", control::rollback(players, rt)),
        ["reload"] => {
            let result = control::reload(players, rt);
            match result {
                Ok(()) => crate::console::log("READY", "Reloaded combat and plugins"),
                Err(e) => eprintln!("Reload rejected: {e}"),
            }
        }
        ["worlds"] => println!("{}", rt.worlds.names().collect::<Vec<_>>().join(" ")),
        ["create", name, ..] if storage::managed(&rt.cfg, name) => {
            println!("World reserved by Practice")
        }
        ["create", name, "void"] => {
            let ok = rt.worlds.create(name);
            if ok {
                rt.worlds.set_void(name, true);
                rt.blocks.set_void(name, true)
            }
            println!("created={ok}")
        }
        ["create", name] => println!("created={}", rt.worlds.create(name)),
        ["remove" | "border", name, ..]
            if storage::managed(&rt.cfg, name)
                || players
                    .iter()
                    .any(|a| a.before_match.as_ref().is_some_and(|p| p.world == *name)) =>
        {
            println!("World reserved by Practice")
        }
        ["move", name, dest]
            if storage::reserved(&rt.cfg, dest)
                || players
                    .iter()
                    .any(|a| a.name.eq_ignore_ascii_case(name) && a.before_match.is_some()) =>
        {
            println!("Practice arena is private")
        }
        ["remove", name] => println!(
            "removed={}",
            !rt.cfg.instances.contains_key(*name)
                && !players.iter().any(|a| a.world == *name)
                && rt.worlds.remove(name)
                && {
                    rt.blocks.remove(name);
                    rt.containers.remove(name);
                    rt.spawns.remove(*name);

                    rt.projectiles.remove_world(name);
                    true
                }
        ),
        ["border", name, r] => {
            let radius = r.parse::<f64>().unwrap_or_default();
            let clear = players
                .iter()
                .filter(|a| a.world == *name)
                .all(|a| a.pos[0].abs().max(a.pos[2].abs()) + 0.3 <= radius);
            let changed = clear && rt.worlds.set_border(name, radius);
            if changed {
                for a in players.iter_mut().filter(|a| a.world == *name) {
                    a.emit(ui::border(radius));
                }
            }
            println!("border_changed={changed}")
        }
        ["move", name, dest] if rt.worlds.contains(dest) => {
            if let Some(i) = players
                .iter()
                .position(|a| a.name.eq_ignore_ascii_case(name))
            {
                players.swap(0, i);
                let (a, rest) = players.split_first_mut().unwrap();
                a.close_workbench(rt);
                rt.blocks.cancel(a.id);
                practice_ui::clear(a);
                hud::clear(a);
                depart(a, rest);
                a.emit(rt.projectiles.hide(&a.world));
                rt.events.extend(rt.projectiles.remove_owner(a.id));
                a.world = dest.to_string();
                a.clear_ui();
                a.home = rt.spawn_point(dest, a.original_home);
                a.reset();
                a.emit(ui::border(rt.worlds.radius(&a.world)));

                a.batch(rt.projectiles.visible(&a.world));
                practice_ui::refresh(a, rt);
                arrive(a, rest);
                println!("Moved {name} to {dest}")
            } else {
                println!("Unknown player")
            }
        }
        ["kick", name] => {
            if let Some(a) = players
                .iter_mut()
                .find(|a| a.name.eq_ignore_ascii_case(name))
            {
                a.emit(message(33, "Disconnected by console"));
                a.closed = true
            }
        }
        ["give" | "enchant", name, ..] => control::console_item(rt, players, name, &args),
        ["sword", name] => {
            if let Some(i) = players
                .iter()
                .position(|a| a.name.eq_ignore_ascii_case(name))
            {
                players.swap(0, i);
                let (a, rest) = players.split_first_mut().unwrap();
                a.inventory.sword();
                a.batch(a.inventory.sync());
                a.broadcast(rest, vec![a.inventory.equipment(a.id)])
            }
        }
        _ => crate::console::help(),
    }
}

pub fn run(rx: Receiver<Event>, cfg: Settings, plugins: Plugins) {
    world::set_view(cfg.view_distance);
    let mut rt = Runtime {
        occupied: Default::default(),
        backup: Default::default(),
        clock: 0,
        spatial: Default::default(),
        permissions: match control::Permissions::load() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Permissions: {e}");
                return;
            }
        },
        moderation: match moderation::Moderation::open() {
            Ok(m) => m,
            Err(e) => {
                eprintln!("Moderation: {e}");
                return;
            }
        },
        replays: Default::default(),
        ratings: None,
        finishes: Default::default(),
        matches: Default::default(),
        chunk_cache: Default::default(),
        practice: Default::default(),
        practice_time: 0,
        containers: Default::default(),
        access: match storage::Access::load() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("Access: {e}");
                return;
            }
        },
        spawns: Default::default(),
        writer: Default::default(),
        cfg,
        plugins,
        worlds: Worlds::default(),
        blocks: Default::default(),
        projectiles: Default::default(),
        events: vec![],
        overrides: Default::default(),
    };
    let mut players = Vec::<Player>::new();
    rt.cfg
        .populate(&mut rt.worlds)
        .expect("validated world configuration");
    for w in rt.worlds.names() {
        rt.blocks.set_void(w, rt.worlds.is_void(w));
    }
    rt.blocks.set_regions(rt.cfg.region_rules());
    if let Err(e) = rt.restore() {
        eprintln!("World load failed: {e}");
        return;
    }
    rt.restore_empty_worlds(&players, true);
    if let Err(e) = practice::setup(&mut rt) {
        eprintln!("Practice: {e}");
        return;
    }
    let start = Instant::now();
    let mut save_at = start + Duration::from_secs(15);
    let mut next = start;
    let mut stats = start;
    let mut dashboard = dashboard_runtime::Admin::open(rt.cfg.network.dashboard_port);
    crate::alerts::notify(crate::alerts::Event::Ready);
    let mut keep = start + Duration::from_secs(10);
    let mut m = Metrics::default();
    let step = Duration::from_millis(50);
    let mut terrain = 12usize;
    let mut pressure = Instant::now();
    let mut incoming = Vec::with_capacity(128);
    if let Err(e) = control::remember_config() {
        eprintln!("{e}");
        return;
    }
    let _watchdog = crate::safety::watchdog();
    let mut index = std::collections::HashMap::<i32, usize>::new();
    while !STOP.load(Relaxed) {
        let first = match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => None,
        };
        let begin = Instant::now();
        incoming.extend(first.into_iter().chain(rx.try_iter()).take(128));
        // Preserve lifecycle and console barriers. Order concurrent input by
        // arrival at each reader instead of which thread got scheduled first.
        for group in incoming.split_mut(|e| !matches!(e, Event::Input(..))) {
            group.sort_by_key(|e| match e {
                Event::Input(_, _, at) => *at,
                _ => unreachable!(),
            });
        }
        for event in incoming.drain(..) {
            let _input = if let Event::Input(id, (kind, body), _) = &event {
                Some(profiler::input(*id, *kind, body.len()))
            } else {
                None
            };
            match event {
                Event::Command(cmd) => command(&cmd, &mut players, &mut rt, &m),
                Event::Join {
                    id,
                    uuid,
                    name,
                    out,
                    properties,
                } => add(&mut players, &mut rt, id, uuid, name, out, properties),
                Event::Input(id, (7 | 8, body), _) => {
                    control::handle(&mut players, id, &body, &mut rt, &m)
                }
                Event::Input(id, packet, received) => {
                    let now = received.saturating_duration_since(start).as_millis() as u64;
                    m.queue_ms = m.queue_ms.max(received.elapsed().as_secs_f64() * 1000.);
                    if let Some(i) = index
                        .get(&id)
                        .copied()
                        .filter(|&idx| players.get(idx).is_some_and(|p| p.id == id && !p.closed))
                        .or_else(|| players.iter().position(|a| a.id == id && !a.closed))
                    {
                        index.insert(id, i);
                        players[i]
                            .watch
                            .queued(received.elapsed().as_millis() as u64, now);
                        players[i].watch.packet(packet.0, now);
                        if rt.cfg.lobby() && players[i].ready && players[i].world == "lobby" {
                            let result = (if practice_ui::editing(&players[i]) {
                                Ok(false)
                            } else {
                                hud::interact(&mut players, i, &mut rt, packet.0, &packet.1)
                            })
                            .and_then(|handled| {
                                if handled {
                                    Ok(true)
                                } else {
                                    practice_ui::input(
                                        &mut players,
                                        i,
                                        &mut rt,
                                        packet.0,
                                        &packet.1,
                                    )
                                }
                            });
                            match result {
                                Ok(true) => continue,
                                Err(_) => {
                                    players[i].closed = true;
                                    continue;
                                }
                                _ => (),
                            }
                        }
                        if (players[i].spectating || players[i].celebrating)
                            && !matches!(packet.0, 0 | 9 | 28 | 44)
                        {
                            continue;
                        }
                        players.swap(0, i);
                        index.insert(players[0].id, 0);
                        index.insert(players[i].id, i);
                        let (a, rest) = players.split_first_mut().unwrap();
                        let (kind, size) = (packet.0, packet.1.len());
                        if let Err(error) = a.input(rest, packet, now, &mut rt) {
                            eprintln!(
                                "Session {id}: play packet {kind:#04x} ({size} bytes): {error}"
                            );
                            a.emit(message(
                                33,
                                &format!(
                                    "Obsidian: invalid play packet {kind:#04x} ({size} bytes)"
                                ),
                            ));
                            a.closed = true
                        }
                    }
                }
                Event::Leave(id) => {
                    if let Some(a) = players.iter_mut().find(|a| a.id == id) {
                        a.closed = true
                    }
                }
            }
        }
        while let Some(i) = players.iter().position(|a| a.closed) {
            let mut a = players.swap_remove(i);
            index.remove(&a.id);
            if let Some(p) = players.get(i) {
                index.insert(p.id, i);
            }
            if rt.cfg.practice.enabled {
                practice::departing(&a, &mut rt);
                let actions = rt.practice.disconnect(a.id);
                practice::apply(&mut players, &mut rt, actions);
            }
            a.close_container(&mut rt);
            if let Err(e) = rt.save_leaving(&a) {
                eprintln!("Player save failed for {}: {e}", a.name)
            }
            crate::network::depart(a.uuid, a.verified);
            crate::console::log("LEAVE", &format!("- {}", a.name));
            rt.blocks.cancel(a.id);
            rt.events.extend(rt.projectiles.remove_owner(a.id));
            let flags = rt.plugins.event(2, a.id, 0, 0);
            for b in players.iter_mut().filter(|b| a.world == b.world) {
                b.batch(p::remove(a.id, a.uuid));
                if flags & 16 != 0 {
                    b.score = 0
                }
                if flags & 32 != 0 {
                    b.reset()
                }
            }
        }
        ONLINE.store(players.len(), Relaxed);
        let time = Instant::now();
        if time >= next {
            m.tick_late_ms = m.tick_late_ms.max((time - next).as_secs_f64() * 1000.);
            m.ticks += 1;
            rt.clock = rt.clock.wrapping_add(1);
            crate::safety::heartbeat(rt.clock, players.len(), "tick");
            let mut trace = profiler::tick();
            if let Some(admin) = dashboard.as_mut() {
                admin.tick(&mut players, &mut rt, &m);
            }
            trace.mark("Dashboard");
            crate::safety::phase("simulation");
            simulation::tick(&mut players, &mut rt, start.elapsed().as_millis() as u64);
            trace.mark("Simulation");
            crate::safety::phase("practice");
            practice::tick(&mut players, &mut rt);
            trace.mark("Practice");
            rt.plugins
                .event(5, 0, 0, (start.elapsed().as_millis() / 50) as i32);
            trace.mark("Plugins");
            features::tick(&mut players, &mut rt, start.elapsed().as_millis() as u64);
            trace.mark("Features");
            if rt.cfg.practice.enabled {
                hud::tick(&mut players, &mut rt);
            }
            trace.mark("HUD");
            watch::review(
                &mut players,
                start.elapsed().as_millis() as u64,
                &mut rt.moderation,
                |id| {
                    rt.replays
                        .id_for(id)
                        .map(|key| (key, rt.replays.tick_for(id).unwrap_or_default()))
                },
            );
            trace.mark("Anti-Cheat");
            crate::safety::phase("chunks");
            environment::flush(&mut players, rt.clock);
            // Back off bulk terrain quickly, grow slowly once the loop catches up.
            if begin.elapsed().as_millis() > 32 || time.duration_since(next).as_millis() > 10 {
                terrain = (terrain / 2).max(1);
                pressure = time;
            } else if time.duration_since(pressure) >= Duration::from_secs(1) {
                terrain = (terrain + 1).min(12);
                pressure = time;
            }
            // Queue combat, corrections and UI before the tick's bulk terrain.
            // Connections waiting for initial terrain have not sent ready yet.
            for a in players.iter_mut().filter(|a| !a.closed) {
                let _cost = profiler::player(a.id);
                a.send_environment(&rt.cfg, rt.clock);
                let frames = a.chunks.poll_radius(
                    &rt.blocks,
                    &a.world,
                    a.pos,
                    &mut rt.chunk_cache,
                    crate::network::terrain(a.id, terrain),
                    rt.spatial
                        .radius(rt.cfg.world_rules(&a.world).view_distance),
                );
                a.batch(frames);
            }
            trace.mark("Chunks");
            rt.restore_empty_worlds(&players, false);
            rt.backup.poll();
            next += step;
            if next <= time {
                next = time + step
            }
        }
        if time >= keep {
            let now = start.elapsed().as_millis() as u64;
            for a in &mut players {
                if a.ping.is_some() {
                    a.closed = true
                } else {
                    a.ping = Some(now);
                    a.emit((46, now.to_be_bytes().to_vec()))
                }
            }
            keep = time + Duration::from_secs(10)
        }
        if time >= save_at {
            rt.autosave(&players);
            save_at = time + Duration::from_secs(if players.is_empty() { 60 } else { 15 })
        }
        m.window_peak = m.window_peak.max(begin.elapsed().as_secs_f64() * 1000.);
        m.busy += begin.elapsed();
        if stats.elapsed() >= Duration::from_secs(5) {
            m.tps = m.ticks as f64 / stats.elapsed().as_secs_f64();
            m.mspt = m.busy.as_secs_f64() * 1000. / m.ticks.max(1) as f64;
            rt.spatial.observe(m.mspt);
            m.busy = Duration::ZERO;
            m.peak = m.window_peak;
            m.window_peak = 0.;
            m.queue_ms = 0.;
            m.tick_late_ms = 0.;
            m.ticks = 0;
            stats = Instant::now()
        }
    }
    for a in &mut players {
        a.close_container(&mut rt);
    }
    rt.backup.finish();
    if let Err(e) = rt.persist(&players) {
        eprintln!("Save failed: {e}")
    } else if let Err(e) = backups::create(rt.ratings.as_ref()) {
        eprintln!("Backup: {e}");
    }
    for a in &mut players {
        a.emit(message(33, "Server stopping"))
    }
}
