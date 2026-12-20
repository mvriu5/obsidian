//! Block inventories. The server owns the slots, cursor and furnace clocks.
//! Client predictions never become authoritative item data.
#[path = "hoppers.rs"]
mod hoppers;
use super::*;
use crate::{
    inventory::{Drag, same, split, transfer, validate_predictions},
    stack::{Item, SavedStack, Stack},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs};

const MENU: u8 = 73;
const PATH: &str = "worlds/containers.json";
type Cell = [i32; 3];
type Key = (String, Cell);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    Chest,
    Hopper,
    Furnace,
    Anvil,
}
impl Kind {
    fn of(item: Item) -> Option<Self> {
        match item {
            Item::Chest => Some(Self::Chest),
            Item::Hopper => Some(Self::Hopper),
            Item::Furnace => Some(Self::Furnace),
            Item::Anvil => Some(Self::Anvil),
            _ => None,
        }
    }
    fn slots(self) -> usize {
        match self {
            Self::Chest => 27,
            Self::Hopper => 5,
            Self::Anvil | Self::Furnace => 3,
        }
    }
    fn screen(self, paired: bool) -> Packet {
        let (id, title) = match self {
            Self::Chest if paired => (5, "Large Chest"),
            Self::Chest => (2, "Chest"),
            Self::Hopper => (17, "Item Hopper"),
            Self::Furnace => (15, "Furnace"),
            Self::Anvil => (9, "Repair & Name"),
        };
        let mut b = vec![MENU, id, 8, 0, title.len() as u8];
        b.extend(title.as_bytes());
        (61, b)
    }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
struct Heat {
    burn: u16,
    capacity: u16,
    cook: u16,
}
#[derive(Clone)]
struct Contents {
    kind: Kind,
    slots: Vec<Stack>,
    heat: Heat,
    revision: u64,
    cooldown: u8,
    // Not persisted. A replacement at the same coordinate invalidates old viewers.
    generation: u64,
}
#[derive(Serialize, Deserialize)]
struct Record {
    world: String,
    cell: Cell,
    kind: Kind,
    slots: Vec<Option<SavedStack>>,
    heat: Heat,
    #[serde(default)]
    cooldown: u8,
}
#[derive(Clone, Default)]
pub(super) struct Store(BTreeMap<Key, Contents>);
fn bad(e: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}
impl Store {
    pub(super) fn clone_world(&mut self, source: &str, dest: &str) {
        let copy: Vec<_> = self
            .0
            .iter()
            .filter(|((w, _), _)| w == source)
            .map(|((_, cell), v)| ((dest.to_owned(), *cell), v.clone()))
            .collect();
        self.0.extend(copy);
    }
    pub(super) fn remove_cells(
        &mut self,
        world: &str,
        cells: &std::collections::BTreeSet<[i32; 3]>,
    ) {
        self.0.retain(|(w, c), _| w != world || !cells.contains(c));
    }

