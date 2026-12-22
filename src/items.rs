//! Authoritative item use and status timers. All timestamps are server milliseconds.
use super::*;
use crate::blocks::Medium;
use crate::settings::WorldRules;
use crate::stack::{Item, Stack};
use crate::ui::Sound;

const CONSUME_MS: u64 = 32 * 50;
const BITE_INTERVAL_MS: u64 = 4 * 50;

fn nutrition(item: Item) -> Option<(i32, f32)> {
    Some(match item {
        Item::GoldenApple => (4, 9.6),
        Item::Bread => (5, 6.),
        Item::Apple => (4, 2.4),
        Item::CookedBeef | Item::CookedPorkchop => (8, 12.8),
        Item::Carrot => (3, 3.6),
        Item::GoldenCarrot => (6, 14.4),
        Item::MushroomStew => (6, 7.2),
        Item::MelonSlice => (2, 1.2),
        _ => return None,
    })
}

fn block_cell(data: &mut &[u8]) -> io::Result<[i32; 3]> {
    let n = i64::from_be_bytes(bytes(data)?);
    Ok([
        (n >> 38) as i32,
        (n << 52 >> 52) as i32,
        (n << 26 >> 38) as i32,
    ])
}

#[derive(Clone, Copy)]
struct Action {
    hand: i32,
    slot: u8,
    item: Item,
    start: u64,
}

