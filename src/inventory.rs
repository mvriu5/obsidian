//! Java player menu. Only action requests cross the trust boundary.
//! Slot 0 previews the 2x2 grid in slots 1..=4. The server owns every stack.
use crate::{
    stack::{Item, SavedStack, Stack},
    wire::{Packet, bytes, int, invalid, var},
};
use std::io;

const MAIN: usize = 36;
const OFF: usize = 45;
const WORKBENCH: u8 = 71;
const GRID: std::ops::Range<usize> = 46..55;
#[cfg(test)]
const ARMOR: [Item; 4] = [
    Item::DiamondHelmet,
    Item::DiamondChestplate,
    Item::DiamondLeggings,
    Item::DiamondBoots,
];

#[derive(Default, Clone)]
pub(crate) struct Drag {
    right: bool,
    slots: Vec<usize>,
}

impl Drag {
    // Both menus use the same three-packet gesture. Do not mutate any
    // stack until the matching end arrives. Only count eligible slots.
    pub(crate) fn update(
        active: &mut Option<Self>,
        button: u8,
        target: Option<(usize, Stack, bool)>,
        cursor: Stack,
    ) -> Option<(Vec<usize>, u8)> {
        let right = button & 4 != 0;
        if cursor.is_empty() {
            *active = None;
            return None;
        }
        match (button, target) {
            (0 | 4, None) => {
                *active = Some(Self {
                    right,
                    slots: vec![],
                })
            }
            (1 | 5, Some((i, cell, accepts))) => {
                let d = active.as_mut()?;
                if d.right != right {
                    *active = None;
                } else if accepts
                    && !d.slots.contains(&i)
                    && d.slots.len() < usize::from(cursor.count)
                    && (cell.is_empty() || same(cell, cursor) && cell.count < cell.max_stack())
                {
                    d.slots.push(i);
                }
            }
            (2 | 6, None) => {
                let d = active.take()?;
                if d.right == right && !d.slots.is_empty() {
                    let amount = if right {
                        1
                    } else {
                        cursor.count / d.slots.len() as u8
                    };
                    return Some((d.slots, amount));
                }
            }
            _ => *active = None,
        }
        None
    }
}

#[derive(Clone)]
pub struct Inventory {
    slots: [Stack; 55],
    workbench: Option<[i32; 3]>,
    cursor: Stack,
    drag: Option<Drag>,
    selected: usize,
    state: i32,
}

/// Slot numbers 1..45 are the vanilla player menu. Slots 46..54 are the
/// private workbench grid. The recipe result at slot 0 is never an owned item.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInventory {
    version: u8,
    selected: u8,
    workbench: Option<[i32; 3]>,
    cursor: Option<SavedStack>,
    slots: Vec<SavedSlot>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedSlot {
    slot: u8,
    stack: SavedStack,
}

impl Inventory {
    fn valid_saved_slot(&self, slot: usize, stack: Stack) -> bool {
        accepts(slot, stack)
            && match slot {
                1..=4 => !self.is_open(),
                46..=54 => self.is_open(),
                5..=45 => true,
                _ => false,
            }
    }

    /// Taking a snapshot must not move any items, reset ongoing clicks or
    /// close a live screen. An autosave can happen between two drag packets.
    pub fn snapshot(&self) -> Result<SavedInventory, String> {
        let selected = self
            .selected
            .checked_sub(MAIN)
            .filter(|n| *n < 9)
            .ok_or("invalid selected slot")? as u8;
        let mut slots = Vec::new();
        for (slot, &stack) in self.slots.iter().enumerate().skip(1) {
            if stack == Stack::default() {
                continue;
            }
            if !self.valid_saved_slot(slot, stack) {
                return Err(format!("invalid item in inventory slot {slot}"));
            }
            slots.push(SavedSlot {
                slot: slot as u8,
                stack: SavedStack::snapshot(stack)?,
            });
        }
        let cursor = (self.cursor != Stack::default())
            .then(|| SavedStack::snapshot(self.cursor))
            .transpose()?;
        Ok(SavedInventory {
            version: 1,
            selected,
            workbench: self.workbench,
            cursor,
            slots,
        })
    }

    /// Rebuild the preview from the inputs. Packet state IDs and drag gestures
    /// belong to the previous connection and are deliberately discarded.
    pub fn restore(saved: SavedInventory) -> Result<Self, String> {
        if saved.version != 1 {
            return Err("unsupported inventory format".into());
        }
        if saved.slots.len() > 50 || saved.selected > 8 {
            return Err("invalid inventory dimensions".into());
        }
        let mut inv = Self {
            selected: MAIN + usize::from(saved.selected),
            workbench: saved.workbench,
            cursor: saved
                .cursor
                .as_ref()
                .map(SavedStack::restore)
                .transpose()?
                .unwrap_or_default(),
            ..Self::default()
        };
        for entry in saved.slots {
            let slot = usize::from(entry.slot);
            let stack = entry.stack.restore()?;
            if !inv.valid_saved_slot(slot, stack) || !inv.slots[slot].is_empty() {
                return Err(format!("invalid or duplicate inventory slot {slot}"));
            }
            inv.slots[slot] = stack;
        }
        inv.preview();
        Ok(inv)
    }

    /// The caller closes a restored workbench before sending these packets,
    /// routing any overflow through the world's normal drop handling.
    pub fn resume_packets(&self) -> Vec<Packet> {
        let mut frames = vec![(108, vec![self.selected_slot()])];
        frames.extend(self.resync());
        frames
    }
}
impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [Stack::default(); 55],
            workbench: None,
            cursor: Stack::default(),
            drag: None,
            selected: MAIN,
            state: 0,
        }
    }
}
/// Protocol 779 uses optional stack hashes, not complete stacks. Parse the
/// whole tail before committing a click, but never trust predicted contents.
pub(crate) fn validate_predictions(mut data: &[u8], slot_count: usize) -> io::Result<()> {
    fn prediction(data: &mut &[u8]) -> io::Result<()> {
        match bytes::<1>(data)?[0] {
            0 => return Ok(()),
            1 => (),
            _ => return Err(invalid()),
        }
        if !(1..=1685).contains(&int(data)?) || !(1..=99).contains(&int(data)?) {
            return Err(invalid());
        }
        let mut components = 0u128;
        for added in [true, false] {
            let count = int(data)?;
            if !(0..=123).contains(&count) {
                return Err(invalid());
            }
            for _ in 0..count {
                let id = int(data)?;
                if !(0..=122).contains(&id) || components & (1u128 << id) != 0 {
                    return Err(invalid());
                }
                components |= 1u128 << id;
                if added {
                    bytes::<4>(data)?;
                }
            }
        }
        Ok(())
    }
    let changes = int(&mut data)?;
    if !(0..=128).contains(&changes) || changes as usize > slot_count {
        return Err(invalid());
    }
    let mut changed = [false; 128];
    for _ in 0..changes {
        let slot = u16::from_be_bytes(bytes(&mut data)?) as usize;
        if slot >= slot_count || slot >= changed.len() || changed[slot] {
            return Err(invalid());
        }
        changed[slot] = true;
        prediction(&mut data)?;
    }
    prediction(&mut data)?;
    if !data.is_empty() {
        return Err(invalid());
    }
    Ok(())
}
fn armor_slot(item: Item) -> Option<usize> {
    item.armor_slot()
}
fn accepts(slot: usize, s: Stack) -> bool {
    (1..55).contains(&slot)
        && (!(5..=8).contains(&slot) || s.is_empty() || armor_slot(s.item) == Some(slot))
}
pub(crate) fn same(a: Stack, b: Stack) -> bool {
    Stack {
        count: b.count,
        ..a
    } == b
}
pub(crate) fn split(s: &mut Stack, n: u8) -> Stack {
    let count = s.count.min(n);
    if count == 0 {
        return Stack::default();
    }
    let taken = Stack { count, ..*s };
    s.count -= count;
    if s.count == 0 {
        *s = Stack::default()
    }
    taken
}
pub(crate) fn transfer(from: &mut Stack, to: &mut Stack, limit: u8) {
    if from.is_empty() {
        return;
    }
    if to.is_empty() {
        let n = limit.min(from.max_stack());
        *to = split(from, n);
    } else if same(*from, *to) {
        let n = to.max_stack().saturating_sub(to.count).min(limit);
        to.count += split(from, n).count;
    }
}
// Vanilla tool repair is dynamic; never count a repair preview as an item.
fn repair_recipe(grid: &[Stack]) -> Option<Stack> {
    let mut inputs = grid.iter().filter(|s| !s.is_empty());
    let a = inputs.next()?;
    let b = inputs.next()?;
    if inputs.next().is_some() || a.item != b.item || a.item.durability() == 0 {
        return None;
    }
    // Unlike the anvil, the crafting grid strips enchantments and custom names.
    let mut result = Stack::new(a.item, 1);
    let limit = a.item.durability();
    result.damage = (a.damage + b.damage).saturating_sub(limit + limit / 20);
    Some(result)
}