    pub(super) fn remove(&mut self, world: &str) {
        self.0.retain(|(w, _), _| w != world)
    }
    pub(super) fn remove_region(&mut self, world: &str, rx: i32, rz: i32) {
        self.0.retain(|(w, [x, _, z]), _| {
            w != world || x.div_euclid(512) != rx || z.div_euclid(512) != rz
        })
    }
    pub(super) fn load() -> io::Result<Self> {
        match fs::read(PATH) {
            Ok(bytes) => Self::decode(&bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let records: Vec<Record> = serde_json::from_slice(bytes)?;
        let mut store = Self::default();
        for r in records {
            if r.slots.len() != r.kind.slots()
                || r.heat.cook >= 200
                || r.heat.burn > r.heat.capacity
                || r.heat.capacity > 20000
                || r.world.is_empty()
                || !(64..320).contains(&r.cell[1])
            {
                return Err(invalid());
            }
            let mut c = Contents::new(r.kind);
            c.cooldown = r.cooldown;
            c.heat = r.heat;
            for (dst, saved) in c.slots.iter_mut().zip(r.slots) {
                if let Some(s) = saved {
                    *dst = s.restore().map_err(bad)?;
                }
            }
            if c.kind == Kind::Anvil && !c.slots[2].is_empty() {
                return Err(invalid());
            }
            if store.0.insert((r.world, r.cell), c).is_some() {
                return Err(invalid());
            }
        }
        Ok(store)
    }
    pub(super) fn encode(&self) -> io::Result<Vec<u8>> {
        let mut records = Vec::new();
        for ((world, cell), c) in &self.0 {
            if c.heat.burn == 0 && c.cooldown == 0 && c.slots.iter().all(|s| s.is_empty()) {
                continue;
            }
            let slots = c
                .slots
                .iter()
                .map(|&s| (!s.is_empty()).then(|| SavedStack::snapshot(s)).transpose())
                .collect::<Result<Vec<_>, _>>()
                .map_err(bad)?;
            records.push(Record {
                world: world.clone(),
                cell: *cell,
                kind: c.kind,
                slots,
                heat: c.heat,
                cooldown: c.cooldown,
            });
        }
        Ok(serde_json::to_vec(&records)?)
    }
}
fn smelt(item: Item) -> Option<Item> {
    use Item::*;
    Some(match item {
        Sand => Glass,
        Cobblestone => Stone,
        IronOre => IronIngot,
        GoldOre => GoldIngot,
        CopperOre => CopperIngot,
        DiamondOre => Diamond,
        CoalOre => Coal,
        _ if item.name().ends_with("_log") => Charcoal,
        _ => return crate::recipes::smelt(item),
    })
}
fn fuel(item: Item) -> u16 {
    use Item::*;
    match item {
        Coal | Charcoal => 1600,
        CoalBlock => 16000,
        LavaBucket => 20000,
        Stick => 100,
        _ if item.name().ends_with("_log") || item.name().ends_with("_planks") => 300,
        _ if item.name().starts_with("wooden_") => 200,
        _ => 0,
    }
}
fn property(index: u16, value: u16) -> Packet {
    let mut b = vec![MENU];
    b.extend(index.to_be_bytes());
    b.extend(value.to_be_bytes());
    (20, b)
}
impl Contents {
    fn new(kind: Kind) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            generation: NEXT.fetch_add(1, Relaxed),
            cooldown: 0,
            kind,
            slots: vec![Stack::default(); kind.slots()],
            heat: Heat::default(),
            revision: 0,
        }
    }
    fn accepts(&self, slot: usize, item: Item) -> bool {
        if slot >= self.slots.len() || matches!(self.kind, Kind::Chest | Kind::Hopper) {
            return true;
        }
        if slot == 2 {
            return false;
        }
        if item == Item::Air || self.kind == Kind::Anvil {
            return true;
        }
        if slot == 0 {
            smelt(item).is_some()
        } else {
            fuel(item) > 0
        }
    }
    fn furnace(&mut self) {
        if self.kind != Kind::Furnace {
            return;
        }
        self.heat.burn = self.heat.burn.saturating_sub(1);
        let Some(result) = smelt(self.slots[0].item) else {
            self.heat.cook = 0;
            return;
        };
        let out = self.slots[2];
        if !out.is_empty() && (!same(out, Stack::new(result, 1)) || out.count >= out.max_stack()) {
            self.heat.cook = 0;
            return;
        }
        if self.heat.burn == 0 {
            let ticks = fuel(self.slots[1].item);
            if ticks == 0 {
                self.heat.cook = self.heat.cook.saturating_sub(2);
                return;
            }
            let spent = split(&mut self.slots[1], 1);
            if spent.item == Item::LavaBucket {
                self.slots[1] = Stack::new(Item::Bucket, 1);
            }
            self.heat.capacity = ticks;
            self.heat.burn = ticks;
            self.revision += 1;
        }
        self.heat.cook += 1;
        if self.heat.cook >= 200 {
            split(&mut self.slots[0], 1);
            self.slots[2] = Stack::new(result, out.count + 1);
            self.heat.cook = 0;
            self.revision += 1;
        }
    }
    fn properties(&self) -> Vec<Packet> {
        [self.heat.burn, self.heat.capacity, self.heat.cook, 200]
            .into_iter()
            .enumerate()
            .map(|(i, v)| property(i as u16, v))
            .collect()
    }
    // The preview is never stored, dropped or serialized.
    fn preview(&self, name: Option<&str>) -> Stack {
        let first = self.slots[0];
        let second = self.slots[1];
        if first.is_empty() {
            return Stack::default();
        }
        let mut out = first;
        if !second.is_empty() {
            let limit = first.item.durability();
            if limit == 0 {
                return Stack::default();
            }
            if second.item == first.item {
                out.repair(limit - second.damage + limit * 12 / 100);
                out.merge_enchantments(second);
            } else {
                let prefix = first.item.name().split('_').next().unwrap_or("");
                let repair = matches!(
                    (prefix, second.item),
                    ("iron", Item::IronIngot)
                        | ("golden", Item::GoldIngot)
                        | ("diamond", Item::Diamond)
                        | ("copper", Item::CopperIngot)
                        | ("stone", Item::Cobblestone)
                        | ("wooden", Item::OakPlanks)
                );
                if !repair || !out.repair(limit.div_ceil(4)) {
                    return Stack::default();
                }
            }
        }
        if let Some(label) = name {
            out = out.with_name(label)
        }
        if out == first { Stack::default() } else { out }
    }
}

pub(super) struct Window {
    drag: Option<Drag>,
    partner: Option<Key>,
    partner_seen: u64,
    generations: [u64; 2],
    heat: Heat,
    key: Key,
    kind: Kind,
    seen: u64,
    state: i32,
    name: Option<String>,
}
impl Window {
    fn new(key: Key, kind: Kind) -> Self {
        Self {
            drag: None,
            partner: None,
            partner_seen: 0,
            generations: [0; 2],
            heat: Heat::default(),
            key,
            kind,
            seen: 0,
            state: 0,
            name: None,
        }
    }
    fn bind(&mut self, store: &mut Store) -> bool {
        for (i, key) in std::iter::once(&self.key)
            .chain(self.partner.iter())
            .enumerate()
        {
            let c = store
                .0
                .entry(key.clone())
                .or_insert_with(|| Contents::new(self.kind));
            if c.kind != self.kind {
                return false;
            }
            self.generations[i] = c.generation;
        }
        true
    }