pub(super) struct State {
    pub(super) uhc: bool,
    active: Option<Action>,
    use_dirty: bool,
    pub(super) food: i32,
    pub(super) saturation: f32,
    pub(super) exhaustion: f32,
    next_food: u64,
    next_heal: u64,
    next_starve: u64,
    wet: bool,
    air: i32,
    next_burn: u64,
    burning_until: u64,
    flame_flags: u8,
    workbench_world: Option<String>,
    next_throw: u64,
    next_bite: u64,
    next_pearl: u64,
    poison: u64,
    next_poison: u64,
    swift: u64,
    regen: u64,
    next_regen: u64,
    golden: u64,
    hearts: f32,
    sent_hearts: f32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            uhc: false,
            active: None,
            use_dirty: false,
            food: 20,
            saturation: 5.,
            exhaustion: 0.,
            next_food: 0,
            next_heal: 0,
            next_starve: 0,
            wet: false,
            air: 300,
            next_burn: 0,
            burning_until: 0,
            flame_flags: 0,
            workbench_world: None,
            next_throw: 0,
            next_bite: 0,
            next_pearl: 0,
            poison: 0,
            next_poison: 0,
            swift: 0,
            regen: 0,
            next_regen: 0,
            golden: 0,
            hearts: 0.,
            sent_hearts: 0.,
        }
    }
}
impl State {
    pub(super) fn ignite(&mut self, now: u64, level: u8) {
        if level == 0 {
            return;
        }
        if now >= self.burning_until {
            self.next_burn = now + 1000;
        }
        self.burning_until = self.burning_until.max(now + 4000 * u64::from(level.min(2)));
    }
    pub(super) fn can_sprint(&self) -> bool {
        self.food > 6
    }
    fn spend_exhaustion(&mut self, now: u64) -> bool {
        if now < self.next_food || self.exhaustion < 4. {
            return false;
        }
        self.next_food = now + 50;
        self.exhaustion = self.exhaustion.min(40.) - 4.;
        if self.saturation > 0. {
            self.saturation = (self.saturation - 1.).max(0.);
        } else {
            self.food = (self.food - 1).max(0);
        }
        true
    }
    fn breathe(&mut self, submerged: bool) -> f32 {
        if !submerged {
            self.air = (self.air + 4).min(300);
        } else {
            self.air -= 1;
            if self.air <= -20 {
                self.air = 0;
                return 2.;
            }
        }
        0.
    }
    fn burn(&mut self, now: u64, wet: bool, lava: bool, fire: bool) -> f32 {
        if wet {
            self.burning_until = 0;
            self.next_burn = 0;
            return 0.;
        }
        if lava || fire {
            self.burning_until = self
                .burning_until
                .max(now + if lava { 15000 } else { 8000 });
        }
        if now >= self.burning_until || now < self.next_burn {
            return 0.;
        }
        self.next_burn = now + if lava || fire { 500 } else { 1000 };
        if lava { 4. } else { 1. }
    }
    pub(super) fn travel(&mut self, delta: [f64; 3], sprint: bool, ground: bool) {
        if !ground || !delta.iter().all(|v| v.is_finite()) {
            return;
        }
        if delta[1] > 0. {
            self.exhaustion += if sprint { 0.2 } else { 0.05 }
        } else {
            self.exhaustion += (if sprint { 0.1 } else { 0.01 }) * delta[0].hypot(delta[2]) as f32;
        }
        self.exhaustion = self.exhaustion.min(40.);
    }
    pub(super) fn speed(&self) -> bool {
        self.swift != 0
    }
    pub(super) fn absorb(&mut self, damage: f32) -> f32 {
        let spent = damage.max(0.).min(self.hearts);
        self.hearts -= spent;
        damage - spent
    }
}
fn charge(elapsed: u64) -> f64 {
    let t = (elapsed as f64 / 1000.).min(1.);
    (t * t + 2. * t) / 3.
}
fn ack(sequence: i32) -> Packet {
    let mut b = Vec::new();
    var(&mut b, sequence);
    (5, b)
}
/// First field and prediction sequence of an item or block action.
fn action_sequence(kind: i32, body: &[u8]) -> Option<(i32, i32)> {
    let mut r = body;
    let op = int(&mut r).ok()?;
    match kind {
        41 => drop(bytes::<9>(&mut r).ok()?),
        66 => drop(bytes::<23>(&mut r).ok()?),
        67 => (),
        _ => return None,
    }
    let sequence = int(&mut r).ok()?;
    (sequence >= 0).then_some((op, sequence))
}
fn hand(r: &mut &[u8]) -> io::Result<i32> {
    match int(r)? {
        h @ 0..=1 => Ok(h),
        _ => Err(invalid()),
    }
}
impl Player {
    fn action_valid(&self, a: Action) -> bool {
        !self.dead
            && !self.pending
            && self.menu == 0
            && !self.inventory.is_open()
            && self.inventory.selected_slot() == a.slot
            && self.inventory.held(a.hand).item == a.item
    }
    pub(super) fn blocking(&self) -> bool {
        self.items
            .active
            .is_some_and(|a| (a.item.is_sword() || a.item == Item::Shield) && self.action_valid(a))
    }
    pub(super) fn damage_shield(&mut self, damage: f32) -> bool {
        let Some(a) = self.items.active else {
            return false;
        };
        if a.item != Item::Shield || damage < 1.5 || !self.action_valid(a) {
            return false;
        }
        self.inventory.damage(a.hand, 1 + damage.floor() as u16);
        let broken = self.inventory.held(a.hand).is_empty();
        if broken {
            self.cancel_use()
        }
        self.batch(self.inventory.resync());
        broken
    }
    /// The client applies block and item actions before the server answers. An
    /// action that arrives during a correction, in a menu or after death must
    /// still be answered. Otherwise the predicted block stays as a ghost and
    /// the used item is missing from the client's inventory.
    pub(super) fn refuse_action(&mut self, kind: i32, body: &[u8]) -> bool {
        let Some((op, sequence)) = action_sequence(kind, body) else {
            return false;
        };
        if kind == 41 && op == 6 {
            self.cancel_use();
        }
        // Acknowledging makes the client restore the blocks it knew before.
        // The caller sends the inventory again after a true result.
        if kind != 41 || sequence > 0 {
            self.emit(ack(sequence));
        }
        true
    }
    pub(super) fn cancel_use(&mut self) {
        if self.items.active.take().is_some() {
            self.items.use_dirty = true;
            self.emit(self.use_flags());
        }
    }
    fn item_sound(&mut self, others: &mut [Player], sound: Sound) {
        let packet = ui::sound(self.pos, sound);
        self.emit(packet.clone());
        self.broadcast(others, vec![packet]);
    }
    fn item_particles(&mut self, others: &mut [Player], effect: ui::Effect) {
        let [x, y, z] = self.pos;
        let packet = ui::particles([x, y + 1.1, z], effect);
        if self.social.particles {
            self.emit(packet.clone());
        }
        for p in others
            .iter_mut()
            .filter(|p| p.social.particles && p.sees(self))
        {
            p.emit(packet.clone());
        }
    }
    pub(super) fn vitals(&self) -> Packet {
        let mut b = self.hp.to_be_bytes().to_vec();
        var(&mut b, self.items.food);
        b.extend(self.items.saturation.to_be_bytes());
        (107, b)
    }
    fn sync_items(&mut self, others: &mut [Player]) {
        self.batch(self.inventory.resync());
        self.broadcast(others, vec![self.inventory.full_equipment(self.id)]);
    }
    pub(super) fn using_item(&self) -> bool {
        self.items.active.is_some()
    }
    pub(super) fn use_flags(&self) -> Packet {
        let mut b = Vec::new();
        var(&mut b, self.id);
        b.extend([
            8,
            0,
            self.items.active.map_or(0, |a| 1 + 2 * a.hand as u8),
            255,
        ]);
        (102, b)
    }
    fn send_hearts(&mut self) {
        let mut b = Vec::new();
        var(&mut b, self.id);
        b.extend([17, 3]);
        b.extend(self.items.hearts.to_be_bytes());
        b.push(255);
        self.emit((102, b));
        self.items.sent_hearts = self.items.hearts;
    }
    fn effect(&mut self, id: i32, amp: i32, ticks: i32) {
        let mut b = Vec::new();
        var(&mut b, self.id);
        var(&mut b, id);
        if ticks > 0 {
            var(&mut b, amp);
            var(&mut b, ticks);
            b.push(6);
            self.emit((136, b));
        } else {
            self.emit((80, b));
        }
    }
    pub(super) fn sync_status(&mut self, now: u64) {
        self.send_air();
        self.send_hearts();
        for (id, amp, end) in [
            (0, 1, self.items.swift),
            (9, 1, self.items.regen),
            (18, 0, self.items.poison),
            (21, 0, self.items.golden),
        ] {
            let ticks = end.saturating_sub(now).div_ceil(50);
            if ticks > 0 {
                self.effect(id, amp, ticks.min(i32::MAX as u64) as i32)
            }
        }
    }
    pub(super) fn clear_items(&mut self) {
        let reset_air = self.items.air != 300;
        let burning = self.items.flame_flags != 0;
        self.items = State::default();
        if reset_air {
            self.send_air();
        }
        if burning {
            self.emit(visuals::pose(self.id, self.sneak, self.sprint));
        }
        for id in [0, 9, 18, 21] {
            self.effect(id, 0, 0)
        }
        self.emit(self.use_flags());
        self.send_hearts();
    }
    pub(super) fn splash(&mut self, item: Item, now: u64, strength: f32) {
        if self.dead || self.hp <= 0. || !strength.is_finite() || strength <= 0. {
            return;
        }
        let scale = strength.min(1.);
        match item {
            Item::SplashHealing => {
                self.hp = (self.hp + (8. * scale).round()).min(20.);
                self.emit(self.vitals());
            }
            Item::SplashPoison => {
                let ticks = (900. * scale).round() as i32;
                let end = now + ticks as u64 * 50;
                if ticks > 20 && end > self.items.poison {
                    if self.items.poison <= now {
                        self.items.next_poison = now + 1250;
                    }
                    self.items.poison = end;
                    self.effect(18, 0, ticks);
                }
            }
            Item::SplashSpeed => {
                let ticks = (1800. * scale).round() as i32;
                let end = now + ticks as u64 * 50;
                if ticks > 20 && end > self.items.swift {
                    self.items.swift = end;
                    self.effect(0, 1, ticks);
                }
            }
            _ => (),
        }
    }
    fn release_bow(&mut self, now: u64, rt: &mut Runtime, others: &mut [Player]) {
        if let Some(a) = self.items.active.take() {
            let stack = self.inventory.held(a.hand);
            let power = charge(now.saturating_sub(a.start));
            if a.item == Item::Bow
                && self.action_valid(a)
                && power >= 0.1
                && now >= self.items.next_throw
                && self.inventory.has_arrow()
            {
                let before = rt.events.len();
                self.launch(stack, power, rt, now);
                if rt.events.len() == before {
                    return;
                }
                self.inventory.take_arrow();
                self.items.next_throw = now + 100;
                self.inventory.damage(a.hand, 1);
                self.item_sound(others, Sound::Bow);
                if self.inventory.held(a.hand).is_empty() {
                    self.item_sound(others, Sound::Break)
                }
            }
        }
    }
    /// Soup PvP replaces one stew with its bowl immediately. Keep this
    /// separate from ordinary hunger-based eating outside a running match.
    fn quick_soup(&mut self, h: i32, others: &mut [Player]) -> bool {
        if self.dead
            || self.hp <= 0.
            || self.hp >= 20.
            || self.inventory.held(h).item != Item::MushroomStew
            || !self.inventory.replace_hand(h, Stack::new(Item::Bowl, 1))
        {
            return false;
        }
        self.hp = (self.hp + 7.).min(20.);
        self.item_particles(others, ui::Effect::Heal);
        self.item_sound(others, Sound::Burp);
        self.emit(self.vitals());
        true
    }