fn recipe(grid: &[Stack]) -> Stack {
    if let Some(result) = repair_recipe(grid) {
        return result;
    }
    use Item::*;
    let [a, b, c, d] = std::array::from_fn(|i| grid[i].item);
    let mut ingredients = [Air; 4];
    let mut n = 0;
    for item in [a, b, c, d] {
        if item != Air {
            ingredients[n] = item;
            n += 1;
        }
    }
    let (item, count) = match n {
        1 => match ingredients[0] {
            OakLog | OakWood => (OakPlanks, 4),
            OakPlanks => (OakButton, 1),
            Stone => (StoneButton, 1),
            Bone => (BoneMeal, 3),
            SugarCane => (Sugar, 1),
            BlazeRod => (BlazePowder, 2),
            CoalBlock => (Coal, 9),
            IronBlock => (IronIngot, 9),
            GoldBlock => (GoldIngot, 9),
            DiamondBlock => (Diamond, 9),
            CopperBlock => (CopperIngot, 9),
            NetheriteBlock => (NetheriteIngot, 9),
            LapisBlock => (LapisLazuli, 9),
            EmeraldBlock => (Emerald, 9),
            RedstoneBlock => (Redstone, 9),
            IronIngot => (IronNugget, 9),
            GoldIngot => (GoldNugget, 9),
            CopperIngot => (CopperNugget, 9),
            HayBlock => (Wheat, 9),
            SlimeBlock => (SlimeBall, 9),
            Pumpkin => (PumpkinSeeds, 4),
            MelonSlice => (MelonSeeds, 1),
            _ => return Stack::default(),
        },
        2 => {
            let vertical = (a == Air && c == Air) || (b == Air && d == Air);
            let horizontal = (a == Air && b == Air) || (c == Air && d == Air);
            match (ingredients[0], ingredients[1]) {
                (OakPlanks, OakPlanks) if vertical => (Stick, 4),
                (OakPlanks, OakPlanks) if horizontal => (OakPressurePlate, 1),
                (Stone, Stone) if horizontal => (StonePressurePlate, 1),
                (Coal | Charcoal, Stick) if vertical => (Torch, 4),
                (Redstone, Stick) if vertical => (RedstoneTorch, 1),
                (Stick, Cobblestone) if vertical => (Lever, 1),
                (CarvedPumpkin, Torch) if vertical => (JackOLantern, 1),
                (IronIngot, IronIngot) if !vertical && !horizontal => (Shears, 1),
                (IronIngot, Flint) | (Flint, IronIngot) => (FlintAndSteel, 1),
                (BlazePowder, EnderPearl) | (EnderPearl, BlazePowder) => (EnderEye, 1),
                (SlimeBall, BlazePowder) | (BlazePowder, SlimeBall) => (MagmaCream, 1),
                (Vine, Cobblestone) | (Cobblestone, Vine) => (MossyCobblestone, 1),
                _ => return Stack::default(),
            }
        }
        3 if ingredients.contains(&Bowl)
            && ingredients.contains(&BrownMushroom)
            && ingredients.contains(&RedMushroom) =>
        {
            (MushroomStew, 1)
        }
        4 if a == b && a == c && a == d => match a {
            OakPlanks => (CraftingTable, 1),
            OakLog => (OakWood, 3),
            Stone => (StoneBricks, 4),
            Snowball => (SnowBlock, 1),
            String => (WhiteWool, 1),
            Sand => (Sandstone, 1),
            Brick => (Bricks, 1),
            ClayBall => (Clay, 1),
            GlowstoneDust => (Glowstone, 1),
            Quartz => (QuartzBlock, 1),
            AmethystShard => (AmethystBlock, 1),
            NetherBrick => (NetherBricks, 1),
            Granite => (PolishedGranite, 4),
            Diorite => (PolishedDiorite, 4),
            Andesite => (PolishedAndesite, 4),
            EndStone => (EndStoneBricks, 4),
            MagmaCream => (MagmaBlock, 1),
            IronIngot => (IronTrapdoor, 1),
            _ => return Stack::default(),
        },
        4 if ingredients.contains(&Leather)
            && ingredients.iter().filter(|&&i| i == Paper).count() == 3 =>
        {
            (Book, 1)
        }
        _ => return Stack::default(),
    };
    Stack::new(item, count)
}