    fn same_blocks(&self, store: &Store) -> bool {
        std::iter::once(&self.key)
            .chain(self.partner.iter())
            .enumerate()
            .all(|(i, key)| {
                store
                    .0
                    .get(key)
                    .is_some_and(|c| c.kind == self.kind && self.generations[i] == c.generation)
            })
    }

    fn stale(&self, store: &Store) -> bool {
        store
            .0
            .get(&self.key)
            .is_none_or(|c| c.revision != self.seen)
            || self.partner.as_ref().is_some_and(|key| {
                store
                    .0
                    .get(key)
                    .is_none_or(|c| c.revision != self.partner_seen)
            })
    }

    // Both halves stay in the store, including while a viewer is online. The
    // contiguous menu is a temporary projection, never a third inventory.
    fn joined(&self, store: &Store) -> Contents {
        let mut c = store.0[&self.key].clone();
        if let Some(key) = &self.partner {
            c.slots.extend_from_slice(&store.0[key].slots);
        }
        c
    }

    fn sync_store(&mut self, store: &Store, inv: &Inventory) -> Vec<Packet> {
        if self.stale(store) || self.state != inv.state_id() {
            self.drag = None;
        }
        if let Some(key) = &self.partner {
            self.partner_seen = store.0[key].revision;
            let c = self.joined(store);
            self.sync(&c, inv)
        } else {
            self.sync(&store.0[&self.key], inv)
        }
    }

    fn apply(&mut self, store: &mut Store, inv: &mut Inventory, request: Click, xp: i32) -> i32 {
        if !self.same_blocks(store) || self.stale(store) {
            self.drag = None;
            // Advance the viewer's state before resync. Queued packets for the
            // previous contents must also fail once the first one was rejected.
            inv.changed();
            return 0;
        }
        if self.partner.is_none() {
            return store
                .0
                .get_mut(&self.key)
                .map_or(0, |c| click(c, self, inv, request, xp));
        }
        let mut projected = self.joined(store);
        let cost = click(&mut projected, self, inv, request, xp);
        for (key, half) in std::iter::once(&self.key)
            .chain(self.partner.iter())
            .zip(projected.slots.as_chunks::<27>().0.iter())
        {
            // The simulation thread is the sole writer until this click completes.
            if let Some(c) = store.0.get_mut(key)
                && c.slots.as_slice() != half
            {
                c.slots.copy_from_slice(half);
                c.revision += 1;
            }
        }
        cost
    }