    fn use_held(&mut self, h: i32, now: u64, rt: &mut Runtime, others: &mut [Player]) -> bool {
        if self.items.active.is_some() {
            return false;
        }
        let stack = self.inventory.held(h);
        let item = stack.item;
        match item {
            Item::MushroomStew
                if rt.practice.kit(self.id) == Some(obsidian_practice::Kit::Soup)
                    && rt.practice.fighting(self.id) =>
            {
                if !self.quick_soup(h, others) {
                    self.emit(self.use_flags());
                }
                return true;
            }
            Item::Bow if !self.inventory.has_arrow() => {
                self.emit(self.use_flags());
                return true;
            }
            _ if nutrition(item).is_some()
                && self.items.food >= 20
                && item != Item::GoldenApple =>
            {
                return false;
            }
            _ if nutrition(item).is_some()
                || item.is_sword()
                || matches!(item, Item::Bow | Item::Shield | Item::MilkBucket) =>
            {
                self.items.active = Some(Action {
                    item,
                    hand: h,
                    slot: self.inventory.selected_slot(),
                    start: now,
                });
                self.items.next_bite = now + 2 * BITE_INTERVAL_MS;
                return false;
            }
            _ if item.armor_slot().is_some() => {
                let changed = self.inventory.equip(h);
                if changed {
                    self.item_sound(others, Sound::Equip);
                }
                return changed;
            }
            Item::FishingRod => {
                if now >= self.items.next_throw {
                    self.items.next_throw = now + 150;
                    let cost = rt.projectiles.rod_cost(self.id);
                    let before = rt.events.len();
                    self.launch(stack, 1., rt, now);
                    if let Some(first) = rt.events.get(before) {
                        let reel = matches!(first, projectiles::Event::Packet(_, (79, _)));
                        self.item_sound(others, if reel { Sound::Reel } else { Sound::Cast });
                        if cost > 0 {
                            self.inventory.damage(h, cost);
                            if self.inventory.held(h).is_empty() {
                                self.item_sound(others, Sound::Break)
                            }
                        }
                    }
                }
            }
            _ if item.name() == "fire_charge"
                && rt.practice.kit(self.id) == Some(obsidian_practice::Kit::FireballFight)
                && rt.practice.fighting(self.id) =>
            {
                if now >= self.items.next_throw && !stack.is_empty() {
                    let before = rt.events.len();
                    self.launch(Stack::new(item, 1), 1., rt, now);
                    if rt.events.len() > before {
                        self.inventory.consume(h, 1);
                        self.items.next_throw = now + 750;
                        self.item_sound(others, Sound::Pearl);
                    }
                }
            }
            Item::SplashSpeed
            | Item::SplashHealing
            | Item::SplashPoison
            | Item::EnderPearl
            | Item::Egg
            | Item::Snowball => {
                if now >= self.items.next_throw
                    && (item != Item::EnderPearl || now >= self.items.next_pearl)
                    && !stack.is_empty()
                {
                    let before = rt.events.len();
                    self.launch(Stack::new(item, 1), 1., rt, now);
                    if rt.events.len() == before {
                        return true;
                    }
                    self.inventory.consume(h, 1);
                    self.items.next_throw = now + 100;
                    if item == Item::EnderPearl {
                        self.items.next_pearl = now + 1000;
                    }
                    self.item_sound(
                        others,
                        match item {
                            Item::EnderPearl => Sound::Pearl,
                            Item::Egg => Sound::Egg,
                            Item::Snowball => Sound::Snowball,
                            _ => Sound::PotionThrow,
                        },
                    );
                }
            }
            _ => return false,
        }
        true
    }

    fn collect_or_drop(&mut self, item: Item, rt: &mut Runtime) {
        let rest = self.inventory.insert(Stack::new(item, 1));
        if !rest.is_empty() {
            self.drop_stack(rest, rt);
        }
    }