/// Crop the occupied rectangle so recipes work in any valid position.
/// Never flatten shaped ingredients across a row boundary.
fn workbench_recipe(grid: &[Stack]) -> Stack {
    if let Some(result) = repair_recipe(grid) {
        return result;
    }
    use Item::*;
    let mut occupied = grid.iter().enumerate().filter(|(_, s)| !s.is_empty());
    let Some((first, _)) = occupied.next() else {
        return Stack::default();
    };
    let (mut left, mut right, top, mut bottom) = (first % 3, first % 3, first / 3, first / 3);
    for (i, _) in occupied {
        left = left.min(i % 3);
        right = right.max(i % 3);
        bottom = i / 3;
    }
    let mut cells = [Air; 9];
    for y in top..=bottom {
        for x in left..=right {
            cells[(y - top) * 3 + x - left] = grid[y * 3 + x].item;
        }
    }
    let compact = right - left < 2 && bottom - top < 2;
    if compact {
        let small = [0, 1, 3, 4].map(|i| Stack::new(cells[i], 1));
        let result = recipe(&small);
        if !result.is_empty() {
            return result;
        }
    } else {
        // Shapeless recipes also work across opposite corners of the table.
        let mut scattered = [Stack::default(); 4];
        let mut n = 0;
        for &s in grid {
            if !s.is_empty() {
                if n == 4 {
                    n = 5;
                    break;
                }
                scattered[n] = s;
                n += 1;
            }
        }
        if n <= 4 {
            let result = recipe(&scattered);
            if matches!(
                result.item,
                FlintAndSteel | EnderEye | MagmaCream | MossyCobblestone | MushroomStew | Book
            ) {
                return result;
            }
        }
    }
    let (out, count) = match cells {
        [a, b, c, Air, Air, Air, Air, Air, Air] if a == b && b == c => match a {
            Wheat => (Bread, 1),
            SugarCane => (Paper, 3),
            OakPlanks => (OakSlab, 6),
            Cobblestone => (CobblestoneSlab, 6),
            Stone => (StoneSlab, 6),
            _ => return Stack::default(),
        },
        [Flint, Air, Air, Stick, Air, Air, Feather, Air, Air] => (Arrow, 4),
        [
            IronBlock,
            IronBlock,
            IronBlock,
            Air,
            IronIngot,
            Air,
            IronIngot,
            IronIngot,
            IronIngot,
        ] => (Anvil, 1),
        [
            IronIngot,
            Air,
            IronIngot,
            IronIngot,
            Chest,
            IronIngot,
            Air,
            IronIngot,
            Air,
        ] => (Hopper, 1),
        [
            OakPlanks,
            OakPlanks,
            Air,
            OakPlanks,
            OakPlanks,
            Air,
            OakPlanks,
            OakPlanks,
            Air,
        ] => (OakDoor, 3),
        [
            OakPlanks,
            OakPlanks,
            OakPlanks,
            OakPlanks,
            OakPlanks,
            OakPlanks,
            Air,
            Air,
            Air,
        ] => (OakTrapdoor, 2),
        [
            OakPlanks,
            Stick,
            OakPlanks,
            OakPlanks,
            Stick,
            OakPlanks,
            Air,
            Air,
            Air,
        ] => (OakFence, 3),
        [
            IronIngot,
            IronIngot,
            IronIngot,
            IronIngot,
            IronIngot,
            IronIngot,
            Air,
            Air,
            Air,
        ] => (IronBars, 16),
        [Glass, Glass, Glass, Glass, Glass, Glass, Air, Air, Air] => (GlassPane, 16),
        [
            IronIngot,
            Air,
            IronIngot,
            IronIngot,
            Stick,
            IronIngot,
            IronIngot,
            Air,
            IronIngot,
        ] => (Rail, 16),
        [
            Air,
            Book,
            Air,
            Diamond,
            Obsidian,
            Diamond,
            Obsidian,
            Obsidian,
            Obsidian,
        ] => (EnchantingTable, 1),
        [
            Air,
            IronIngot,
            Air,
            IronIngot,
            Redstone,
            IronIngot,
            Air,
            IronIngot,
            Air,
        ] => (Compass, 1),
        [
            Air,
            GoldIngot,
            Air,
            GoldIngot,
            Redstone,
            GoldIngot,
            Air,
            GoldIngot,
            Air,
        ] => (Clock, 1),
        [
            Obsidian,
            Obsidian,
            Obsidian,
            Obsidian,
            EnderEye,
            Obsidian,
            Obsidian,
            Obsidian,
            Obsidian,
        ] => (EnderChest, 1),
        [
            Gunpowder,
            Sand,
            Gunpowder,
            Sand,
            Gunpowder,
            Sand,
            Gunpowder,
            Sand,
            Gunpowder,
        ] => (Tnt, 1),
        [Air, Stick, String, Stick, Air, String, Air, Stick, String]
        | [String, Stick, Air, String, Air, Stick, String, Stick, Air] => (Bow, 1),
        [Air, Air, Stick, Air, Stick, String, Stick, Air, String]
        | [Stick, Air, Air, String, Stick, Air, String, Air, Stick] => (FishingRod, 1),
        [Stick, Air, Stick, Stick, Stick, Stick, Stick, Air, Stick] => (Ladder, 3),
        [
            IronIngot,
            Air,
            IronIngot,
            Air,
            IronIngot,
            Air,
            Air,
            Air,
            Air,
        ] => (Bucket, 1),
        [
            OakPlanks,
            Air,
            OakPlanks,
            Air,
            OakPlanks,
            Air,
            Air,
            Air,
            Air,
        ] => (Bowl, 4),
        [
            OakPlanks,
            IronIngot,
            OakPlanks,
            OakPlanks,
            OakPlanks,
            OakPlanks,
            Air,
            OakPlanks,
            Air,
        ] => (Shield, 1),
        [
            GoldIngot,
            GoldIngot,
            GoldIngot,
            GoldIngot,
            Apple,
            GoldIngot,
            GoldIngot,
            GoldIngot,
            GoldIngot,
        ] => (GoldenApple, 1),
        [
            GoldNugget,
            GoldNugget,
            GoldNugget,
            GoldNugget,
            Carrot,
            GoldNugget,
            GoldNugget,
            GoldNugget,
            GoldNugget,
        ] => (GoldenCarrot, 1),
        [a, b, c, d, Air, e, f, g, h] if [b, c, d, e, f, g, h].iter().all(|i| *i == a) => match a {
            OakPlanks => (Chest, 1),
            Cobblestone => (Furnace, 1),
            _ => return Stack::default(),
        },
        [a, ..] if cells.iter().all(|i| *i == a) => match a {
            GoldIngot => (GoldBlock, 1),
            IronIngot => (IronBlock, 1),
            CopperIngot => (CopperBlock, 1),
            Diamond => (DiamondBlock, 1),
            NetheriteIngot => (NetheriteBlock, 1),
            Coal => (CoalBlock, 1),
            Emerald => (EmeraldBlock, 1),
            LapisLazuli => (LapisBlock, 1),
            Redstone => (RedstoneBlock, 1),
            Wheat => (HayBlock, 1),
            SlimeBall => (SlimeBlock, 1),
            Ice => (PackedIce, 1),
            PackedIce => (BlueIce, 1),
            MelonSlice => (Melon, 1),
            IronNugget => (IronIngot, 1),
            GoldNugget => (GoldIngot, 1),
            CopperNugget => (CopperIngot, 1),
            _ => return Stack::default(),
        },
        _ => {
            let material = cells
                .iter()
                .copied()
                .find(|i| !matches!(i, Air | Stick))
                .unwrap_or(Air);
            if material == Air {
                return Stack::default();
            }
            // M = material, S = stick. Compare both horizontal orientations.
            let pattern = cells.map(|i| {
                if i == material {
                    b'M'
                } else if i == Stick {
                    b'S'
                } else if i == Air {
                    b'.'
                } else {
                    b'!'
                }
            });
            let mirror = [2, 1, 0, 5, 4, 3, 8, 7, 6].map(|i| pattern[i]);
            let matches = |p: &[u8; 9]| pattern == *p || mirror == *p;
            let tools = match material {
                OakPlanks => Some([
                    WoodenSword,
                    WoodenShovel,
                    WoodenPickaxe,
                    WoodenAxe,
                    WoodenHoe,
                ]),
                Cobblestone => Some([StoneSword, StoneShovel, StonePickaxe, StoneAxe, StoneHoe]),
                CopperIngot => Some([
                    CopperSword,
                    CopperShovel,
                    CopperPickaxe,
                    CopperAxe,
                    CopperHoe,
                ]),
                IronIngot => Some([IronSword, IronShovel, IronPickaxe, IronAxe, IronHoe]),
                GoldIngot => Some([
                    GoldenSword,
                    GoldenShovel,
                    GoldenPickaxe,
                    GoldenAxe,
                    GoldenHoe,
                ]),
                Diamond => Some([
                    DiamondSword,
                    DiamondShovel,
                    DiamondPickaxe,
                    DiamondAxe,
                    DiamondHoe,
                ]),
                _ => None,
            };
            if let Some(tools) = tools {
                let tool = match &pattern {
                    b"M..M..S.." => Some(0),
                    b"M..S..S.." => Some(1),
                    b"MMM.S..S." => Some(2),
                    b"MM.MS..S." | b"MM.SM.S.." => Some(3),
                    b"MM..S..S." | b"MM.S..S.." => Some(4),
                    _ => None,
                };
                if let Some(i) = tool {
                    return Stack::new(tools[i], 1);
                }
            }
            if material == Cobblestone && matches(b"M..MM.MMM") {
                return Stack::new(CobblestoneStairs, 4);
            }
            if material == OakPlanks && matches(b"M..MM.MMM") {
                return Stack::new(OakStairs, 4);
            }
            let armor = match material {
                Leather => [
                    LeatherHelmet,
                    LeatherChestplate,
                    LeatherLeggings,
                    LeatherBoots,
                ],
                CopperIngot => [CopperHelmet, CopperChestplate, CopperLeggings, CopperBoots],
                IronIngot => [IronHelmet, IronChestplate, IronLeggings, IronBoots],
                GoldIngot => [GoldenHelmet, GoldenChestplate, GoldenLeggings, GoldenBoots],
                Diamond => [
                    DiamondHelmet,
                    DiamondChestplate,
                    DiamondLeggings,
                    DiamondBoots,
                ],
                _ => return Stack::default(),
            };
            let index = match &pattern {
                b"MMMM.M..." => 0,
                b"M.MMMMMMM" => 1,
                b"MMMM.MM.M" => 2,
                b"M.MM.M..." => 3,
                _ => return Stack::default(),
            };
            (armor[index], 1)
        }
    };
    Stack::new(out, count)
}

fn fits(dst: Stack, result: Stack) -> bool {
    dst.is_empty()
        || (same(dst, result) && dst.max_stack().saturating_sub(dst.count) >= result.count)
}

/// Reconcile the changed slots, cursor and pending world drop by exact item
/// identity (including wear, custom name, potion and enchantments). Never
/// count the recipe preview as a real item. Ordinary clicks touch at most
/// two identities, even when they distribute one stack over many slots.
fn conserved(before: &([Stack; 55], Stack), after: &Inventory, drop: Stack) -> bool {
    let mut balance: Vec<(Stack, i32)> = Vec::new();
    let mut account = |s: Stack, sign: i32| {
        if s.is_empty() {
            return;
        }
        let delta = sign * i32::from(s.count);
        if let Some((_, sum)) = balance.iter_mut().find(|(kind, _)| same(*kind, s)) {
            *sum += delta;
        } else {
            balance.push((s, delta));
        }
    };
    for (old, new) in before.0[1..]
        .iter()
        .zip(&after.slots[1..])
        .chain([(&before.1, &after.cursor)])
    {
        if old != new {
            if new.count > new.max_stack() {
                return false;
            }
            account(*old, 1);
            account(*new, -1);
        }
    }
    account(drop, -1);
    balance.iter().all(|(_, sum)| *sum == 0)
}

impl Inventory {
    fn preview(&mut self) {
        let grid = if self.is_open() {
            &self.slots[GRID]
        } else {
            &self.slots[1..=4]
        };
        self.slots[0] = repair_recipe(grid)
            .or_else(|| crate::recipes::craft(grid))
            .unwrap_or_else(|| {
                if grid.len() == 9 {
                    workbench_recipe(grid)
                } else {
                    recipe(grid)
                }
            });
    }

    /// Only run after an output has been committed. A remaining container
    /// first goes back to its input cell. If that still contains ingredients,
    /// offer it to storage and finally return any overflow as a world drop.
    fn consume_recipe(&mut self, drops: &mut Vec<Stack>) {
        let grid = if self.is_open() { GRID } else { 1..5 };
        for i in grid {
            let used = split(&mut self.slots[i], 1);
            if used.is_empty() {
                continue;
            }
            let mut remainder = crate::recipes::remainder(used.item);
            if remainder.is_empty() {
                continue;
            }
            transfer(&mut remainder, &mut self.slots[i], u8::MAX);
            self.fill(&mut remainder, (MAIN..OFF).chain(9..MAIN));
            if !remainder.is_empty() {
                drops.push(remainder)
            }
        }
        self.preview();
    }