    fn valid(&self, p: &Player, rt: &Runtime) -> bool {
        let (world, cell) = &self.key;
        !p.dead
            && !p.closed
            && p.world == *world
            && p.menu == 0
            && cell
                .iter()
                .zip(p.pos)
                .map(|(&i, v)| (f64::from(i) + 0.5 - v).powi(2))
                .sum::<f64>()
                <= 64.
            && rt.blocks.material(world, *cell).and_then(Kind::of) == Some(self.kind)
            && self.same_blocks(&rt.containers)
            && (self.kind != Kind::Chest
                || rt.blocks.chest_pair(world, *cell)
                    == self.partner.as_ref().map(|(_, other)| [*cell, *other]))
    }
    fn sync(&mut self, c: &Contents, inv: &Inventory) -> Vec<Packet> {
        self.heat = c.heat;
        self.seen = c.revision;
        self.state = inv.state_id();
        let mut b = vec![MENU];
        var(&mut b, self.state);
        var(&mut b, (c.slots.len() + 36) as i32);
        let mut preview = Stack::default();
        for (i, s) in c.slots.iter().enumerate() {
            if i == 2 && self.kind == Kind::Anvil {
                preview = c.preview(self.name.as_deref());
                preview.encode(&mut b)
            } else {
                s.encode(&mut b)
            }
        }
        for s in inv.player_slots() {
            s.encode(&mut b)
        }
        inv.cursor().encode(&mut b);
        let mut out = vec![(19, b)];
        match self.kind {
            Kind::Furnace => out.extend(c.properties()),
            Kind::Anvil => out.push(property(0, u16::from(!preview.is_empty()))),
            Kind::Chest | Kind::Hopper => (),
        }
        out
    }
}
// Deduct one experience level, retaining the fractional bar progress.
fn level_cost(total: i32) -> i32 {
    let mut left = total;
    let mut previous = 0;
    for i in 0.. {
        let span = match i {
            0..=15 => 2 * i + 7,
            16..=30 => 5 * i - 38,
            _ => 9 * i - 158,
        };
        if left < span {
            return previous + left - left * previous / span;
        }
        previous = span;
        left -= span;
    }
    unreachable!()
}
#[derive(Clone, Copy)]
struct Click {
    state: i32,
    slot: i16,
    button: u8,
    mode: i32,
}
impl Click {
    fn parse(mut r: &[u8], size: usize) -> io::Result<Self> {
        let state = int(&mut r)?;
        let slot = i16::from_be_bytes(bytes(&mut r)?);
        let [button] = bytes(&mut r)?;
        let mode = int(&mut r)?;
        validate_predictions(r, size)?;
        Ok(Self {
            state,
            slot,
            button,
            mode,
        })
    }
}
fn pickup(cell: &mut Stack, hand: &mut Stack, right: bool, accepts: bool) {
    if hand.is_empty() {
        let count = if right {
            cell.count.div_ceil(2)
        } else {
            u8::MAX
        };
        *hand = split(cell, count);
    } else if accepts {
        if cell.is_empty() || same(*cell, *hand) {
            transfer(hand, cell, if right { 1 } else { u8::MAX });
        } else {
            std::mem::swap(cell, hand);
        }
    } else if same(*cell, *hand) {
        transfer(cell, hand, u8::MAX);
    }
}
fn cell_mut<'a>(c: &'a mut Contents, inv: &'a mut Inventory, slot: usize) -> &'a mut Stack {
    let n = c.slots.len();
    if slot < n {
        &mut c.slots[slot]
    } else {
        &mut inv.player_slots_mut()[slot - n]
    }
}

fn click(c: &mut Contents, w: &mut Window, inv: &mut Inventory, request: Click, xp: i32) -> i32 {
    if request.state != w.state || w.state != inv.state_id() || c.revision != w.seen {
        w.drag = None;
        return 0;
    }
    let slot = request.slot as usize;
    let n = c.slots.len();
    let mut spread = None;
    if request.mode == 5 {
        let target = if slot < n + 36 {
            Some((
                slot,
                *cell_mut(c, inv, slot),
                c.accepts(slot, inv.cursor().item),
            ))
        } else if request.slot == -999 {
            None
        } else {
            w.drag = None;
            return 0;
        };
        spread = Drag::update(&mut w.drag, request.button, target, inv.cursor());
        if spread.is_none() {
            return 0;
        }
    } else {
        w.drag = None;
    }
    if spread.is_none() && slot >= n + 36 {
        return 0;
    }
    if matches!(request.mode, 1 | 2) && !inv.cursor().is_empty() {
        return 0;
    }
    if request.mode == 2 {
        if !matches!(request.button, 0..=8 | 40)
            || (slot == 2 && matches!(c.kind, Kind::Anvil | Kind::Furnace))
        {
            return 0;
        }
        let offhand = request.button == 40;
        let hotbar = 27 + usize::from(request.button);
        let mut other = if offhand {
            inv.held(1)
        } else {
            inv.player_slots()[hotbar]
        };
        if !c.accepts(slot, other.item) {
            return 0;
        }
        if slot < n {
            if c.slots[slot] == other {
                return 0;
            }
            std::mem::swap(&mut other, &mut c.slots[slot]);
            if slot == 0 {
                w.name = None;
                c.heat.cook = 0;
            }
            c.revision += 1;
        } else {
            std::mem::swap(&mut other, &mut inv.player_slots_mut()[slot - n]);
        }
        if offhand {
            *inv.offhand_mut() = other;
        } else {
            inv.player_slots_mut()[hotbar] = other;
        }
        inv.changed();
        return 0;
    }
    if spread.is_none() && (!matches!(request.mode, 0 | 1 | 6) || request.button > 1) {
        return 0;
    }
    let shift = request.mode == 1;
    let before = c.slots.clone();
    let previous_cursor = inv.cursor();
    let first = c.slots[0];
    let mut cost = 0;
    if let Some((slots, amount)) = spread {
        let mut cursor = inv.cursor();
        for i in slots {
            transfer(&mut cursor, cell_mut(c, inv, i), amount);
        }
        *inv.cursor_mut() = cursor;
    } else if request.mode == 6 {
        let mut cursor = inv.cursor();
        if cursor.is_empty() || !cell_mut(c, inv, slot).is_empty() {
            return 0;
        }
        for full in [false, true] {
            for index in 0..n + 36 {
                let i = if request.button == 1 {
                    n + 35 - index
                } else {
                    index
                };
                if i == 2 && c.kind == Kind::Anvil {
                    continue;
                }
                let s = cell_mut(c, inv, i);
                if same(*s, cursor) && (s.count == s.max_stack()) == full {
                    transfer(s, &mut cursor, u8::MAX);
                }
            }
        }
        *inv.cursor_mut() = cursor;
    } else if slot == 2 && c.kind == Kind::Anvil {
        let out = c.preview(w.name.as_deref());
        if out.is_empty() || xp < 7 {
            return 0;
        }
        if shift {
            let mut probe = inv.clone();
            if !probe.insert_from_container(out).is_empty() {
                return 0;
            }
            *inv = probe;
        } else {
            if !inv.cursor().is_empty() {
                return 0;
            }
            *inv.cursor_mut() = out;
        }
        c.slots[0] = Stack::default();
        split(&mut c.slots[1], 1);
        cost = level_cost(xp);
    } else if shift {
        if slot < n {
            c.slots[slot] = inv.insert_from_container(c.slots[slot]);
        } else {
            let from = &mut inv.player_slots_mut()[slot - n];
            for empty in [false, true] {
                for i in 0..n {
                    if !from.is_empty() && c.slots[i].is_empty() == empty && c.accepts(i, from.item)
                    {
                        transfer(from, &mut c.slots[i], u8::MAX)
                    }
                }
            }
        }
    } else {
        let mut cursor = inv.cursor();
        let allowed = c.accepts(slot, cursor.item);
        let cell = cell_mut(c, inv, slot);
        pickup(cell, &mut cursor, request.button == 1, allowed);
        *inv.cursor_mut() = cursor;
    }
    if c.slots[0] != first {
        w.name = None;
        if first.item != c.slots[0].item {
            c.heat.cook = 0;
        }
    }
    if c.slots != before {
        c.revision += 1;
    }
    if c.slots != before || inv.cursor() != previous_cursor || cost > 0 {
        inv.changed();
    }
    cost
}
impl Player {
    pub(super) fn break_container(&mut self, rt: &mut Runtime, cell: Cell) {
        if let Some(c) = rt.containers.0.remove(&(self.world.clone(), cell)) {
            for s in c.slots {
                if !s.is_empty() {
                    self.drop_stack(s, rt)
                }
            }
        }
    }
    pub(super) fn close_container(&mut self, rt: &mut Runtime) {
        let Some(w) = self.container.take() else {
            return;
        };
        if w.kind == Kind::Anvil
            && w.same_blocks(&rt.containers)
            && let Some(c) = rt.containers.0.remove(&w.key)
        {
            for s in c.slots {
                if s.is_empty() {
                    continue;
                }
                let rest = self.inventory.insert(s);
                if !rest.is_empty() {
                    self.drop_stack(rest, rt);
                }
            }
        }
        for s in self.inventory.close() {
            self.drop_stack(s, rt);
        }
        self.emit((18, vec![MENU]));
        self.batch(self.inventory.resync());
    }
    fn try_open(
        &mut self,
        others: &mut [Player],
        body: &[u8],
        rt: &mut Runtime,
    ) -> io::Result<bool> {
        if self.sneak || self.menu != 0 || self.inventory.is_open() || self.pending || !self.ready {
            return Ok(false);
        }
        let mut r = body;
        let hand = int(&mut r)?;
        if !matches!(hand, 0 | 1) {
            return Err(invalid());
        }
        let packed = i64::from_be_bytes(bytes(&mut r)?);
        let cell = [
            (packed >> 38) as i32,
            (packed << 52 >> 52) as i32,
            (packed << 26 >> 38) as i32,
        ];
        let Some(kind) = rt.blocks.material(&self.world, cell).and_then(Kind::of) else {
            return Ok(false);
        };
        let held = self.inventory.held(hand);
        let interaction = (66, body.to_vec());
        if let Some(change) = rt.blocks.interact(
            &self.world,
            &interaction,
            self.pos,
            false,
            held,
            &[],
            self.id,
            0,
        )? {
            self.batch(change.reply);
        }
        let key = (self.world.clone(), cell);
        if !rt.blocks.reachable(&self.world, self.pos, cell)
            || rt.plugins.event(8, self.id, held.item.id(), 66) & 1 != 0
            || (kind == Kind::Anvil
                && others
                    .iter()
                    .any(|a| a.container.as_ref().is_some_and(|w| w.key == key)))
        {
            self.batch(self.inventory.resync());
            return Ok(true);
        }
        self.cancel_use();
        self.close_workbench(rt);
        self.inventory.changed();
        let mut w = Window::new(key, kind);
        if kind == Kind::Chest
            && let Some([first, second]) = rt.blocks.chest_pair(&self.world, cell)
        {
            if first == second || ![first, second].contains(&cell) {
                return Ok(true);
            }
            w.key.1 = first;
            w.partner = Some((self.world.clone(), second));
        }
        if !w.bind(&mut rt.containers) {
            return Ok(true);
        }
        self.emit(kind.screen(w.partner.is_some()));
        self.batch(w.sync_store(&rt.containers, &self.inventory));
        self.container = Some(w);
        Ok(true)
    }

