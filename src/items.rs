//! Authoritative item use and status timers. All timestamps are server milliseconds.
use super::*;
use crate::blocks::Medium;
use crate::stack::{Item, Stack};

fn nutrition(item: Item) -> Option<(i32, f32)> {
    Some(match item {
        Item::GoldenApple => (4, 9.6),
        Item::Bread => (5, 6.),
        Item::Apple => (4, 2.4),
        Item::CookedBeef | Item::CookedPorkchop => (8, 12.8),
        Item::Carrot => (3, 3.6),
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
    item: Item,
    start: u64,
}

pub(super) struct State {
    active: Option<Action>,
    pub(super) food: i32,
    pub(super) saturation: f32,
    pub(super) exhaustion: f32,
    next_food: u64,
    next_heal: u64,
    next_starve: u64,
    air: i32,
    next_burn: u64,
    burning_until: u64,
    flame_flags: u8,
    workbench_world: Option<String>,
    next_throw: u64,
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
            active: None,
            food: 20,
            saturation: 5.,
            exhaustion: 0.,
            next_food: 0,
            next_heal: 0,
            next_starve: 0,
            air: 300,
            next_burn: 0,
            burning_until: 0,
            flame_flags: 0,
            workbench_world: None,
            next_throw: 0,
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
    pub(super) fn blocking(&self) -> bool {
        self.active
            .is_some_and(|a| a.item == Item::Shield || a.item.is_sword())
    }
    pub(super) fn can_sprint(&self) -> bool {
        self.food > 6
    }
    fn spend_exhaustion(&mut self, now: u64) -> bool {
        if now < self.next_food || self.exhaustion < 4. {
            return false;
        }
        self.next_food = now + 50;
        self.exhaustion -= 4.;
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
        if !ground {
            return;
        }
        if delta[1] > 0. {
            self.exhaustion += if sprint { 0.2 } else { 0.05 }
        } else {
            self.exhaustion += (if sprint { 0.1 } else { 0.01 }) * delta[0].hypot(delta[2]) as f32;
        }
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
fn hand(r: &mut &[u8]) -> io::Result<i32> {
    match int(r)? {
        h @ 0..=1 => Ok(h),
        _ => Err(invalid()),
    }
}
impl Player {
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
        if !strength.is_finite() || strength <= 0. {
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
    fn release_bow(&mut self, now: u64, rt: &mut Runtime) {
        if let Some(a) = self.items.active.take() {
            let stack = self.inventory.held(a.hand);
            let power = charge(now.saturating_sub(a.start));
            if a.item == Item::Bow
                && stack.item == Item::Bow
                && power >= 0.1
                && self.inventory.take_arrow()
            {
                self.inventory.damage(a.hand, 1);
                self.launch(stack, power, rt);
            }
        }
    }
    fn use_held(&mut self, h: i32, now: u64, rt: &mut Runtime) -> bool {
        if self.items.active.is_some() {
            return false;
        }
        let stack = self.inventory.held(h);
        let item = stack.item;
        match item {
            _ if nutrition(item).is_some()
                && self.items.food >= 20
                && item != Item::GoldenApple =>
            {
                return false;
            }
            _ if nutrition(item).is_some()
                || item.is_sword()
                || matches!(item, Item::Bow | Item::Shield) =>
            {
                self.items.active = Some(Action {
                    item,
                    hand: h,
                    start: now,
                });
                return false;
            }
            _ if item.armor_slot().is_some() => return self.inventory.equip(h),
            Item::FishingRod => {
                if now >= self.items.next_throw {
                    self.items.next_throw = now + 150;
                    self.launch(stack, 1., rt);
                    self.inventory.damage(h, 1);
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
                    && self.inventory.consume(h, 1)
                {
                    self.items.next_throw = now + 100;
                    if item == Item::EnderPearl {
                        self.items.next_pearl = now + 1000;
                    }
                    self.launch(Stack::new(item, 1), 1., rt);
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
        if self.world == "spawn" || self.using_item() {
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
                    self.inventory.click(body)?
                } else {
                    self.items.workbench_world = None;
                    self.inventory.close()
                };
                for stack in dropped {
                    self.drop_stack(stack, rt);
                }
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
                self.inventory.select(slot)?;
                rt.blocks.cancel(self.id);
                self.items.active = None;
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
                        .filter(|p| p.world == self.world)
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
                    let allowed = self.world != "spawn"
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
                    if let Some(change) = rt.blocks.interact(
                        &self.world,
                        &packet,
                        self.pos,
                        allowed,
                        held,
                        &occupied,
                        self.id,
                        now,
                    )? {
                        self.batch(change.reply);
                        self.broadcast(others, change.broadcast);
                        if table {
                            let frames = self.inventory.open_workbench();
                            if self.inventory.is_open() {
                                self.inventory.set_workbench_origin(clicked);
                                self.items.workbench_world = Some(self.world.clone());
                            }
                            self.batch(frames);
                        } else if change.placed {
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
                            self.items.exhaustion += 0.025;
                            if held.is_pickaxe() {
                                self.inventory.damage(0, 1);
                            }
                            if let Some(item) = change.drop_item {
                                self.collect_or_drop(item, rt);
                            }
                            sync = true;
                        } else if kind == 66 && held.is_placeable() {
                            sync = true;
                        }
                    }
                } else {
                    let _pos_dir = bytes::<9>(&mut r)?;
                    let sequence = int(&mut r)?;
                    if sequence < 0 || !r.is_empty() {
                        return Err(invalid());
                    }
                    if sequence > 0 {
                        self.emit(ack(sequence));
                    }
                    if matches!(op, 4 | 5 | 8) && rt.plugins.event(9, self.id, kind, op) & 1 != 0 {
                        self.batch(self.inventory.resync());
                        return Ok(true);
                    }
                    rt.blocks.cancel(self.id);
                    // Protocol 779 added CHANGE_DESTROY_DIRECTION and CANCEL_USE_ITEM.
                    match op {
                        4 | 5 => {
                            let stack = self.inventory.take_drop(op == 4);
                            if !stack.is_empty() {
                                self.drop_stack(stack, rt);
                            }
                        }
                        6 => self.release_bow(now, rt),
                        7 => (),
                        8 => self.inventory.swap_hands(),
                        9 => return Ok(true),
                        _ => return Err(invalid()),
                    }
                    self.items.active = None;
                }
            }
            67 => {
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
                    || rt.plugins.event(8, self.id, item.id(), kind) & 1 != 0
                {
                    self.emit(self.use_flags());
                } else if matches!(item, Item::Bucket | Item::WaterBucket | Item::LavaBucket) {
                    self.bucket(h, item, others, rt);
                } else {
                    sync = self.use_held(h, now, rt);
                }
            }
            _ => unreachable!(),
        }
        if sync {
            self.sync_items(others);
        }
        if old != self.items.active.is_some() {
            self.emit(self.use_flags());
            self.broadcast(others, vec![self.use_flags()]);
        }
        Ok(true)
    }
    fn finish_food(&mut self, a: Action, now: u64) {
        let Some((food, saturation)) = nutrition(a.item) else {
            return;
        };
        if !self.inventory.consume(a.hand, 1) {
            return;
        }
        let apple = a.item == Item::GoldenApple;
        self.items.food = (self.items.food + food).min(20);
        self.items.saturation = (self.items.saturation + saturation).min(self.items.food as f32);
        if apple {
            self.items.regen = now + 5000;
            self.items.next_regen = now + 1250;
            self.items.golden = now + 120000;
            self.items.hearts = 4.;
            self.effect(9, 1, 100);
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
        let damage = self
            .items
            .burn(now, wet, touches(Medium::Lava), touches(Medium::Fire));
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
    pub(super) fn item_tick(&mut self, now: u64, blocks: &Blocks, others: &mut [Player]) -> f32 {
        if let Some(a) = self.items.active {
            if self.inventory.held(a.hand).item != a.item {
                self.items.active = None;
                self.emit(self.use_flags());
            } else if nutrition(a.item).is_some() && now.saturating_sub(a.start) >= 1600 {
                self.items.active = None;
                self.finish_food(a, now);
                self.emit(self.use_flags());
            }
        }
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
        if self.items.regen != 0
            && now >= self.items.next_regen
            && self.items.next_regen <= self.items.regen
        {
            self.hp = (self.hp + 1.).min(20.);
            self.items.next_regen += 1250;
        }
        if self.items.spend_exhaustion(now) {
            self.emit(self.vitals());
        }
        if self.sprint && !self.items.can_sprint() {
            self.sprint = false;
            self.emit(visuals::speed(self.id, false, self.items.speed()));
            self.broadcast(others, vec![visuals::pose(self.id, self.sneak, false)]);
        }
        if self.hp >= 20. || self.items.food < 18 || self.items.next_heal == 0 {
            self.items.next_heal = now + 4000;
        } else if now >= self.items.next_heal {
            self.items.next_heal = now + 4000;
            self.hp = (self.hp + 1.).min(20.);
            self.items.exhaustion += 3.;
        }
        if self.hp != old {
            self.emit(self.vitals());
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
        }
        damage
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
        let mut s = State::default();
        for (item, blocks) in [
            (Item::DiamondSword, true),
            (Item::Shield, true),
            (Item::Bow, false),
        ] {
            s.active = Some(Action {
                item,
                hand: 1,
                start: 0,
            });
            assert_eq!(s.blocking(), blocks);
        }
        assert!(hand(&mut &[2][..]).is_err());
    }
}