    fn bucket(&mut self, h: i32, item: Item, others: &mut [Player], rt: &mut Runtime) {
        let rules = rt.cfg.world_rules(&self.world);
        if self.using_item()
            || if item == Item::Bucket {
                !rules.block_breaking
            } else {
                !rules.block_placing
            }
        {
            return;
        }
        let mut eye = self.pos;
        eye[1] += if self.sneak { 1.27 } else { 1.62 };
        let (sy, cy) = f64::from(self.yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(self.pitch).to_radians().sin_cos();
        let ray = [-sy * cp, -sp, cy * cp];
        let end = std::array::from_fn(|i| eye[i] + ray[i] * 5.);
        let packet = if item == Item::Bucket {
            if rt.plugins.event(6, self.id, 0, item.id()) & 1 != 0 {
                return;
            }
            let Some((filled, packet)) = rt.blocks.scoop(&self.world, eye, end) else {
                return;
            };
            if !self.inventory.replace_hand(h, Stack::new(filled, 1)) {
                self.inventory.consume(h, 1);
                self.collect_or_drop(filled, rt);
            }
            packet
        } else {
            if rt.plugins.event(7, self.id, item.id(), 67) & 1 != 0 {
                return;
            }
            let Some(packet) = rt.blocks.pour(&self.world, eye, end, item) else {
                return;
            };
            self.inventory.replace_hand(h, Stack::new(Item::Bucket, 1));
            packet
        };
        self.emit(packet.clone());
        self.broadcast(others, vec![packet]);
    }

    // Close the menu even when it is the player's personal 2x2 grid. Overflow
    // from a full inventory must become item entities, not silently vanish.
    pub(super) fn close_workbench(&mut self, rt: &mut Runtime) {
        self.close_container(rt);
        let (packets, overflow) = self.inventory.close_packets();
        self.items.workbench_world = None;
        self.batch(packets);
        for stack in overflow {
            self.drop_stack(stack, rt);
        }
    }

    pub(super) fn check_workbench(&mut self, rt: &mut Runtime) {
        if !self.inventory.is_open() {
            return;
        }
        let same_world = self.items.workbench_world.as_deref() == Some(self.world.as_str());
        let intact = self
            .inventory
            .workbench_origin()
            .is_some_and(|cell| rt.blocks.material(&self.world, cell) == Some(Item::CraftingTable));
        if !same_world || !intact || self.dead || self.inventory.out_of_reach(self.pos) {
            self.close_workbench(rt);
        }
    }

    /// Use the held item without a targeted block. Returns whether the
    /// inventory must be sent again.
    fn use_in_air(
        &mut self,
        mut r: &[u8],
        now: u64,
        rt: &mut Runtime,
        others: &mut [Player],
    ) -> io::Result<bool> {
        let h = hand(&mut r)?;
        let sequence = int(&mut r)?;
        let yaw = f32::from_be_bytes(bytes(&mut r)?);
        let pitch = f32::from_be_bytes(bytes(&mut r)?);
        if sequence < 0 || !r.is_empty() || !yaw.is_finite() || !pitch.is_finite() {
            return Err(invalid());
        }
        self.yaw = yaw;
        self.pitch = pitch.clamp(-90., 90.);
        self.emit(ack(sequence));
        let item = self.inventory.held(h).item;
        rt.blocks.cancel(self.id);
        if self.inventory.is_open()
            || (self.before_match.is_some()
                && (!rt.practice.fighting(self.id)
                    || (!rt.practice.building(self.id)
                        && matches!(item, Item::Bucket | Item::WaterBucket | Item::LavaBucket))))
            || rt.plugins.event(8, self.id, item.id(), 67) & 1 != 0
        {
            self.emit(self.use_flags());
        } else if matches!(item, Item::Bucket | Item::WaterBucket | Item::LavaBucket) {
            self.bucket(h, item, others, rt);
        } else {
            return Ok(self.use_held(h, now, rt, others));
        }
        Ok(true)
    }
    /// Drop, release or swap the held item. False ends the input early.
    fn hand_action(
        &mut self,
        op: i32,
        mut r: &[u8],
        now: u64,
        rt: &mut Runtime,
        others: &mut [Player],
    ) -> io::Result<bool> {
        let _pos_dir = bytes::<9>(&mut r)?;
        let sequence = int(&mut r)?;
        if sequence < 0 || !r.is_empty() {
            return Err(invalid());
        }
        if sequence > 0 {
            self.emit(ack(sequence));
        }
        if matches!(op, 4 | 5 | 8) && rt.plugins.event(9, self.id, 41, op) & 1 != 0 {
            self.batch(self.inventory.resync());
            return Ok(false);
        }
        rt.blocks.cancel(self.id);
        // Protocol 779 added CHANGE_DESTROY_DIRECTION and CANCEL_USE_ITEM.
        match op {
            4 | 5 if !rt.cfg.world_rules(&self.world).item_dropping => (),
            4 | 5 => {
                let stack = self.inventory.take_drop(op == 4);
                if !stack.is_empty() {
                    self.drop_stack(stack, rt);
                }
            }
            6 => self.release_bow(now, rt, others),
            7 => (),
            8 => self.inventory.swap_hands(),
            9 => return Ok(false),
            _ => return Err(invalid()),
        }
        self.items.active = None;
        Ok(true)
    }
    pub(super) fn item_input(
        &mut self,
        others: &mut [Player],
        kind: i32,
        body: &[u8],
        now: u64,
        rt: &mut Runtime,
    ) -> io::Result<bool> {
        if !matches!(kind, 18 | 19 | 41 | 54 | 66 | 67) {
            return Ok(false);
        }
        if !self.ready || (self.pending && kind != 19) || self.menu != 0 {
            return Ok(true);
        }
        self.check_workbench(rt);
        let mut r = body;
        let old = self.items.active.is_some();
        let rules = rt.cfg.world_rules(&self.world);
        let had_rod = (0..=1).any(|h| self.inventory.held(h).item == Item::FishingRod);
        let mut sync = true;
        match kind {
            18 | 19 => {
                let window = int(&mut r)?;
                if kind == 19 && !r.is_empty() {
                    return Err(invalid());
                }
                if window != if self.inventory.is_open() { 71 } else { 0 } {
                    // A close or click may arrive after the table was removed.
                    self.batch(self.inventory.resync());
                    return Ok(true);
                }
                if rt.plugins.event(9, self.id, kind, 0) & 1 != 0 {
                    if kind == 19 && self.inventory.is_open() {
                        self.emit(self.inventory.workbench_screen());
                    }
                    self.batch(self.inventory.resync());
                    return Ok(true);
                }
                rt.blocks.cancel(self.id);
                self.items.active = None;
                let dropped = if kind == 18 {
                    if rules.item_dropping {
                        self.inventory.click(body)?
                    } else {
                        let mut candidate = self.inventory.clone();
                        let dropped = candidate.click(body)?;
                        if dropped.is_empty() {
                            self.inventory = candidate;
                        }
                        Vec::new()
                    }
                } else {
                    self.items.workbench_world = None;
                    self.inventory.close()
                };
                for stack in dropped {
                    self.drop_stack(stack, rt);
                }
                // Gesture start and slot selection do not alter any stack.
                // The final event or a rejected gesture sends the full snapshot.
                sync = !self.inventory.dragging();
            }
            54 => {
                let slot = i16::from_be_bytes(bytes(&mut r)?);
                if !r.is_empty() {
                    return Err(invalid());
                }
                if rt.plugins.event(9, self.id, kind, slot.into()) & 1 != 0 {
                    self.emit((108, vec![self.inventory.selected_slot()]));
                    return Ok(true);
                }
                let changed = slot != i16::from(self.inventory.selected_slot());
                self.inventory.select(slot)?;
                rt.blocks.cancel(self.id);
                if changed {
                    self.items.active = None;
                }
                sync = changed;
            }
            41 | 66 => {
                let op = int(&mut r)?;
                if kind == 66 || matches!(op, 0..=3) {
                    let h = if kind == 66 { op } else { 0 };
                    if !matches!(h, 0 | 1) {
                        return Err(invalid());
                    }
                    let occupied: Vec<_> = others
                        .iter()
                        .filter(|p| !p.spectating && p.world == self.world)
                        .map(|p| p.pos)
                        .chain([self.pos])
                        .collect();
                    let held = self.inventory.held(h).item;
                    let clicked = block_cell(&mut r)?;
                    let free = !old && !self.inventory.is_open();
                    let interact = kind == 66
                        && free
                        && rt.plugins.event(8, self.id, held.id(), kind) & 1 == 0;
                    let table = interact
                        && !self.sneak
                        && rt.blocks.material(&self.world, clicked) == Some(Item::CraftingTable)
                        && rt.blocks.reachable(&self.world, self.pos, clicked);
                    let allowed = (self.before_match.is_none()
                        || (rt.practice.building(self.id)
                            && (kind != 66
                                || matches!(
                                    held,
                                    Item::Cobblestone
                                        | Item::WhiteWool
                                        | Item::OakPlanks
                                        | Item::Stone
                                        | Item::Obsidian
                                ))))
                        && (if kind == 66 {
                            rules.block_placing
                        } else {
                            rules.block_breaking
                        })
                        && free
                        && if kind == 66 {
                            interact
                                && !table
                                && (!held.is_placeable()
                                    || rt.plugins.event(7, self.id, held.id(), kind) & 1 == 0)
                        } else if matches!(op, 0 | 3) {
                            let target =
                                rt.blocks.material(&self.world, clicked).unwrap_or_default();
                            rt.plugins.event(6, self.id, target.id(), held.id()) & 1 == 0
                        } else {
                            true
                        };
                    let packet = (kind, body.to_vec());
                    sync = false;
                    if let Some(change) = rt.blocks.interact_facing(
                        &self.world,
                        &packet,
                        self.pos,
                        allowed,
                        self.inventory.held(h),
                        &occupied,
                        self.id,
                        now,
                        self.yaw,
                    )? {
                        self.batch(change.reply);
                        self.broadcast(others, change.broadcast);
                        // Only accept a fully decoded mining request after the normal
                        // build, plugin, distance and line-of-sight checks.
                        if allowed
                            && kind == 41
                            && op == 0
                            && matches!(clicked, [-16 | 16, 65, 0])
                            && matches!(
                                rt.practice.kit(self.id),
                                Some(
                                    obsidian_practice::Kit::BedFight
                                        | obsidian_practice::Kit::FireballFight
                                )
                            )
                            && rt.blocks.reachable(&self.world, self.pos, clicked)
                            && practice::bed_hit(self, rt, clicked)
                        {
                            rt.blocks.cancel(self.id);
                            self.item_sound(others, Sound::StoneBreak);
                        }
                        if table {
                            let frames = self.inventory.open_workbench();
                            if self.inventory.is_open() {
                                self.inventory.set_workbench_origin(clicked);
                                self.items.workbench_world = Some(self.world.clone());
                            }
                            self.batch(frames);
                        } else if change.placed {
                            self.watch.place(
                                self.pos,
                                change.destination,
                                self.pitch,
                                now,
                                self.latency,
                            );
                            self.broadcast(
                                others,
                                vec![ui::sound(
                                    clicked.map(|n| f64::from(n) + 0.5),
                                    Sound::StonePlace,
                                )],
                            );
                            match held {
                                Item::FlintAndSteel => self.inventory.damage(h, 1),
                                Item::WaterBucket | Item::LavaBucket => {
                                    self.inventory.replace_hand(h, Stack::new(Item::Bucket, 1));
                                }
                                _ => {
                                    self.inventory.consume(h, 1);
                                }
                            }
                            sync = true;
                        } else if change.broken {
                            self.broadcast(
                                others,
                                vec![ui::sound(
                                    clicked.map(|n| f64::from(n) + 0.5),
                                    Sound::StoneBreak,
                                )],
                            );
                            self.break_container(rt, clicked);
                            if rules.hunger {
                                self.items.exhaustion = (self.items.exhaustion + 0.025).min(40.);
                            }
                            if held.is_pickaxe() {
                                self.inventory.damage(0, 1);
                            }
                            if let Some(item) = change.drop_item {
                                for _ in 0..change.drop_count {
                                    self.collect_or_drop(item, rt);
                                }
                            }
                            sync = true;
                        } else if kind == 66 && held.is_placeable() {
                            sync = true;
                        }
                    }
                } else {
                    if !self.hand_action(op, r, now, rt, others)? {
                        return Ok(true);
                    }
                }
            }
            67 => {
                sync = self.use_in_air(r, now, rt, others)?;
            }
            _ => unreachable!(),
        }
        if had_rod && !(0..=1).any(|h| self.inventory.held(h).item == Item::FishingRod) {
            rt.events.extend(rt.projectiles.cancel_rod(self.id));
        }
        if sync {
            self.sync_items(others);
        }
        if old != self.items.active.is_some() {
            self.emit(self.use_flags());
            self.broadcast(others, vec![self.use_flags()]);
            self.items.use_dirty = false;
        }
        Ok(true)
    }
    fn finish_food(&mut self, a: Action, now: u64, others: &mut [Player]) {
        let Some((food, saturation)) = nutrition(a.item) else {
            return;
        };
        if !self.action_valid(a) || (self.items.food >= 20 && a.item != Item::GoldenApple) {
            self.batch(self.inventory.resync());
            self.emit(self.vitals());
            return;
        }
        let head =
            self.items.uhc && self.inventory.held(a.hand).custom_name() == Some("Golden Head");
        let eaten = if a.item == Item::MushroomStew {
            self.inventory
                .replace_hand(a.hand, Stack::new(Item::Bowl, 1))
        } else {
            self.inventory.consume(a.hand, 1)
        };
        if !eaten {
            return;
        }
        self.item_sound(others, Sound::Burp);
        let apple = a.item == Item::GoldenApple;
        self.items.food = (self.items.food + food).min(20);
        self.items.saturation = (self.items.saturation + saturation).min(self.items.food as f32);
        if apple {
            self.item_particles(others, ui::Effect::Heal);
            let duration = if head { 10000 } else { 5000 };
            self.items.regen = self.items.regen.max(now + duration);
            self.items.next_regen = now + 1250;
            self.items.golden = now + 120000;
            self.items.hearts = 4.;
            self.effect(9, 1, ((self.items.regen - now) / 50) as i32);
            self.effect(21, 0, 2400);
        }
        let mut b = self.id.to_be_bytes().to_vec();
        b.push(9);
        self.emit((35, b));
        self.batch(self.inventory.resync());
        self.emit(self.vitals());
    }
    fn send_air(&mut self) {
        let mut b = Vec::new();
        var(&mut b, self.id);
        b.extend([1, 1]);
        var(&mut b, self.items.air);
        b.push(255);
        self.emit((102, b));
    }

    fn hazards(&mut self, now: u64, blocks: &Blocks, others: &mut [Player]) -> f32 {
        let mut head = self.pos;
        head[1] += if self.sneak { 1.27 } else { 1.62 };
        let underwater =
            blocks.medium(&self.world, head.map(|v| v.floor() as i32)) == Medium::Water;
        let air = self.items.air;
        let drowning = self.items.breathe(underwater);
        if self.items.air != air {
            self.send_air();
        }
        let touches = |kind| physics::touches(blocks, &self.world, self.pos, self.sneak, kind);
        let wet = underwater || touches(Medium::Water);
        let extinguish = wet && self.items.burning_until > now;
        let damage = self
            .items
            .burn(now, wet, touches(Medium::Lava), touches(Medium::Fire));
        if wet && !self.items.wet && self.velocity[1] < -0.15 {
            self.item_sound(others, Sound::Splash);
            let fx = ui::particles(self.pos, ui::Effect::Splash);
            self.emit(fx.clone());
            self.broadcast(others, vec![fx]);
        }
        self.items.wet = wet;
        if extinguish {
            let smoke = ui::particles(self.pos, ui::Effect::Smoke);
            self.emit(smoke.clone());
            self.broadcast(others, vec![smoke]);
            self.item_sound(others, Sound::Extinguish);
        }
        let flags = if self.items.burning_until > now {
            1 | (u8::from(self.sneak) << 1) | (u8::from(self.sprint) << 3)
        } else {
            0
        };
        if flags != self.items.flame_flags {
            let mut b = Vec::new();
            var(&mut b, self.id);
            let shared = flags | (u8::from(self.sneak) << 1) | (u8::from(self.sprint) << 3);
            b.extend([0, 0, shared, 255]);
            self.emit((102, b.clone()));
            self.broadcast(others, vec![(102, b)]);
            self.items.flame_flags = flags;
        }
        drowning + damage
    }
    pub(super) fn apply_world_rules(&mut self, rules: WorldRules) -> bool {
        let old = (self.hp, self.items.food, self.items.saturation);
        if !rules.hunger {
            self.items.food = 20;
            self.items.saturation = 20.;
            self.items.exhaustion = 0.;
            self.items.next_food = 0;
        }
        if !rules.damage && !self.dead {
            self.hp = 20.;
            self.items.poison = 0;
            self.items.burning_until = 0;
        }
        old != (self.hp, self.items.food, self.items.saturation)
    }

    #[cfg(test)]
    pub(super) fn item_tick(&mut self, now: u64, blocks: &Blocks, others: &mut [Player]) -> f32 {
        self.item_tick_with_rules(now, blocks, others, WorldRules::default())
    }
    pub(super) fn item_tick_with_rules(
        &mut self,
        now: u64,
        blocks: &Blocks,
        others: &mut [Player],
        rules: WorldRules,
    ) -> f32 {
        if self.apply_world_rules(rules) {
            self.emit(self.vitals());
        }

        // Cancellations outside the input loop (teleport/menu) also reach observers.
        if self.items.use_dirty {
            self.broadcast(others, vec![self.use_flags()]);
        }
        if let Some(a) = self.items.active {
            if !self.action_valid(a) {
                self.cancel_use();
            } else if a.item == Item::MilkBucket {
                if now.saturating_sub(a.start) >= CONSUME_MS {
                    if self
                        .inventory
                        .replace_hand(a.hand, Stack::new(Item::Bucket, 1))
                    {
                        self.items.poison = 0;
                        self.items.regen = 0;
                        self.items.swift = 0;
                        self.items.golden = 0;
                        self.items.hearts = 0.;
                        for id in [0, 9, 18, 21] {
                            self.effect(id, 0, 0)
                        }
                        let mut b = self.id.to_be_bytes().to_vec();
                        b.push(9);
                        self.emit((35, b));
                        self.batch(self.inventory.resync());
                    }
                    self.cancel_use();
                } else if now >= self.items.next_bite {
                    self.items.next_bite = now + BITE_INTERVAL_MS;
                    self.item_sound(others, Sound::Drink);
                }
            } else if nutrition(a.item).is_some() {
                if now.saturating_sub(a.start) >= CONSUME_MS {
                    self.finish_food(a, now, others);
                    self.cancel_use();
                } else if now >= self.items.next_bite {
                    self.items.next_bite = now + BITE_INTERVAL_MS;
                    self.item_sound(others, Sound::Eat);
                }
            }
        }
        // The simulation already broadcasts item_tick transitions.
        self.items.use_dirty = false;
        if self.items.golden <= now {
            self.items.hearts = 0.;
        }
        if self.items.sent_hearts != self.items.hearts {
            self.send_hearts();
        }
        if self.items.swift <= now {
            self.items.swift = 0;
        }
        let old = self.hp;
        if self.items.regen != 0 && now >= self.items.next_regen {
            // Catch up delayed ticks once. Do not heal for a past pulse after
            // a new hit if the update loop stalled.
            let until = now.min(self.items.regen);
            let pulses = 1 + until.saturating_sub(self.items.next_regen) / 1250;
            self.hp = (self.hp + pulses.min(if self.items.uhc { 8 } else { 4 }) as f32).min(20.);
            self.items.next_regen += 1250 * pulses;
            if self.items.next_regen > self.items.regen {
                self.items.regen = 0;
            }
        }
        if rules.hunger && self.items.spend_exhaustion(now) {
            self.emit(self.vitals());
        }
        if self.sprint && !self.items.can_sprint() {
            self.sprint = false;
            self.emit(visuals::speed(self.id, false, self.items.speed()));
            self.broadcast(others, vec![visuals::pose(self.id, self.sneak, false)]);
        }
        if !rules.natural_regeneration
            || self.items.uhc
            || self.hp >= 20.
            || self.items.food < 18
            || self.items.next_heal == 0
        {
            self.items.next_heal = now + 4000;
        } else if now >= self.items.next_heal {
            self.items.next_heal = now + 4000;
            self.hp = (self.hp + 1.).min(20.);
            if rules.hunger {
                self.items.exhaustion = (self.items.exhaustion + 3.).min(40.);
            }
        }
        if self.hp != old {
            self.emit(self.vitals());
        }
        if !rules.damage || !rules.environment_damage {
            if self.items.air != 300 {
                self.items.air = 300;
                self.send_air();
            }
            if self.items.flame_flags != 0 {
                self.items.flame_flags = 0;
                let packet = visuals::pose(self.id, self.sneak, self.sprint);
                self.emit(packet.clone());
                self.broadcast(others, vec![packet]);
            }
            return 0.;
        }
        let mut damage = self.hazards(now, blocks, others);
        if self.items.food > 0 || self.items.next_starve == 0 {
            self.items.next_starve = now + 4000;
        } else if now >= self.items.next_starve {
            self.items.next_starve = now + 4000;
            damage += (self.hp - damage - 1.).clamp(0., 1.);
        }
        if self.items.poison > now && now >= self.items.next_poison {
            self.items.next_poison = now + 1250;
            damage += (self.hp - damage - 1.).clamp(0., 1.);
            self.item_particles(others, ui::Effect::Poison);
        }
        damage
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_splashes_do_not_revive_a_defeated_player() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(64);
        let mut p = Player::new(1, [0; 16], "Potion".into(), tx, [0., 65., 0.]);
        p.hp = 8.;
        p.splash(Item::SplashHealing, 0, 0.5);
        assert_eq!(p.hp, 12.);
        p.splash(Item::SplashHealing, 50, f32::NAN);
        assert_eq!(p.hp, 12.);
        p.dead = true;
        p.hp = 0.;
        p.splash(Item::SplashHealing, 100, 1.);
        p.splash(Item::SplashSpeed, 100, 1.);
        assert_eq!(p.hp, 0.);
        assert_eq!(p.items.swift, 0);
    }
    #[test]
    fn refused_actions_are_answered_so_no_ghost_block_remains() {
        let (tx, rx) = std::sync::mpsc::sync_channel(64);
        let mut p = Player::new(1, [0; 16], "Ghost".into(), tx, [0., 65., 0.]);
        let place = |sequence: u8| {
            let mut b = vec![0; 1 + 8 + 1 + 12 + 2];
            b.push(sequence);
            b
        };
        let mut dig = vec![0; 1 + 8 + 1];
        dig.push(9);
        let mut using = vec![0, 8];
        using.extend([0; 8]);
        for (kind, body, sequence) in [(66, place(7), 7), (41, dig, 9), (67, using, 8)] {
            assert!(p.refuse_action(kind, &body));
            let sent: Vec<_> = rx.try_iter().collect();
            assert_eq!(sent, [(5, vec![sequence])], "{kind}");
        }
        assert!(!p.refuse_action(66, &place(7)[..12]));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn soup_heals_once_and_leaves_a_bowl_without_changing_hunger() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(64);
        let mut p = Player::new(1, [0; 16], "Soup".into(), tx, [0., 65., 0.]);
        let stew = Stack::new(Item::MushroomStew, 1);
        p.inventory.replace_hand(0, stew);
        assert!(!p.quick_soup(0, &mut []));
        assert_eq!(p.inventory.held(0), stew);
        p.items.food = 12;
        p.hp = 8.;
        assert!(p.quick_soup(0, &mut []));
        assert!(!p.quick_soup(0, &mut []));
        assert_eq!(p.hp, 15.);
        assert_eq!(p.inventory.held(0), Stack::new(Item::Bowl, 1));
        p.inventory.replace_hand(1, stew);
        assert!(p.quick_soup(1, &mut []));
        assert_eq!(p.hp, 20.);
        assert_eq!(p.items.food, 12);
        assert_eq!(p.inventory.held(1), Stack::new(Item::Bowl, 1));
    }
    #[test]
    fn build_uhc_heals_only_from_items() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(64);
        let mut p = Player::new(1, [0; 16], "UHC".into(), tx, [0., 64., 0.]);
        p.pending = false;
        p.hp = 8.;
        p.items.uhc = true;
        let b = Blocks::default();
        p.item_tick(0, &b, &mut []);
        p.item_tick(5000, &b, &mut []);
        assert_eq!(p.hp, 8.);
        p.inventory
            .replace_hand(0, Stack::new(Item::GoldenApple, 1).with_name("Golden Head"));
        p.items.active = Some(Action {
            item: Item::GoldenApple,
            hand: 0,
            slot: 0,
            start: 5000,
        });
        p.item_tick(6600, &b, &mut []);
        p.item_tick(11600, &b, &mut []);
        assert_eq!(p.hp, 12.);
        p.item_tick(16600, &b, &mut []);
        assert_eq!(p.hp, 16.);
        assert_eq!(p.items.hearts, 4.);
        p.hp = 8.;
        p.items.regen = 26600;
        p.items.next_regen = 17850;
        p.item_tick(26600, &b, &mut []);
        assert_eq!(p.hp, 16.);
    }
    #[test]
    fn lobby_restores_low_health_and_no_exhaustion_while_sprinting() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(10);
        let mut p = Player::new(1, [0; 16], "Alex".into(), tx, [0., 64., 0.]);
        p.hp = 1.;
        p.items.food = 3;
        p.items.exhaustion = 12.;
        p.items.saturation = 0.;
        p.sprint = true;
        let rules = WorldRules {
            hunger: false,
            damage: false,
            ..Default::default()
        };
        for now in [0, 5000, 10000] {
            assert_eq!(
                p.item_tick_with_rules(now, &Blocks::default(), &mut [], rules),
                0.
            );
        }
        assert_eq!(
            (p.hp, p.items.food, p.items.saturation, p.items.exhaustion),
            (20., 20, 20., 0.)
        );
        assert!(p.items.can_sprint() && p.sprint);
    }
    #[test]
    fn legacy_regen_costs_food_and_starvation_stops_at_one_hp() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(32);
        let mut p = Player::new(1, [0; 16], "test".into(), tx, [0., 64., 0.]);
        let blocks = Blocks::default();
        p.hp = 18.;
        p.item_tick(0, &blocks, &mut []);
        p.item_tick(3999, &blocks, &mut []);
        assert_eq!(p.hp, 18.);
        p.item_tick(4000, &blocks, &mut []);
        assert_eq!(p.hp, 19.);
        assert_eq!(p.items.exhaustion, 3.);
        p.items.food = 0;
        p.items.saturation = 0.;
        p.hp = 1.5;
        assert_eq!(p.item_tick(8000, &blocks, &mut []), 0.5);
        p.hp = 1.;
        assert_eq!(p.item_tick(12000, &blocks, &mut []), 0.);
    }
    #[test]
    fn saturation_is_spent_before_food() {
        let mut s = State {
            exhaustion: 8.,
            saturation: 0.5,
            ..Default::default()
        };
        assert!(s.spend_exhaustion(0));
        assert_eq!((s.saturation, s.food), (0., 20));
        assert!(!s.spend_exhaustion(49));
        assert!(s.spend_exhaustion(50));
        assert_eq!((s.saturation, s.food), (0., 19));
        assert!(!s.spend_exhaustion(100));
    }
    #[test]
    fn breath_depletes_before_damage_and_recovers_gradually() {
        let mut state = State::default();
        for _ in 0..319 {
            assert_eq!(state.breathe(true), 0.);
        }
        assert_eq!(state.breathe(true), 2.);
        assert_eq!(state.air, 0);
        assert_eq!(state.breathe(false), 0.);
        assert_eq!(state.air, 4);
        for _ in 0..100 {
            state.breathe(false);
        }
        assert_eq!(state.air, 300);
    }
    #[test]
    fn lava_ticks_and_water_extinguishes() {
        let mut s = State::default();
        assert_eq!(s.burn(100, false, true, false), 4.);
        assert_eq!(s.burn(599, false, true, false), 0.);
        assert_eq!(s.burn(600, false, true, false), 4.);
        assert_eq!(s.burn(1100, false, false, false), 1.);
        assert_eq!(s.burn(1200, true, false, false), 0.);
        assert_eq!(s.burn(3000, false, false, false), 0.);
        assert_eq!(s.burn(4000, false, false, true), 1.);
        assert_eq!(s.burn(12000, false, false, false), 0.);
    }
    #[test]
    fn food_and_sprint_rules() {
        assert_eq!(nutrition(Item::CookedBeef), Some((8, 12.8)));
        assert_eq!(nutrition(Item::Stone), None);
        let mut s = State {
            food: 6,
            ..Default::default()
        };
        assert!(!s.can_sprint());
        s.food = 7;
        assert!(s.can_sprint());
        s.travel([3., 0., 4.], true, true);
        assert_eq!(s.exhaustion, 0.5);
    }
    #[test]
    fn charge_caps_and_rejects_taps() {
        assert!(charge(100) < 0.1);
        assert!(charge(500) > 0.4);
        assert_eq!(charge(1000), 1.);
        assert_eq!(charge(4000), 1.);
    }
    #[test]
    fn absorption_consumed_first() {
        let mut s = State {
            hearts: 4.,
            ..Default::default()
        };
        assert_eq!(s.absorb(2.5), 0.);
        assert_eq!(s.absorb(3.), 1.5);
        assert_eq!(s.absorb(3.), 3.);
    }
    #[test]
    fn active_hand_controls_blocking() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(32);
        let mut p = Player::new(1, [0; 16], "item".into(), tx, [0., 64., 0.]);
        p.pending = false;
        for (item, blocks) in [
            (Item::DiamondSword, true),
            (Item::Shield, true),
            (Item::Bow, false),
        ] {
            assert!(p.inventory.replace_hand(1, Stack::new(item, 1)));
            p.items.active = Some(Action {
                item,
                hand: 1,
                slot: p.inventory.selected_slot(),
                start: 0,
            });
            assert_eq!(p.blocking(), blocks);
            p.inventory.swap_hands();
            assert!(!p.blocking());
            p.inventory.swap_hands();
            p.cancel_use();
            assert!(!p.blocking());
        }
        assert!(hand(&mut &[2][..]).is_err());
    }
    #[test]
    fn switching_between_identical_swords_invalidates_blocking() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(32);
        let mut p = Player::new(1, [0; 16], "item".into(), tx, [0., 64., 0.]);
        p.pending = false;
        p.inventory.sword();
        p.items.active = Some(Action {
            item: Item::DiamondSword,
            hand: 0,
            slot: 0,
            start: 0,
        });
        assert!(p.blocking());
        p.inventory.select(1).unwrap();
        p.inventory
            .replace_hand(0, Stack::new(Item::DiamondSword, 1));
        assert!(!p.blocking());
        p.item_tick(50, &Blocks::default(), &mut []);
        assert!(!p.using_item());
    }

    #[test]
    fn milk_consumes_once_and_clears_all_live_potion_timers() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(64);
        let mut p = Player::new(1, [0; 16], "Milk".into(), tx, [0., 64., 0.]);
        p.pending = false;
        p.inventory.replace_hand(1, Stack::new(Item::MilkBucket, 1));
        p.splash(Item::SplashPoison, 0, 1.);
        p.splash(Item::SplashSpeed, 0, 1.);
        p.items.regen = 10_000;
        p.items.golden = 10_000;
        p.items.hearts = 4.;
        p.items.active = Some(Action {
            item: Item::MilkBucket,
            hand: 1,
            slot: 0,
            start: 0,
        });
        let blocks = Blocks::default();
        p.item_tick(CONSUME_MS - 1, &blocks, &mut []);
        assert_eq!(p.inventory.held(1).item, Item::MilkBucket);
        assert!(p.items.swift > 0 && p.items.poison > 0);
        p.item_tick(CONSUME_MS, &blocks, &mut []);
        p.item_tick(CONSUME_MS + 50, &blocks, &mut []);
        assert_eq!(p.inventory.held(1), Stack::new(Item::Bucket, 1));
        assert_eq!(
            (
                p.items.swift,
                p.items.poison,
                p.items.regen,
                p.items.golden,
                p.items.hearts
            ),
            (0, 0, 0, 0, 0.)
        );
        assert!(!p.using_item());
    }

    #[test]
    fn stew_finishes_once_and_returns_bowl() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(32);
        let mut p = Player::new(1, [0; 16], "item".into(), tx, [0., 64., 0.]);
        p.pending = false;
        p.items.food = 12;
        p.inventory
            .replace_hand(0, Stack::new(Item::MushroomStew, 1));
        p.items.active = Some(Action {
            item: Item::MushroomStew,
            hand: 0,
            slot: 0,
            start: 10,
        });
        let blocks = Blocks::default();
        p.item_tick(1609, &blocks, &mut []);
        assert_eq!(p.items.food, 12);
        p.item_tick(1610, &blocks, &mut []);
        p.item_tick(1650, &blocks, &mut []);
        assert_eq!(p.items.food, 18);
        assert_eq!(p.inventory.held(0), Stack::new(Item::Bowl, 1));
        assert!(!p.using_item());
    }

    #[test]
    fn golden_apple_regenerates_four_and_caps_absorption() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(32);
        let mut p = Player::new(1, [0; 16], "item".into(), tx, [0., 64., 0.]);
        p.pending = false;
        p.hp = 10.;
        p.items.food = 8;
        p.inventory
            .replace_hand(0, Stack::new(Item::GoldenApple, 1));
        p.items.active = Some(Action {
            item: Item::GoldenApple,
            hand: 0,
            slot: 0,
            start: 0,
        });
        let blocks = Blocks::default();
        p.item_tick(1600, &blocks, &mut []);
        assert_eq!(p.items.hearts, 4.);
        p.item_tick(2849, &blocks, &mut []);
        assert_eq!(p.hp, 10.);
        p.item_tick(2850, &blocks, &mut []);
        assert_eq!(p.hp, 11.);
        p.item_tick(6600, &blocks, &mut []);
        assert_eq!(p.hp, 14.);
        p.item_tick(121600, &blocks, &mut []);
        assert_eq!((p.hp, p.items.hearts), (14., 0.));
    }
    #[test]
    fn fire_aspect_refresh_does_not_postpone_damage() {
        let mut s = State::default();
        s.ignite(100, 2);
        s.ignite(900, 1);
        assert_eq!(s.burning_until, 8100);
        assert_eq!(s.burn(1099, false, false, false), 0.);
        assert_eq!(s.burn(1100, false, false, false), 1.);
        assert_eq!(s.burn(1110, true, false, false), 0.);
        assert_eq!(s.burn(2100, false, false, false), 0.);
    }
}