    fn craft(&mut self, mode: i32, button: u8) -> Vec<Stack> {
        let mut drops = vec![];
        // Up to 64 recipe executions. Check output capacity before consuming.
        for _ in 0..64 {
            let mut product = self.slots[0];
            let original = product.item;
            if product.is_empty() {
                break;
            }
            match mode {
                0 if button <= 1 && fits(self.cursor, product) => {
                    transfer(&mut product, &mut self.cursor, u8::MAX)
                }
                1 if button <= 1 && self.cursor.is_empty() => {
                    let capacity: u16 = self.slots[9..OFF]
                        .iter()
                        .map(|s| {
                            if s.is_empty() {
                                product.max_stack() as u16
                            } else if same(*s, product) {
                                u16::from(s.max_stack().saturating_sub(s.count))
                            } else {
                                0
                            }
                        })
                        .sum();
                    if capacity < u16::from(product.count) {
                        break;
                    }
                    self.fill(&mut product, (MAIN..OFF).chain(9..MAIN));
                }
                2 if self.cursor.is_empty() && (button < 9 || button == 40) => {
                    let dst = if button == 40 {
                        OFF
                    } else {
                        MAIN + button as usize
                    };
                    if !fits(self.slots[dst], product) {
                        break;
                    }
                    transfer(&mut product, &mut self.slots[dst], u8::MAX);
                }
                4 if self.cursor.is_empty() && button <= 1 => drops.push(product),
                _ => break,
            }
            self.consume_recipe(&mut drops);

            if self.slots[0].item != original || mode != 1 && !(mode == 4 && button == 1) {
                break;
            }
        }
        drops
    }
    pub(crate) fn player_slots(&self) -> &[Stack] {
        &self.slots[9..OFF]
    }
    pub(crate) fn armor_slots(&self) -> &[Stack] {
        &self.slots[5..9]
    }
    pub(crate) fn player_slots_mut(&mut self) -> &mut [Stack] {
        &mut self.slots[9..OFF]
    }
    /// Apply a destination-to-source permutation of storage and hotbar slots.
    /// Reject malformed saved layouts before committing any changes.
    pub fn apply_layout(&mut self, order: &[usize]) -> bool {
        const N: usize = OFF - 9;
        if order.len() != N {
            return false;
        }
        let mut used = [false; N];
        let mut next = [Stack::default(); N];
        for (stack, &source) in next.iter_mut().zip(order) {
            if source >= N || used[source] {
                return false;
            }
            used[source] = true;
            *stack = self.player_slots()[source];
        }
        self.player_slots_mut().copy_from_slice(&next);
        self.changed();
        true
    }
    pub(crate) fn cursor(&self) -> Stack {
        self.cursor
    }
    pub(crate) fn cursor_mut(&mut self) -> &mut Stack {
        &mut self.cursor
    }
    pub(crate) fn offhand_mut(&mut self) -> &mut Stack {
        &mut self.slots[OFF]
    }
    pub(crate) fn state_id(&self) -> i32 {
        self.state
    }
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(crate) fn changed(&mut self) {
        self.after_swap(self.state);
    }
    /// Continue the client menu revision across replacement inventories.
    /// A queued click from the preceding inventory must not be accepted.
    pub fn after_swap(&mut self, previous_state: i32) {
        self.state = previous_state.wrapping_add(1) & 0x7fff;
        self.drag = None;
    }
    fn index(&self, hand: i32) -> Option<usize> {
        match hand {
            0 => Some(self.selected),
            1 => Some(OFF),
            _ => None,
        }
    }
    pub fn held(&self, hand: i32) -> Stack {
        self.index(hand).map(|i| self.slots[i]).unwrap_or_default()
    }
    pub fn weapon(&self) -> &'static str {
        self.held(0).item.name()
    }
    /// A match gets an independent player menu, including fresh cursor and armor slots.
    pub fn practice_kit(kit: obsidian_practice::Kit) -> Self {
        let mut inv = Self::default();
        let gear = kit.loadout();
        for (slot, name, count) in gear.slots {
            let item = Item::from_name(name).expect("registered practice item");
            let mut stack = Stack::new(item, count);
            if slot == MAIN && count == 1 {
                let weapon = match name {
                    "diamond_sword" => "Diamantschwert",
                    "iron_sword" => "Eisenschwert",
                    "stone_sword" => "Steinschwert",
                    "bow" => "Bogen",
                    "stick" => "Stock",
                    _ => "",
                };
                if !weapon.is_empty() {
                    stack = stack.with_name(&format!("§b{weapon} §8• §d{kit:?}"))
                }
            }
            if name == "fishing_rod" {
                stack = stack.with_name("§bAngel §8• §fRückstoß")
            }
            match slot {
                5..=8 => stack.protection = gear.protection,
                9..=12 if kit == obsidian_practice::Kit::Gapple => {
                    stack.protection = gear.protection
                }
                MAIN if kit == obsidian_practice::Kit::StickFight => stack.knockback = 2,
                MAIN if kit == obsidian_practice::Kit::Archer => stack.power = 2,
                MAIN => stack.sharpness = gear.sharpness,
                38 if kit == obsidian_practice::Kit::BuildUhc => stack.power = 3,
                44 if kit == obsidian_practice::Kit::BuildUhc => {
                    stack = stack.with_name("Golden Head")
                }
                _ => (),
            }
            inv.slots[slot] = stack;
        }
        inv.changed();
        inv
    }
    pub fn sword(&mut self) {
        if self.slots[MAIN].item != Item::DiamondSword {
            self.slots[MAIN] = Stack::new(Item::DiamondSword, 1);
            self.changed();
        }
    }
    pub fn selected_slot(&self) -> u8 {
        (self.selected - MAIN) as u8
    }
    pub fn replace_hand(&mut self, hand: i32, stack: Stack) -> bool {
        let Some(i) = self.index(hand) else {
            return false;
        };
        if self.slots[i].count > 1 {
            return false;
        }
        self.slots[i] = stack;
        self.changed();
        true
    }
    pub fn select(&mut self, slot: i16) -> io::Result<()> {
        if !(0..=8).contains(&slot) {
            return Err(invalid());
        }
        self.selected = MAIN + slot as usize;
        Ok(())
    }
    pub fn consume(&mut self, hand: i32, count: u8) -> bool {
        let Some(i) = self.index(hand) else {
            return false;
        };
        if count == 0 || self.slots[i].count < count {
            return false;
        }
        split(&mut self.slots[i], count);
        self.changed();
        true
    }
    pub fn take_drop(&mut self, all: bool) -> Stack {
        let s = split(
            &mut self.slots[self.selected],
            if all { u8::MAX } else { 1 },
        );
        if !s.is_empty() {
            self.changed()
        }
        s
    }
    pub fn swap_hands(&mut self) {
        self.slots.swap(self.selected, OFF);
        self.changed()
    }
    pub fn equip(&mut self, hand: i32) -> bool {
        let Some(i) = self.index(hand) else {
            return false;
        };
        let Some(dst) = armor_slot(self.slots[i].item) else {
            return false;
        };
        self.slots.swap(i, dst);
        self.changed();
        true
    }
    pub fn has_arrow(&self) -> bool {
        self.slots[9..=OFF].iter().any(|s| s.item == Item::Arrow)
    }
    pub fn feather_falling(&self) -> u8 {
        self.slots[8].feather_falling
    }
    pub fn take_arrow(&mut self) -> bool {
        for i in [OFF, self.selected].into_iter().chain(9..OFF) {
            if self.slots[i].item == Item::Arrow {
                split(&mut self.slots[i], 1);
                self.changed();
                return true;
            }
        }
        false
    }
    pub fn damage(&mut self, hand: i32, wear: u16) {
        if let Some(i) = self.index(hand) {
            let before = self.slots[i];
            self.slots[i].damage(wear);
            if self.slots[i] != before {
                self.changed()
            }
        }
    }
    pub fn armor(&self) -> u8 {
        self.armor_slots()
            .iter()
            .map(|s| s.item.armor_points())
            .sum()
    }
    pub fn protection(&self) -> u8 {
        self.slots[5..9].iter().map(|s| s.protection.min(4)).sum()
    }
    pub fn wear_armor(&mut self, wear: u16) {
        let mut changed = false;
        for s in &mut self.slots[5..9] {
            let before = *s;
            s.damage(wear);
            changed |= before != *s;
        }
        if changed {
            self.changed()
        }
    }
    pub fn enchant(&mut self, kind: &str, level: u8) -> bool {
        if !self.slots[self.selected].enchant(kind, level) {
            return false;
        }
        self.changed();
        true
    }

    fn fill(&mut self, s: &mut Stack, range: impl Iterator<Item = usize> + Clone) {
        for empty in [false, true] {
            for i in range.clone() {
                if s.is_empty() {
                    return;
                }
                if self.slots[i].is_empty() == empty {
                    transfer(s, &mut self.slots[i], u8::MAX)
                }
            }
        }
    }
    /// Container quick-move scans the menu backwards, unlike ground pickups.
    /// The caller commits the inventory and container revisions together.
    pub(crate) fn insert_from_container(&mut self, mut stack: Stack) -> Stack {
        self.fill(&mut stack, (9..OFF).rev());
        stack
    }
    pub fn insert(&mut self, mut stack: Stack) -> Stack {
        let before = stack.count;
        self.fill(&mut stack, (MAIN..OFF).chain(9..MAIN));
        if stack.count != before {
            self.changed()
        }
        stack
    }
    pub fn is_open(&self) -> bool {
        self.workbench.is_some()
    }
    pub fn workbench_origin(&self) -> Option<[i32; 3]> {
        self.workbench
    }
    pub fn set_workbench_origin(&mut self, origin: [i32; 3]) {
        if self.is_open() {
            self.workbench = Some(origin)
        }
    }
    pub fn out_of_reach(&self, pos: [f64; 3]) -> bool {
        self.workbench.is_some_and(|origin| {
            origin
                .into_iter()
                .zip(pos)
                .map(|(coord, p)| (p - f64::from(coord) - 0.5).powi(2))
                .sum::<f64>()
                > 64.
        })
    }
    pub fn workbench_screen(&self) -> Packet {
        let mut open = vec![WORKBENCH, 13, 8, 0, 8];
        open.extend(b"Crafting");
        (61, open)
    }
    pub fn open_workbench(&mut self) -> Vec<Packet> {
        if self.is_open()
            || !self.cursor.is_empty()
            || self.slots[1..=4].iter().any(|s| !s.is_empty())
        {
            return vec![];
        }
        self.workbench = Some([0; 3]);
        self.changed();
        let mut frames = vec![self.workbench_screen()];
        frames.extend(self.resync());
        frames
    }
    pub fn close_packets(&mut self) -> (Vec<Packet>, Vec<Stack>) {
        let mut packets = vec![];
        if self.is_open() {
            packets.push((18, vec![WORKBENCH]))
        } else if !self.cursor.is_empty() || self.slots[1..=4].iter().any(|s| !s.is_empty()) {
            packets.push((18, vec![0]))
        } else {
            return (packets, vec![]);
        }
        let drops = self.close();
        packets.extend(self.resync());
        (packets, drops)
    }
    pub fn close(&mut self) -> Vec<Stack> {
        self.drag = None;
        self.slots[0] = Stack::default();
        let mut drops = Vec::new();
        let mut moved = self.workbench.take().is_some();
        for i in (0..=4).chain(GRID) {
            let s = if i == 0 {
                std::mem::take(&mut self.cursor)
            } else {
                std::mem::take(&mut self.slots[i])
            };
            if !s.is_empty() {
                moved = true;
                let remainder = self.insert(s);
                if !remainder.is_empty() {
                    drops.push(remainder)
                }
            }
        }
        if moved {
            self.changed()
        }
        drops
    }
    fn quick_move(&mut self, i: usize) {
        let mut stack = std::mem::take(&mut self.slots[i]);
        if let Some(dst) = armor_slot(stack.item)
            && !self.is_open()
            && i >= 9
            && self.slots[dst].is_empty()
        {
            self.slots[dst] = stack;
            return;
        }
        if !self.is_open()
            && (9..OFF).contains(&i)
            && stack.item == Item::Shield
            && self.slots[OFF].is_empty()
        {
            self.slots[OFF] = stack;
            return;
        }
        match i {
            9..=35 => self.fill(&mut stack, MAIN..OFF),
            36..=44 => self.fill(&mut stack, 9..MAIN),
            _ => self.fill(&mut stack, 9..OFF),
        }
        self.slots[i] = stack;
    }
    fn pickup(&mut self, i: usize, right: bool) {
        if !accepts(i, self.cursor) {
            return;
        }
        let s = &mut self.slots[i];
        if self.cursor.is_empty() {
            let count = if right { s.count.div_ceil(2) } else { s.count };
            self.cursor = split(s, count)
        } else if s.is_empty() || same(*s, self.cursor) {
            transfer(&mut self.cursor, s, if right { 1 } else { u8::MAX });
        } else {
            std::mem::swap(&mut self.cursor, s)
        }
    }
    fn drag(&mut self, i: usize, button: u8) {
        let target = self.slots.get(i).map(|&s| (i, s, accepts(i, self.cursor)));
        if let Some((slots, amount)) = Drag::update(&mut self.drag, button, target, self.cursor) {
            for dst in slots {
                transfer(&mut self.cursor, &mut self.slots[dst], amount);
            }
        }
    }
    fn collect(&mut self, reverse: bool) {
        if self.cursor.is_empty() {
            return;
        }
        for full in [false, true] {
            for n in 1..=OFF {
                let slot = self.menu_slot(if reverse { OFF + 1 - n } else { n });
                let s = &mut self.slots[slot];
                if same(*s, self.cursor) && (s.count == s.max_stack()) == full {
                    transfer(s, &mut self.cursor, u8::MAX);
                }
            }
        }
    }
    // The crafting table hides armor and offhand. Its menu maps slots
    // 1..=9 to a dedicated grid and 10..=45 to storage and the hotbar.
    fn menu_slot(&self, slot: usize) -> usize {
        if slot > OFF {
            return usize::MAX;
        }
        if !self.is_open() {
            return slot;
        }
        match slot {
            0 => 0,
            1..=9 => GRID.start + slot - 1,
            _ => slot - 1,
        }
    }
    fn window(&self) -> u8 {
        if self.is_open() { WORKBENCH } else { 0 }
    }
    pub fn click(&mut self, mut data: &[u8]) -> io::Result<Vec<Stack>> {
        let container = int(&mut data)?;
        let state = int(&mut data)?;
        let slot = i16::from_be_bytes(bytes(&mut data)?);
        let [button] = bytes(&mut data)?;
        let mode = int(&mut data)?;
        validate_predictions(data, 46)?;
        if container != i32::from(self.window()) || state != self.state {
            self.drag = None;
            return Ok(vec![]);
        }
        let i = self.menu_slot(slot as usize);
        let mut drop = Stack::default();
        let before = (self.slots, self.cursor);
        if mode != 5 {
            self.drag = None
        }
        match mode {
            0 if slot == -999 && button <= 1 => {
                drop = split(&mut self.cursor, if button == 0 { u8::MAX } else { 1 })
            }
            5 if matches!((slot, button), (-999, 0 | 2 | 4 | 6) | (1..=45, 1 | 5)) => {
                self.drag(i, button)
            }
            5 => self.drag = None,
            _ if i == 0 => {
                // A stale preview must never mint an output. Resync the corrected
                // preview first; a subsequent click can craft the actual recipe.
                self.preview();
                if self.slots[0] != before.0[0] {
                    self.changed();
                    return Ok(vec![]);
                }
                let drops = self.craft(mode, button);
                if before != (self.slots, self.cursor) {
                    self.changed()
                }
                return Ok(drops);
            }
            _ if !(1..55).contains(&i) => (),
            0 if button <= 1 => self.pickup(i, button == 1),
            1 if button <= 1 && self.cursor.is_empty() => self.quick_move(i),
            2 if self.cursor.is_empty() && (button < 9 || button == 40) => {
                let dst = if button == 40 {
                    OFF
                } else {
                    MAIN + button as usize
                };
                if i != dst && accepts(i, self.slots[dst]) && accepts(dst, self.slots[i]) {
                    self.slots.swap(i, dst)
                }
            }
            4 if self.cursor.is_empty() && button <= 1 => {
                drop = split(&mut self.slots[i], if button == 0 { 1 } else { u8::MAX })
            }
            6 if button <= 1 && self.slots[i].is_empty() => self.collect(button == 1),
            _ => (),
        }
        if before != (self.slots, self.cursor) || !drop.is_empty() {
            if !conserved(&before, self, drop) {
                (self.slots, self.cursor) = before;
                self.drag = None;
                return Err(invalid());
            }
            self.preview();
            self.changed()
        }
        Ok(if drop.is_empty() { vec![] } else { vec![drop] })
    }
    pub fn resync(&self) -> Vec<Packet> {
        let mut body = vec![self.window()];
        var(&mut body, self.state);
        var(&mut body, 46);
        for slot in 0..=OFF {
            self.slots[self.menu_slot(slot)].encode(&mut body)
        }
        self.cursor.encode(&mut body);
        vec![(19, body)]
    }
    pub fn sync(&self) -> Vec<Packet> {
        if self.is_open() {
            return self.resync();
        }
        (MAIN..OFF)
            .chain(9..MAIN)
            .chain(5..9)
            .chain([OFF])
            .map(|slot| {
                let mut body = vec![0];
                var(&mut body, self.state);
                body.extend((slot as i16).to_be_bytes());
                self.slots[slot].encode(&mut body);
                (21, body)
            })
            .collect()
    }
    pub fn equipment(&self, id: i32) -> Packet {
        let mut body = Vec::new();
        var(&mut body, id);
        body.push(0);
        self.held(0).encode(&mut body);
        (105, body)
    }
    pub fn full_equipment(&self, id: i32) -> Packet {
        let mut body = Vec::new();
        var(&mut body, id);
        for (idx, slot) in [self.selected, OFF, 8, 7, 6, 5].into_iter().enumerate() {
            body.push(idx as u8 | if idx == 5 { 0 } else { 128 });
            self.slots[slot].encode(&mut body);
        }
        (105, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kit_swap_rebases_revision_and_wraps_at_15_bits() {
        let mut inv = Inventory::practice_kit(obsidian_practice::Kit::Classic);
        let old = inv.state_id();
        inv.after_swap(old);
        assert_eq!(inv.state_id(), old + 1);
        assert!(
            inv.click(&[0, old as u8, 0, 36, 1, 4, 0, 0])
                .unwrap()
                .is_empty()
        );
        assert_eq!(inv.held(0).item, Item::IronSword);
        inv.after_swap(32767);
        assert_eq!(inv.state_id(), 0);
    }

    #[test]
    fn layout_is_atomic_and_never_duplicates_a_stack() {
        let mut inv = Inventory::practice_kit(obsidian_practice::Kit::NoDebuff);
        let original = inv.slots;
        let state = inv.state_id();
        let mut order: Vec<_> = (0..36).rev().collect();
        for source in [27, 36, usize::MAX] {
            order[35] = source;
            assert!(!inv.apply_layout(&order));
        }
        assert!(!inv.apply_layout(&order[..35]));
        order.push(0);
        assert!(!inv.apply_layout(&order));
        assert_eq!(inv.slots, original);
        assert_eq!(inv.state_id(), state);
    }

    #[test]
    fn layout_preserves_equipment_and_rejects_stale_clicks() {
        let mut inv = Inventory::practice_kit(obsidian_practice::Kit::Combo);
        inv.slots[OFF] = Stack::new(Item::Shield, 1);
        inv.cursor = Stack::new(Item::Arrow, 3);
        click(&mut inv, -999, 0, 5);
        assert!(inv.drag.is_some());
        let state = inv.state_id();
        let old = inv.slots;
        let mut order: Vec<_> = (0..36).collect();
        order.rotate_right(1);
        assert!(inv.apply_layout(&order));
        assert!(inv.drag.is_none());
        assert_eq!(inv.slots[MAIN + 1], old[MAIN]);
        assert_eq!(inv.slots[9], old[OFF - 1]);
        assert_eq!(&inv.slots[..9], &old[..9]);
        assert_eq!(&inv.slots[OFF..], &old[OFF..]);
        assert_ne!(inv.state_id(), state);
        inv.click(&[0, state as u8, 0, 9, 0, 0, 0, 0]).unwrap();
        assert_eq!(inv.cursor, Stack::new(Item::Arrow, 3));
        order.rotate_left(2);
        assert!(inv.apply_layout(&order));
        assert_eq!(inv.slots, old);
    }

    #[test]
    fn practice_loadouts_are_valid_fresh_inventories() {
        use Item::*;
        use obsidian_practice::Kit;
        for kit in Kit::ALL {
            let inv = round_trip(&Inventory::practice_kit(kit));
            assert_eq!(inv.selected_slot(), 0);
            assert!(inv.held(1).is_empty() && inv.cursor.is_empty());
            assert!(inv.slots[..5].iter().all(|s| s.is_empty()));
            match kit {
                Kit::StickFight => assert_eq!(inv.held(0).item, Stick),
                Kit::Archer => {
                    assert_eq!(inv.held(0).item, Bow);
                    assert_eq!(inv.held(0).power, 2);
                    assert!(inv.has_arrow());
                }
                Kit::BedFight | Kit::FireballFight => {
                    assert_eq!(inv.held(0).item, StoneSword);
                    assert_eq!(inv.slots[37], Stack::new(WhiteWool, 64));
                    assert_eq!(
                        inv.slots[41].item.name() == "fire_charge",
                        kit == Kit::FireballFight
                    );
                }
                Kit::PearlFight => assert_eq!(inv.slots[37], Stack::new(EnderPearl, 16)),
                Kit::Bridge => {
                    assert!(inv.has_arrow());
                    assert_eq!(inv.slots[39], Stack::new(WhiteWool, 64));
                }
                Kit::Boxing => {
                    assert_eq!(inv.held(0).item, DiamondSword);
                    assert_eq!(inv.armor(), 0);
                    assert_eq!(inv.slots.iter().filter(|s| !s.is_empty()).count(), 1);
                }
                Kit::Sumo => assert!(inv.slots.iter().all(|s| s.is_empty())),
                Kit::Soup => {
                    assert_eq!(inv.held(0).item, DiamondSword);
                    assert_eq!(inv.armor(), 15);
                    assert_eq!(
                        inv.player_slots()
                            .iter()
                            .filter(|s| s.item == MushroomStew)
                            .count(),
                        35
                    );
                }
                Kit::Gapple => {
                    assert_eq!(inv.held(0).sharpness, 5);
                    assert_eq!(inv.slots[MAIN + 1], Stack::new(GoldenApple, 64));
                    assert_eq!(inv.protection(), 16);
                }
                Kit::Classic => {
                    assert_eq!(inv.held(0).item, IronSword);
                    assert_eq!(inv.armor(), 15);
                    assert_eq!(inv.slots[9], Stack::new(Arrow, 16));
                }
                Kit::NoDebuff => {
                    assert_eq!(inv.held(0).sharpness, 3);
                    assert_eq!(inv.armor(), 20);
                    assert_eq!(
                        inv.slots.iter().filter(|s| s.item == SplashHealing).count(),
                        31
                    );
                }
                Kit::BuildUhc => {
                    assert_eq!(inv.slots[38].power, 3);
                    assert_eq!(inv.slots[44].custom_name(), Some("Golden Head"));
                    assert_eq!(inv.slots[39], Stack::new(Cobblestone, 64));
                }
                Kit::Combo => {
                    assert_eq!(inv.held(0).sharpness, 5);
                    assert_eq!(inv.slots[MAIN + 1], Stack::new(GoldenApple, 32));
                    assert!(inv.slots[5..9].iter().all(|s| s.protection == 4));
                }
            }
        }
    }

    fn round_trip(inv: &Inventory) -> Inventory {
        let saved = inv.snapshot().unwrap();
        let bytes = serde_json::to_vec(&saved).unwrap();
        let restored = Inventory::restore(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(restored.snapshot().unwrap(), saved);
        assert_eq!(restored.slots, inv.slots);
        assert_eq!(restored.cursor, inv.cursor);
        restored
    }

    #[test]
    fn saved_equipment_components_and_potions_keep_their_identity() {
        let mut inv = Inventory::default();
        inv.select(8).unwrap();
        inv.slots[44] = Stack::new(Item::DiamondSword, 1).with_name("Schärfe 🗡");
        inv.damage(0, 77);
        assert!(inv.enchant("sharpness", 3));
        assert!(inv.enchant("knockback", 2));
        inv.slots[5] = Stack::new(Item::LeatherHelmet, 1);
        inv.slots[5].protection = 4;
        inv.slots[OFF] = Stack::new(Item::Shield, 1).with_name("Defender");
        for item in [Item::SplashHealing, Item::SplashSpeed, Item::SplashPoison] {
            inv.insert(Stack::new(item, 1));
        }
        let loaded = round_trip(&inv);
        assert_eq!(loaded.full_equipment(27), inv.full_equipment(27));
        assert_eq!(loaded.resume_packets()[0], (108, vec![8]));
        assert_eq!(loaded.resume_packets()[1].0, 19);
    }

    #[test]
    fn autosave_during_drag_keeps_inputs_and_discards_transient_state() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::OakLog, 3));
        click(&mut inv, 36, 0, 0);
        click(&mut inv, 1, 1, 0);
        click(&mut inv, -999, 0, 5);
        click(&mut inv, 2, 1, 5);
        assert!(inv.drag.is_some());
        let mut restored = round_trip(&inv);
        assert!(inv.drag.is_some());
        assert!(restored.drag.is_none());
        assert_eq!(restored.state, 0);
        assert_eq!(restored.slots[0], Stack::new(Item::OakPlanks, 4));
        assert!(restored.close().is_empty());
        assert_eq!(restored.held(0), Stack::new(Item::OakLog, 3));
        assert!(restored.slots[0].is_empty());
    }

    #[test]
    fn full_workbench_returns_overflow_exactly_once() {
        let mut inv = Inventory::default();
        inv.slots[9..OFF].fill(Stack::new(Item::Stone, 64));
        inv.open_workbench();
        inv.set_workbench_origin([12, 64, -26]);
        inv.slots[GRID].fill(Stack::new(Item::Diamond, 1));
        inv.cursor = Stack::new(Item::GoldenApple, 2);
        inv.preview();
        assert_eq!(inv.slots[0].item, Item::DiamondBlock);
        let mut loaded = round_trip(&inv);
        let (_, drops) = loaded.close_packets();
        assert_eq!(drops.len(), 10);
        assert_eq!(drops[0], Stack::new(Item::GoldenApple, 2));
        assert_eq!(drops[1..], [Stack::new(Item::Diamond, 1); 9]);
        assert!(loaded.close().is_empty());
        let mut closed = round_trip(&loaded);
        assert!(closed.close().is_empty());
        assert_eq!(closed.slots[9..OFF], inv.slots[9..OFF]);
    }

    #[test]
    fn invalid_save_never_imports_items_into_reserved_slots() {
        let mut inv = Inventory::default();
        inv.sword();
        let saved = inv.snapshot().unwrap();
        for slot in [0, 5, 46, 54, 55, 255] {
            let mut bad = saved.clone();
            bad.slots[0].slot = slot;
            assert!(Inventory::restore(bad).is_err());
        }
        let mut bad = saved.clone();
        bad.slots.push(bad.slots[0].clone());
        assert!(Inventory::restore(bad).is_err());
        let mut bad = saved.clone();
        bad.version = 2;
        assert!(Inventory::restore(bad).is_err());
        let mut bad = saved;
        bad.selected = 9;
        assert!(Inventory::restore(bad).is_err());
    }

    fn click(inv: &mut Inventory, slot: i16, button: u8, mode: u8) -> Vec<Stack> {
        let [a, b] = slot.to_be_bytes();
        inv.click(&[inv.window(), inv.state as u8, a, b, button, mode, 0, 0])
            .unwrap()
    }
    #[test]
    fn changing_drag_button_mid_gesture_cancels_the_whole_transaction() {
        let mut inv = Inventory {
            cursor: Stack::new(Item::Stone, 12),
            ..Inventory::default()
        };
        for (slot, button) in [(-999, 0), (9, 1), (10, 5), (-999, 2)] {
            click(&mut inv, slot, button, 5);
        }
        assert_eq!(inv.cursor.count, 12);
        assert!(inv.slots[9].is_empty() && inv.slots[10].is_empty());
        assert!(!inv.dragging());
    }
    #[test]
    fn cursor_splits_drag_collect_and_drop_preserve_count() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::Arrow, 15));
        click(&mut inv, 36, 1, 0);
        assert_eq!(inv.cursor.count, 8);
        click(&mut inv, -999, 0, 5);
        for slot in [9, 10, 10, 11, 5] {
            click(&mut inv, slot, 1, 5);
        }
        click(&mut inv, -999, 2, 5);
        assert_eq!(inv.cursor.count, 2);
        assert_eq!(inv.slots[9].count, 2);
        assert!(inv.slots[5].is_empty());
        click(&mut inv, 12, 0, 6);
        assert_eq!(inv.cursor.count, 15);
        assert_eq!(click(&mut inv, -999, 1, 0), [Stack::new(Item::Arrow, 1)]);
        assert!(inv.close().is_empty());
        assert_eq!(inv.held(0).count, 14);
        assert_eq!(click(&mut inv, 36, 1, 4), [Stack::new(Item::Arrow, 14)]);
        assert!(!inv.take_arrow());
    }
    #[test]
    fn stale_recipe_preview_never_yields_an_item() {
        let mut inv = Inventory::default();
        inv.slots[0] = Stack::new(Item::Diamond, 64);
        let revision = inv.state;
        assert!(click(&mut inv, 0, 1, 4).is_empty());
        assert_ne!(inv.state, revision);
        assert!(inv.cursor.is_empty());
        assert!(inv.slots.iter().all(|s| s.is_empty()));
    }
    #[test]
    fn ledger_includes_cursor_drop_and_components() {
        let mut inv = Inventory::default();
        let stack = Stack::new(Item::Stone, 2).with_name("A");
        inv.slots[MAIN] = stack;
        let before = (inv.slots, inv.cursor);
        inv.cursor = split(&mut inv.slots[MAIN], 1);
        let drop = split(&mut inv.slots[MAIN], 1);
        assert!(conserved(&before, &inv, drop));
        assert!(!conserved(&before, &inv, stack));
        assert!(!conserved(
            &before,
            &inv,
            Stack::new(Item::Stone, 1).with_name("B")
        ));
        assert!(!conserved(&before, &inv, Stack::default()));
    }
    #[test]
    fn stale_or_forged_click_cannot_replace_server_stacks() {
        let mut inv = Inventory::default();
        inv.sword();
        let snapshot = inv.resync();
        for click in [
            [0, 0, 0, 9, 0, 2, 0, 0],
            [1, 1, 0, 9, 0, 2, 0, 0],
            [0, 1, 0, 36, 0, 3, 0, 0],
            [0, 1, 0, 5, 0, 2, 0, 0],
        ] {
            inv.click(&click).unwrap();
            assert_eq!(inv.resync(), snapshot);
        }
        assert!(inv.click(&[0, 1, 0, 9, 4, 2, 1, 0]).is_err());
        assert_eq!(inv.resync(), snapshot);
        assert!(inv.select(9).is_err());
        assert!(inv.select(-1).is_err());
        click(&mut inv, 36, 40, 2);
        assert_eq!(inv.held(1).item, Item::DiamondSword);
        assert_eq!(inv.weapon(), "air");
        inv.swap_hands();
        assert_eq!(inv.weapon(), "diamond_sword");
    }
    #[test]
    fn equip_enchant_and_break() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::DiamondHelmet, 1));
        assert!(inv.enchant("protection", 4));
        assert!(!inv.enchant("sharpness", 3));
        click(&mut inv, 36, 0, 1);
        assert_eq!(inv.armor(), 3);
        assert_eq!(inv.protection(), 4);
        inv.wear_armor(363);
        assert_eq!(inv.armor(), 0);
        for (i, item) in ARMOR.into_iter().enumerate() {
            inv.slots[5 + i] = Stack::new(item, 1);
        }
        inv.sword();
        inv.slots[9] = Stack::new(Item::Arrow, 64);
        assert_eq!(inv.armor(), 20);
        assert!(inv.enchant("sharpness", 5));
        assert!(!inv.enchant("knockback", 3));
        assert!(inv.take_arrow());
        assert_eq!(inv.slots[9].count, 63);
        inv.damage(0, 1561);
        assert!(inv.held(0).is_empty());
        assert_eq!(inv.sync().len(), 41);
        assert_eq!(inv.full_equipment(1).1[1], 128);
    }
    #[test]
    fn craft_shift_click_consumes_only_what_fits() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::OakLog, 3));
        click(&mut inv, 36, 0, 0);
        click(&mut inv, 1, 0, 0);
        assert_eq!(inv.slots[0], Stack::new(Item::OakPlanks, 4));
        inv.slots[9..=44].fill(Stack::new(Item::Stone, 64));
        inv.slots[36] = Stack::new(Item::OakPlanks, 58);
        click(&mut inv, 0, 0, 1);
        assert_eq!(inv.slots[36].count, 62);
        assert_eq!(inv.slots[1].count, 2);
        assert_eq!(inv.close(), [Stack::new(Item::OakLog, 2)]);
        assert!(inv.slots[0].is_empty());
    }

    #[test]
    fn craft_vertical_or_horizontal_and_reject_invalid_placements() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::OakPlanks, 2));
        click(&mut inv, 36, 0, 0);
        click(&mut inv, 2, 1, 0);
        click(&mut inv, 4, 0, 0);
        assert_eq!(inv.slots[0], Stack::new(Item::Stick, 4));
        click(&mut inv, 4, 0, 0);
        click(&mut inv, 3, 0, 0);
        assert!(inv.slots[0].is_empty());
        click(&mut inv, 3, 0, 0);
        click(&mut inv, 1, 0, 0);
        assert_eq!(inv.slots[0], Stack::new(Item::OakPressurePlate, 1));
        click(&mut inv, 0, 0, 0);
        assert_eq!(inv.cursor, Stack::new(Item::OakPressurePlate, 1));
        assert!(inv.slots[..5].iter().all(|s| s.is_empty()));
    }
    #[test]
    fn mixed_materials_and_custom_names() {
        let mut inv = Inventory::default();
        for item in [
            Item::IronHelmet,
            Item::GoldenChestplate,
            Item::DiamondLeggings,
            Item::LeatherBoots,
        ] {
            inv.insert(Stack::new(item, 1));
            assert!(inv.equip(0));
        }
        assert_eq!(inv.armor(), 14);
        inv.insert(Stack::new(Item::Stone, 3).with_name("A"));
        inv.insert(Stack::new(Item::Stone, 2).with_name("B"));
        assert_eq!(inv.held(0).count, 3);
    }
    #[test]
    fn workbench_window_maps_slots_and_crafts_pickaxe() {
        use Item::*;
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Diamond, 3));
        inv.insert(Stack::new(Stick, 2));
        inv.slots[5] = Stack::new(IronHelmet, 1);
        let frames = inv.open_workbench();
        assert_eq!(&frames[0].1[..2], &[71, 13]);
        assert_eq!(frames[1].0, 19);
        assert_eq!(&frames[1].1[..3], &[71, 3, 46]);
        inv.set_workbench_origin([7, 64, 7]);
        assert!(!inv.out_of_reach([8., 64., 8.]));
        assert!(inv.out_of_reach([16., 64., 8.]));
        // Player hotbar now occupies menu slots 37 through 45.
        click(&mut inv, 37, 0, 0);
        for i in [1, 2, 3] {
            click(&mut inv, i, 1, 0);
        }
        click(&mut inv, 38, 0, 0);
        for i in [5, 8] {
            click(&mut inv, i, 1, 0);
        }
        assert_eq!(inv.slots[0], Stack::new(DiamondPickaxe, 1));
        click(&mut inv, 0, 0, 1);
        assert_eq!(inv.held(0), Stack::new(DiamondPickaxe, 1));
        assert!(inv.slots[GRID].iter().all(|s| s.is_empty()));
        assert_eq!(inv.armor(), 2);
        let (packets, drops) = inv.close_packets();
        assert_eq!(packets[0], (18, vec![71]));
        assert!(drops.is_empty());
        assert!(!inv.is_open());
    }

    #[test]
    fn workbench_close_returns_inputs_not_preview() {
        let mut inv = Inventory::default();
        inv.insert(Stack::new(Item::OakLog, 3));
        inv.open_workbench();
        click(&mut inv, 37, 0, 0);
        click(&mut inv, 9, 1, 0);
        assert_eq!(inv.slots[0].item, Item::OakPlanks);
        assert!(inv.close().is_empty());
        assert_eq!(inv.held(0), Stack::new(Item::OakLog, 3));
        assert_eq!(inv.slots.iter().filter(|s| !s.is_empty()).count(), 1);
        assert!(inv.cursor.is_empty());
    }

    #[test]
    fn workbench_shapes_move_mirror_and_reject_wrong_materials() {
        use Item::*;
        let result = |items: [Item; 9]| workbench_recipe(&items.map(|i| Stack::new(i, 1)));
        assert_eq!(
            result([Air, Air, IronIngot, Air, Air, IronIngot, Air, Air, Stick]).item,
            IronSword
        );
        assert_eq!(
            result([
                Air,
                Cobblestone,
                Cobblestone,
                Air,
                Stick,
                Cobblestone,
                Air,
                Stick,
                Air
            ])
            .item,
            StoneAxe
        );
        assert_eq!(
            result([Diamond, Diamond, Air, Diamond, Stick, Air, Air, Stick, Air]).item,
            DiamondAxe
        );
        assert_eq!(
            result([
                IronIngot, Diamond, Air, Diamond, Stick, Air, Air, Stick, Air
            ])
            .item,
            Air
        );
        assert_eq!(
            result([
                Air, Air, Air, Leather, Leather, Leather, Leather, Air, Leather
            ])
            .item,
            LeatherHelmet
        );
        assert_eq!(result([GoldIngot; 9]).item, GoldBlock);
        assert_eq!(
            result([Air, Air, Air, Wheat, Wheat, Wheat, Air, Air, Air]).item,
            Bread
        );
    }

    #[test]
    fn validate_complete_predictions_before_mutating() {
        let mut inv = Inventory::default();
        inv.sword();
        let start = inv.snapshot().unwrap();
        // One predicted empty slot, then a cursor holding one stone with
        // one added component hash and an empty set of removed components.
        let mut body = vec![
            0, 1, 0, 36, 0, 0, 1, 0, 36, 0, 1, 1, 1, 1, 3, 12, 34, 56, 78, 0,
        ];
        for end in 0..body.len() {
            assert!(inv.click(&body[..end]).is_err());
            assert_eq!(inv.snapshot().unwrap(), start);
        }
        body.push(99);
        assert!(inv.click(&body).is_err());
        body.pop();
        assert!(inv.click(&body).unwrap().is_empty());
        // The real server slot wins even when client-side prediction differs.
        assert_eq!(inv.cursor().item, Item::DiamondSword);
        assert!(validate_predictions(&[2, 0, 4, 0, 0, 4, 0, 0], 46).is_err());
        assert!(validate_predictions(&[1, 0, 46, 0, 0], 46).is_err());
    }

    #[test]
    fn shift_and_number_keys_respect_equipment_and_collection_order() {
        let mut inv = Inventory::default();
        inv.slots[9] = Stack::new(Item::Shield, 1);
        click(&mut inv, 9, 0, 1);
        assert_eq!(inv.held(1).item, Item::Shield);
        inv.slots[36] = Stack::new(Item::DiamondHelmet, 1);
        click(&mut inv, 5, 0, 2);
        assert_eq!(inv.armor(), 3);
        inv.slots[36] = Stack::new(Item::Bread, 64);
        click(&mut inv, 5, 0, 2);
        assert_eq!(inv.armor(), 3);
        inv.slots[9] = Stack::new(Item::Bread, 6).with_name("custom");
        inv.slots[11] = Stack::new(Item::Bread, 40);
        inv.slots[12] = Stack::new(Item::Bread, 40);
        inv.cursor = Stack::new(Item::Bread, 4);
        click(&mut inv, 10, 1, 6);
        assert_eq!(inv.cursor.count, 64);
        assert_eq!(inv.slots[11].count, 20);
        assert!(inv.slots[12].is_empty());
        assert_eq!(inv.slots[9].count, 6);
        assert_eq!(inv.slots[36].count, 64);
    }

    #[test]
    fn crafting_repair_and_anvil_recipe() {
        use Item::*;
        let mut inv = Inventory::default();
        let mut item = Stack::new(IronSword, 1).with_name("Test");
        item.damage = 200;
        assert!(item.enchant("sharpness", 3));
        inv.slots[1] = item;
        inv.slots[3] = item;
        inv.preview();
        click(&mut inv, 0, 0, 2);
        assert_eq!(inv.held(0).damage, 138);
        assert_eq!(inv.held(0).sharpness, 0);
        assert!(inv.held(0).custom_name().is_none());
        let recipe = [
            IronBlock, IronBlock, IronBlock, Air, IronIngot, Air, IronIngot, IronIngot, IronIngot,
        ];
        assert_eq!(
            workbench_recipe(&recipe.map(|i| Stack::new(i, 1))).item,
            Anvil
        );
    }

    #[test]
    fn containers_are_returned_once_only_after_crafting_succeeds() {
        let mut inv = Inventory::default();
        inv.slots[1] = Stack::new(Item::WaterBucket, 1);
        inv.slots[0] = Stack::new(Item::Stone, 1);
        inv.cursor = Stack::new(Item::Stick, 1);
        let before = inv.slots;
        assert!(inv.craft(0, 0).is_empty());
        assert_eq!(inv.slots, before);
        inv.cursor = Stack::default();
        assert!(inv.craft(0, 0).is_empty());
        assert_eq!(inv.slots[1], Stack::new(Item::Bucket, 1));
        assert_eq!(inv.cursor, Stack::new(Item::Stone, 1));
        assert!(inv.craft(0, 0).is_empty());
        assert_eq!(inv.slots[1], Stack::new(Item::Bucket, 1));
        assert_eq!(inv.cursor, Stack::new(Item::Stone, 1));
    }

    #[test]
    fn stacked_honey_bottles_return_glass_to_inventory_or_drop() {
        let Some(honey) = Item::from_name("honey_bottle") else {
            return;
        };
        let mut inv = Inventory::default();
        inv.slots[1] = Stack::new(honey, 3);
        let mut drops = vec![];
        inv.consume_recipe(&mut drops);
        assert_eq!(inv.slots[1], Stack::new(honey, 2));
        assert_eq!(inv.slots[MAIN], Stack::new(Item::GlassBottle, 1));
        assert!(drops.is_empty());
        inv.slots[9..OFF].fill(Stack::new(Item::Stone, 64));
        inv.consume_recipe(&mut drops);
        assert_eq!(drops, [Stack::new(Item::GlassBottle, 1)]);
        inv.consume_recipe(&mut drops);
        assert_eq!(inv.slots[1], Stack::new(Item::GlassBottle, 1));
        assert_eq!(drops.len(), 1);
    }

    #[test]
    fn overflow_and_stack_limits() {
        let mut inv = Inventory::default();
        for _ in 0..36 {
            assert!(inv.insert(Stack::new(Item::EnderPearl, 16)).is_empty())
        }
        assert!(inv.consume(0, 2));
        assert_eq!(inv.insert(Stack::new(Item::EnderPearl, 16)).count, 14);
        assert!(!inv.consume(0, 17));
        assert_eq!(inv.take_drop(false).count, 1);
        assert_eq!(inv.take_drop(true).count, 15);
    }
}