    pub(super) fn container_input(
        &mut self,
        others: &mut [Player],
        kind: i32,
        body: &[u8],
        rt: &mut Runtime,
    ) -> io::Result<bool> {
        if self.container.is_none() {
            if kind == 66 {
                return self.try_open(others, body, rt);
            }
            if matches!(kind, 18 | 19) && body.first() == Some(&MENU) {
                return Ok(true);
            }
            return Ok(false);
        }
        if !matches!(kind, 18 | 19 | 49) {
            return Ok(matches!(kind, 41 | 54 | 66 | 67));
        }
        let mut r = body;
        if kind != 49 && int(&mut r)? != i32::from(MENU) {
            return Ok(true);
        }
        if self.container.as_ref().is_some_and(|w| !w.valid(self, rt)) {
            self.close_container(rt);
            return Ok(true);
        }
        let cancel = rt.plugins.event(9, self.id, kind, 0) & 1 != 0;
        if kind == 19 && !cancel {
            self.close_container(rt);
            self.broadcast(others, vec![self.inventory.full_equipment(self.id)]);
            return Ok(true);
        }
        let Some(w) = &mut self.container else {
            return Ok(true);
        };
        let mut cost = 0;
        let mut packets = Vec::new();
        if cancel {
            w.drag = None;
            if kind == 19 {
                packets.push(w.kind.screen(w.partner.is_some()));
            }
        } else if kind == 49 {
            if w.kind != Kind::Anvil {
                return Ok(true);
            }
            let name = text(&mut r, 200)?;
            if !r.is_empty() || name.chars().any(char::is_control) {
                return Err(invalid());
            }
            w.name = Some(name.trim().to_owned());
            self.inventory.changed();
        } else {
            let count = if w.partner.is_some() {
                54
            } else {
                w.kind.slots()
            };
            let request = Click::parse(r, count + 36)?;
            cost = w.apply(&mut rt.containers, &mut self.inventory, request, self.xp);
            // Intermediate drag packets only update the gesture. Sending a
            // complete inventory here would interrupt the client's preview.
            if w.drag.is_some() {
                return Ok(true);
            }
        }
        if w.stale(&rt.containers) && w.state == self.inventory.state_id() {
            self.inventory.changed();
        }
        packets.extend(w.sync_store(&rt.containers, &self.inventory));
        if cost > 0 {
            self.gain(-cost);
        }
        self.batch(packets);
        self.broadcast(others, vec![self.inventory.full_equipment(self.id)]);
        Ok(true)
    }
}
pub(super) fn tick(players: &mut [Player], rt: &mut Runtime) {
    hoppers::tick(players, rt);
    for c in rt.containers.0.values_mut() {
        c.furnace();
    }
    for p in players.iter_mut() {
        let Some(w) = p.container.as_ref() else {
            continue;
        };
        if !w.valid(p, rt) {
            p.close_container(rt);
            continue;
        }
        let Some(w) = p.container.as_mut() else {
            continue;
        };
        let Some(c) = rt.containers.0.get(&w.key) else {
            continue;
        };
        if w.stale(&rt.containers) || p.inventory.state_id() != w.state {
            p.inventory.changed();
            let frames = w.sync_store(&rt.containers, &p.inventory);
            p.batch(frames);
        } else if c.kind == Kind::Furnace && w.heat != c.heat {
            w.heat = c.heat;
            p.batch(c.properties());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> Key {
        ("world".into(), [1, 64, -2])
    }
    fn partner() -> Key {
        ("world".into(), [2, 64, -2])
    }
    fn paired(store: &mut Store, inv: &Inventory) -> Window {
        let mut w = Window::new(key(), Kind::Chest);
        w.partner = Some(partner());
        assert!(w.bind(store));
        let frame = &w.sync_store(store, inv)[0];
        assert_eq!(frame.0, 19);
        let mut body = frame.1.as_slice();
        assert_eq!(int(&mut body).unwrap(), 73);
        assert_eq!(int(&mut body).unwrap(), inv.state_id());
        assert_eq!(int(&mut body).unwrap(), 90);
        w
    }

    #[test]
    fn two_viewers_cannot_take_the_same_stack_or_replay_a_stale_click() {
        let mut store = Store::default();
        let mut a = Inventory::default();
        let mut b = Inventory::default();
        let mut wa = paired(&mut store, &a);
        store.0.get_mut(&partner()).unwrap().slots[26] = Stack::new(Item::Diamond, 7);
        let mut wb = paired(&mut store, &b);
        let req = Click {
            state: wa.state,
            slot: 53,
            button: 0,
            mode: 0,
        };
        wa.apply(&mut store, &mut a, req, 0);
        assert_eq!(a.cursor(), Stack::new(Item::Diamond, 7));
        assert!(store.0[&partner()].slots[26].is_empty());
        assert!(wb.stale(&store));
        wb.apply(&mut store, &mut b, req, 0);
        assert!(b.cursor().is_empty());
        wb.sync_store(&store, &b);
        assert_ne!(wb.state, req.state);
        let other = store.0.get_mut(&partner()).unwrap();
        other.slots[26] = Stack::new(Item::Coal, 1);
        other.revision += 1;
        wb.sync_store(&store, &b);
        wb.apply(&mut store, &mut b, req, 0);
        assert_eq!(store.0[&partner()].slots[26], Stack::new(Item::Coal, 1));
        assert!(b.cursor().is_empty());
    }

    #[test]
    fn shift_transfer_spans_halves_and_each_half_survives_separately() {
        let mut store = Store::default();
        let mut inv = Inventory::default();
        let mut w = paired(&mut store, &inv);
        let first = store.0.get_mut(&key()).unwrap();
        first.slots.fill(Stack::new(Item::Stone, 64));
        first.slots[26].count = 62;
        inv.player_slots_mut()[35] = Stack::new(Item::Stone, 5);
        let req = Click {
            state: w.state,
            slot: 89,
            button: 0,
            mode: 1,
        };
        w.apply(&mut store, &mut inv, req, 0);
        assert!(inv.player_slots()[35].is_empty());
        assert_eq!(store.0[&key()].slots[26].count, 64);
        assert_eq!(store.0[&partner()].slots[0].count, 3);
        let mut loaded = Store::decode(&store.encode().unwrap()).unwrap();
        assert_eq!(loaded.0.len(), 2);
        let removed = loaded.0.remove(&key()).unwrap();
        assert_eq!(removed.slots.len(), 27);
        assert_eq!(loaded.0[&partner()].slots[0], Stack::new(Item::Stone, 3));
        store.0.insert(key(), Contents::new(Kind::Chest));
        assert!(!w.same_blocks(&store));
    }

    #[test]
    fn hopper_slot_two_is_storage_and_cooldown_persists() {
        let mut store = Store::default();
        let mut inv = Inventory::default();
        let mut w = Window::new(key(), Kind::Hopper);
        assert!(w.bind(&mut store));
        w.sync_store(&store, &inv);
        inv.player_slots_mut()[27] = Stack::new(Item::IronIngot, 3);
        let req = Click {
            state: w.state,
            slot: 2,
            button: 0,
            mode: 2,
        };
        w.apply(&mut store, &mut inv, req, 0);
        store.0.get_mut(&key()).unwrap().cooldown = 5;
        let restored = Store::decode(&store.encode().unwrap()).unwrap();
        assert_eq!(restored.0[&key()].slots.len(), 5);
        assert_eq!(restored.0[&key()].slots[2], Stack::new(Item::IronIngot, 3));
        assert_eq!(restored.0[&key()].cooldown, 5);
        assert_eq!(&Kind::Hopper.screen(false).1[..2], &[73, 17]);
        assert_eq!(&Kind::Chest.screen(true).1[..2], &[73, 5]);
    }
    #[test]
    fn furnace_output_rejects_hotbar_swaps() {
        let mut c = Contents::new(Kind::Furnace);
        let mut inv = Inventory::default();
        inv.player_slots_mut()[27] = Stack::new(Item::Diamond, 5);
        let mut w = Window::new(key(), Kind::Furnace);
        w.sync(&c, &inv);
        let req = Click {
            state: w.state,
            slot: 2,
            mode: 2,
            button: 0,
        };
        click(&mut c, &mut w, &mut inv, req, 0);
        assert!(c.slots[2].is_empty());
        assert_eq!(inv.player_slots()[27].count, 5);
    }
    #[test]
    fn drag_across_both_halves_and_hotbar_commits_once_then_collects() {
        let mut store = Store::default();
        let mut inv = Inventory::default();
        *inv.cursor_mut() = Stack::new(Item::Stone, 11);
        let mut w = paired(&mut store, &inv);
        let state = w.state;
        for (slot, button) in [(-999, 0), (0, 1), (27, 1), (27, 1), (89, 1), (-999, 2)] {
            w.apply(
                &mut store,
                &mut inv,
                Click {
                    state,
                    slot,
                    button,
                    mode: 5,
                },
                0,
            );
        }
        assert_eq!(store.0[&key()].slots[0].count, 3);
        assert_eq!(store.0[&partner()].slots[0].count, 3);
        assert_eq!(inv.player_slots()[35].count, 3);
        assert_eq!(inv.cursor().count, 2);
        assert_eq!(inv.state_id(), state + 1);
        w.sync_store(&store, &inv);
        let request = Click {
            state: w.state,
            slot: 1,
            button: 0,
            mode: 6,
        };
        w.apply(&mut store, &mut inv, request, 0);
        assert_eq!(inv.cursor().count, 11);
        assert!(inv.player_slots()[35].is_empty());
        assert!(
            store
                .0
                .values()
                .all(|c| c.slots.iter().all(|s| s.is_empty()))
        );
    }

    #[test]
    fn furnace_drag_skips_output_and_stale_gestures_cannot_commit() {
        let mut c = Contents::new(Kind::Furnace);
        let mut w = Window::new(key(), Kind::Furnace);
        let mut inv = Inventory::default();
        *inv.cursor_mut() = Stack::new(Item::Coal, 8);
        w.sync(&c, &inv);
        for stale in [true, false] {
            let state = w.state;
            for (slot, button) in [(-999, 4), (1, 5), (2, 5), (3, 5), (-999, 6)] {
                if stale && button == 6 {
                    c.revision += 1;
                }
                click(
                    &mut c,
                    &mut w,
                    &mut inv,
                    Click {
                        state,
                        slot,
                        button,
                        mode: 5,
                    },
                    0,
                );
            }
            if stale {
                assert_eq!(inv.cursor().count, 8);
            }
            w.sync(&c, &inv);
        }
        assert_eq!(inv.cursor().count, 6);
        assert_eq!(c.slots[1].count, 1);
        assert!(c.slots[2].is_empty());
        assert_eq!(inv.player_slots()[0].count, 1);
    }

    #[test]
    fn chest_shift_merges_first_then_fills_last_hotbar_slot() {
        let mut c = Contents::new(Kind::Chest);
        let mut w = Window::new(key(), Kind::Chest);
        let mut inv = Inventory::default();
        c.slots[0] = Stack::new(Item::Stone, 7);
        inv.player_slots_mut()[0] = Stack::new(Item::Stone, 62);
        w.sync(&c, &inv);
        let request = Click {
            state: w.state,
            slot: 0,
            mode: 1,
            button: 0,
        };
        click(&mut c, &mut w, &mut inv, request, 0);
        assert_eq!(inv.player_slots()[0].count, 64);
        assert_eq!(inv.player_slots()[35].count, 5);
        assert!(c.slots[0].is_empty());
    }
    #[test]
    fn chest_shift_ignores_stale_revision() {
        let mut c = Contents::new(Kind::Chest);
        let mut inv = Inventory::default();
        inv.player_slots_mut()[0] = Stack::new(Item::Stone, 31);
        let mut w = Window::new(key(), Kind::Chest);
        w.sync(&c, &inv);
        let request = Click {
            state: w.state,
            slot: 27,
            mode: 1,
            button: 0,
        };
        click(&mut c, &mut w, &mut inv, request, 0);
        assert!(inv.player_slots()[0].is_empty());
        assert_eq!(c.slots[0].count, 31);
        click(&mut c, &mut w, &mut inv, Click { slot: 0, ..request }, 0);
        assert_eq!(c.slots[0].count, 31);
    }
    #[test]
    fn furnace_progress_survives_snapshot() {
        let mut c = Contents::new(Kind::Furnace);
        c.slots[0] = Stack::new(Item::IronOre, 2);
        c.slots[1] = Stack::new(Item::Coal, 1);
        for _ in 0..199 {
            c.furnace();
        }
        assert!(c.slots[2].is_empty());
        let mut s = Store::default();
        s.0.insert(key(), c);
        let mut s = Store::decode(&s.encode().unwrap()).unwrap();
        let c = s.0.get_mut(&key()).unwrap();
        c.furnace();
        assert_eq!(c.slots[2], Stack::new(Item::IronIngot, 1));
        assert_eq!(c.slots[0].count, 1);
        assert!(c.slots[1].is_empty());
        assert!(!c.accepts(2, Item::Stone));
    }
    #[test]
    fn anvil_preview_is_not_a_free_stack() {
        let mut c = Contents::new(Kind::Anvil);
        let mut inv = Inventory::default();
        let mut w = Window::new(key(), Kind::Anvil);
        c.slots[0] = Stack::new(Item::DiamondPickaxe, 1);
        c.slots[0].damage = 100;
        c.slots[1] = Stack::new(Item::Diamond, 2);
        w.name = Some("Miner".into());
        w.sync(&c, &inv);
        let req = Click {
            state: w.state,
            slot: 2,
            mode: 0,
            button: 0,
        };
        assert_eq!(click(&mut c, &mut w, &mut inv, req, 0), 0);
        assert!(inv.cursor().is_empty());
        assert_eq!(click(&mut c, &mut w, &mut inv, req, 7), 7);
        assert_eq!(inv.cursor().custom_name(), Some("Miner"));
        assert_eq!(inv.cursor().damage, 0);
        assert!(c.slots[0].is_empty());
        assert_eq!(c.slots[1].count, 1);
        assert!(c.slots[2].is_empty());
    }
}
