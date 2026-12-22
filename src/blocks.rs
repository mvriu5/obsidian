//! Immutable flat or void terrain with sparse edits grouped by chunk.
#[path = "dynamics.rs"]
mod dynamics;
#[path = "mechanisms.rs"]
mod mechanisms;
use crate::stack::{Item, Stack};
use crate::wire::{Packet, bytes, int, invalid, var};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
};

type Cell = [i32; 3];
type Point = [f64; 3];
const ACTION: i32 = 41;
const USE_ON: i32 = 66;
const FACES: [Cell; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

type Column = [i32; 2];
type SharedColumn<T> = Arc<BTreeMap<Cell, T>>;
pub(crate) type BlockColumn = SharedColumn<i32>;
type Snapshot = Vec<(Cell, i32)>;
#[derive(Clone, Default)]
struct Edits {
    hoppers: BTreeSet<Cell>,
    lights: BTreeMap<Column, SharedColumn<u8>>,
    light_revision: u64,
    active: BTreeSet<(u64, Cell)>,
    columns: BTreeMap<Column, SharedColumn<i32>>,
    count: usize,
    revision: u64,
}
fn emission(state: i32) -> u8 {
    match state {
        4926 => 14,
        105..=120 | 4962 | 9099 | 9106 | 15152 | 37550 | 37556 => 15,
        17655 => 3,
        _ => 0,
    }
}
struct Mining {
    world: String,
    cell: Cell,
    state: i32,
    tool: Stack,
    finish: u64,
}
#[derive(Default)]
pub struct Blocks {
    regions: BTreeMap<String, Vec<crate::settings::Region>>,
    clock: u64,
    // Most recently used immutable bases. Active matches retain their own references.
    templates: Vec<(usize, obsidian_practice::Kit, Edits)>,
    maps: BTreeMap<String, Edits>,
    arenas: BTreeMap<String, (usize, Edits)>,
    void: BTreeSet<String>,
    digging: BTreeMap<i32, Mining>,
    revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    Water,
    Lava,
    Ladder,
    Fire,
    Slime,
    Web,
    Ice,
    BlueIce,
    SoulSand,
    Hay,
    Other,
}

fn column([x, _, z]: Cell) -> Column {
    [x.div_euclid(16), z.div_euclid(16)]
}

macro_rules! states {
    ($($name:literal => $id:literal),* $(,)?)=>{
        pub fn state_id(name:&str)->Option<i32>{
            match name.strip_prefix("minecraft:").unwrap_or(name){
                $($name=>Some($id),)*
                _=>None,
            }
        }
        pub fn state_name(id:i32)->Option<&'static str>{
            match id{
                90..=104=>Some("minecraft:water"),106..=120=>Some("minecraft:lava"),
                5543|5545..=5566=>Some("minecraft:chest"),13494..=13502=>Some("minecraft:hopper"),
                7310|7312|7314=>Some("minecraft:ladder"),
                16003|16007=>Some("minecraft:oak_slab"),
                16075|16079=>Some("minecraft:stone_slab"),
                16099|16103=>Some("minecraft:cobblestone_slab"),
                5464|5484|5494|5504|5514|5524|5534=>Some("minecraft:oak_stairs"),
                7336|7356|7366|7376|7386|7396|7406=>Some("minecraft:cobblestone_stairs"),
                $($id=>Some(concat!("minecraft:",$name)),)*
                _=>None,
            }
        }
    }
}
// Default states, Java protocol 779. Non-default ladder orientations
// are retained when placing blocks and restoring native snapshots.
states! {
"air"=>0,
"bedrock"=>88,
"fire"=>4962,
"water"=>89,
"lava"=>105,
"stone"=>1,
"granite"=>2,
"polished_granite"=>3,
"diorite"=>4,
"polished_diorite"=>5,
"andesite"=>6,
"polished_andesite"=>7,
"grass_block"=>9,
"dark_oak_log"=>158,
"cherry_leaves"=>434,
"flowering_azalea_leaves"=>658,
"pink_wool"=>2415,
"magenta_wool"=>2411,
"light_blue_stained_glass"=>9184,
"cyan_stained_glass"=>9190,
"purple_stained_glass"=>9191,
"quartz_pillar"=>13506,
"dark_prismarine"=>14893,
"sea_lantern"=>15152,
"smooth_quartz"=>16154,
"purpur_block"=>17512,
"warped_planks"=>25219,
"polished_blackstone_bricks"=>26429,
"calcite"=>31358,
"oxidized_copper"=>33219,
"moss_block"=>35829,
"deepslate_tiles"=>36715,
"ochre_froglight"=>37550,
"pearlescent_froglight"=>37556,
"dirt"=>10,
"cobblestone"=>14,
"oak_planks"=>15,
"sand"=>121,
"gravel"=>127,
"coal_ore"=>136,
"iron_ore"=>134,
"copper_ore"=>33224,
"gold_ore"=>132,
"diamond_ore"=>6863,
"coal_block"=>15173,
"amethyst_block"=>27588,
"iron_block"=>3831,
"copper_block"=>33216,
"gold_block"=>3830,
"diamond_block"=>6865,
"netherite_block"=>26004,
"oak_log"=>140,
"oak_wood"=>211,
"oak_leaves"=>294,
"glass"=>661,
"lapis_block"=>664,
"sandstone"=>677,
"cobweb"=>2362,
"white_wool"=>2409,
"brown_mushroom"=>3828,
"red_mushroom"=>3829,
"sugar_cane"=>9028,
"oak_slab"=>16005,
"stone_slab"=>16077,
"cobblestone_slab"=>16101,
"cobblestone_stairs"=>7346,
"oak_fence"=>9079,
"oak_trapdoor"=>9212,
"iron_bars"=>10136,
"glass_pane"=>10478,
"enchanting_table"=>11598,
"ender_chest"=>11731,
"redstone_torch"=>8555,
"hopper"=>13493,
"lever"=>8448,
"bricks"=>3832,
"mossy_cobblestone"=>4924,
"obsidian"=>4925,
"torch"=>4926,
"chest"=>5544,
"crafting_table"=>6866,
"furnace"=>6884,
"ladder"=>7308,
"snow"=>8589,
"ice"=>8597,
"packed_ice"=>15174,
"blue_ice"=>19461,
"soul_sand"=>9081,
"snow_block"=>8598,
"cactus"=>9010,
"clay"=>9027,
"pumpkin"=>10479,
"carved_pumpkin"=>9102,
"jack_o_lantern"=>9106,
"glowstone"=>9099,
"stone_bricks"=>9901,
"melon"=>10480,
"vine"=>10536,
"nether_bricks"=>11481,
"end_stone"=>11624,
"end_stone_bricks"=>17602,
"emerald_block"=>11882,
"oak_stairs"=>5474,
"anvil"=>13375,
"quartz_block"=>13503,
"hay_block"=>15154,
"magma_block"=>17655,
"redstone_block"=>13491,
"slime_block"=>14792,
"tnt"=>3834,
"stone_button"=>8574,
"oak_button"=>12840,
"stone_pressure_plate"=>8464,
"oak_pressure_plate"=>8530,
"iron_trapdoor"=>14842,
"rail"=>7316,
}
fn blocks_motion(state: i32) -> bool {
    !matches!(
        state,
        0 | 89
            ..=120
                | 2362
                | 3828
                | 3829
                | 4926
                | 4962
                | 7308
                | 7310
                | 7312
                | 7314
                | 7316
                | 8448
                | 8464
                | 8530
                | 8555
                | 8574
                | 8589
                | 9028
                | 10536
                | 12840
    )
}

// State offsets from the dry lower half in protocol 779.
fn slab(state: i32) -> Option<(i32, i32)> {
    let base = match state {
        16003 | 16005 | 16007 => 16005,
        16075 | 16077 | 16079 => 16077,
        16099 | 16101 | 16103 => 16101,
        _ => return None,
    };
    Some((base, state - base))
}
fn stair_direction(yaw: f32) -> i32 {
    [1, 2, 0, 3][((yaw.rem_euclid(360.) + 45.) / 90.) as usize % 4]
}

// Collision shapes in sixteenths of a block.
fn boxes(state: i32) -> &'static [[u8; 6]] {
    match state {
        16005 | 16077 | 16101 => &[[0, 0, 0, 16, 8, 16]], // bottom slab
        16003 | 16075 | 16099 => &[[0, 8, 0, 16, 16, 16]],
        // Thin ladder against its supporting block. Climbing still uses the feet cell.
        7308 => &[[0, 0, 13, 16, 16, 16]],
        7310 => &[[0, 0, 0, 16, 16, 3]],
        7312 => &[[13, 0, 0, 16, 16, 16]],
        7314 => &[[0, 0, 0, 3, 16, 16]],
        5464 | 7336 => &[[0, 8, 0, 16, 16, 16], [0, 0, 0, 16, 8, 8]],
        5484 | 7356 => &[[0, 8, 0, 16, 16, 16], [0, 0, 8, 16, 8, 16]],
        5504 | 7376 => &[[0, 8, 0, 16, 16, 16], [0, 0, 0, 8, 8, 16]],
        5524 | 7396 => &[[0, 8, 0, 16, 16, 16], [8, 0, 0, 16, 8, 16]],
        5494 | 7366 => &[[0, 0, 0, 16, 8, 16], [0, 8, 8, 16, 16, 16]],
        5514 | 7386 => &[[0, 0, 0, 16, 8, 16], [0, 8, 0, 8, 16, 16]],
        5534 | 7406 => &[[0, 0, 0, 16, 8, 16], [8, 8, 0, 16, 16, 16]],
        5474 | 7346 => &[[0, 0, 0, 16, 8, 16], [0, 8, 0, 16, 16, 8]],
        9212 | 14842 => &[[0, 0, 0, 16, 3, 16]], // closed trapdoor
        5543..=5566 | 11731 => &[[1, 0, 1, 15, 14, 15]],
        11598 => &[[0, 0, 0, 16, 12, 16]],
        10136 | 10478 => &[[7, 0, 7, 9, 16, 9]],
        9079 => &[[6, 0, 6, 10, 24, 10]],
        9010 => &[[1, 0, 1, 15, 15, 15]],
        9081 => &[[0, 0, 0, 16, 14, 16]],
        13375 => &[
            [2, 0, 0, 14, 4, 16],
            [4, 4, 3, 12, 5, 13],
            [6, 5, 4, 10, 10, 12],
            [3, 10, 0, 13, 16, 16],
        ],
        _ if blocks_motion(state) => &[[0, 0, 0, 16, 16, 16]],
        _ => &[],
    }
}

fn intersects_ray(from: Point, to: Point, lo: Point, hi: Point) -> bool {
    let (mut start, mut end) = (0_f64, 1_f64);
    for i in 0..3 {
        let delta = to[i] - from[i];
        if delta.abs() < 1e-10 {
            if from[i] < lo[i] || from[i] >= hi[i] {
                return false;
            }
        } else {
            let a = (lo[i] - from[i]) / delta;
            let b = (hi[i] - from[i]) / delta;
            start = start.max(a.min(b));
            end = end.min(a.max(b));
            if start > end {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
fn mining(state: i32, tool: Item) -> (u64, Option<Item>) {
    mining_stack(state, Stack::new(tool, 1))
}
fn mining_stack(state: i32, stack: Stack) -> (u64, Option<Item>) {
    use Item::*;
    let tool = stack.item;
    let Some(block) = state_name(state).and_then(Item::from_name) else {
        return (0, None);
    };
    let shovel = tool.name().ends_with("_shovel");
    let axe = tool.name().ends_with("_axe");
    let pick = tool.is_pickaxe();
    let (hardness, effective, required) = match block {
        Torch | SlimeBlock | Tnt | BrownMushroom | RedMushroom | SugarCane => (0., false, 0),
        Glass | GlassPane => (0.3, false, 0),
        Ice | PackedIce => (0.5, pick, 0),
        BlueIce => (2.8, pick, 0),
        SoulSand => (0.5, shovel, 0),
        WhiteWool => (0.8, false, 0),
        OakPlanks | OakWood | OakLog | OakStairs | OakSlab | OakFence => (2., axe, 0),
        OakTrapdoor => (3., axe, 0),
        Chest | CraftingTable => (2.5, axe, 0),
        Ladder => (0.4, axe, 0),
        GrassBlock | Gravel => (0.6, shovel, 0),
        Dirt | Sand | Clay => (0.5, shovel, 0),
        SnowBlock | Snow => (0.2, shovel, 0),
        OakLeaves | Vine => (0.2, false, 0),
        Cobweb => (4., false, 0),
        Cobblestone | CobblestoneSlab | StoneSlab | CobblestoneStairs | Bricks
        | MossyCobblestone => (2., pick, 1),
        Obsidian | NetheriteBlock => (50., pick, 4),
        GoldOre | DiamondOre | DiamondBlock | GoldBlock | EmeraldBlock => (3., pick, 3),
        IronOre | CopperOre | IronBlock | CopperBlock => (3., pick, 2),
        CoalOre => (3., pick, 1),
        Furnace => (3.5, pick, 1),
        Anvil | EnchantingTable | IronBars => (5., pick, 1),
        Hopper => (3., pick, 1),
        EnderChest => (22.5, pick, 1),
        RedstoneTorch => (0., false, 0),
        Lever => (0.5, false, 0),
        _ => (1.5, pick, 1),
    };
    let harvest = required == 0 || pick && tool.tier() >= required;
    let speed = if matches!(block, Cobweb | OakLeaves) && tool == Shears {
        15.
    } else if block == WhiteWool && tool == Shears {
        5.
    } else if block == Cobweb && tool.is_sword() {
        15.
    } else if effective {
        tool.mining_speed()
    } else {
        1.
    };
    let speed = if speed > 1. && stack.efficiency > 0 {
        speed + f32::from(stack.efficiency.min(5)).powi(2) + 1.
    } else {
        speed
    };
    let divisor = if harvest { 30. } else { 100. };
    let ticks = (hardness * divisor / speed).ceil() as u64;
    let drop = match block {
        _ if !harvest => None,
        Glass | GlassPane | Ice | PackedIce | BlueIce => None,
        CoalOre => Some(Coal),
        DiamondOre => Some(Diamond),
        Cobweb if tool == Shears => Some(Cobweb),
        Cobweb if tool.is_sword() => Some(String),
        Cobweb => None,
        Snow | SnowBlock if shovel => Some(Snowball),
        Snow | SnowBlock => None,
        Stone => Some(Cobblestone),
        GrassBlock => Some(Dirt),
        _ => Some(block),
    };
    (if ticks <= 1 { 0 } else { ticks * 50 }, drop)
}

pub struct Change {
    pub reply: Vec<Packet>,
    pub broadcast: Vec<Packet>,
    pub placed: bool,
    pub destination: Cell,
    pub broken: bool,
    pub drop_item: Option<Item>,
    pub drop_count: u8,
}

fn pack([x, y, z]: Cell) -> [u8; 8] {
    let bits = (i64::from(x) << 38) | ((i64::from(z) & 0x3ff_ffff) << 12) | (i64::from(y) & 4095);
    bits.to_be_bytes()
}
fn unpack(raw: [u8; 8]) -> Cell {
    let n = i64::from_be_bytes(raw);
    [
        (n >> 38) as i32,
        (n << 52 >> 52) as i32,
        (n << 26 >> 38) as i32,
    ]
}
fn update(cell: Cell, state: i32) -> Packet {
    let mut body = pack(cell).to_vec();
    var(&mut body, state);
    (9, body)
}
fn shape_overlaps(pos: Point, cell: Cell, state: i32) -> bool {
    boxes(state).iter().any(|b| {
        (0..3).all(|axis| {
            let base = f64::from(cell[axis]);
            let (low, high) = if axis == 1 { (0., 1.8) } else { (0.3, 0.3) };
            pos[axis] - low < base + f64::from(b[axis + 3]) / 16.
                && pos[axis] + high > base + f64::from(b[axis]) / 16.
        })
    })
}
fn overlaps([px, py, pz]: Point, cell: Cell) -> bool {
    let [x, y, z] = cell.map(f64::from);
    px + 0.3 > x
        && px - 0.3 < x + 1.
        && py + 1.8 > y
        && py < y + 1.
        && pz + 0.3 > z
        && pz - 0.3 < z + 1.
}

impl Blocks {
    pub fn dashboard_cells(&self, world: &str) -> usize {
        self.maps.get(world).map_or(0, |m| m.count)
    }
    pub fn is_void(&self, world: &str) -> bool {
        self.void.contains(world)
    }

    pub fn set_void(&mut self, world: &str, enabled: bool) {
        if self.is_void(world) == enabled {
            return;
        }
        if enabled {
            self.void.insert(world.to_owned());
        } else {
            self.void.remove(world);
        }
        self.digging.retain(|_, m| m.world != world);
        self.revision += 1;
        self.maps.entry(world.to_owned()).or_default().revision = self.revision;
    }

    pub fn solid(&self, world: &str, cell: Cell) -> bool {
        blocks_motion(self.state(world, cell))
    }

    pub fn shapes(&self, world: &str, cell: Cell) -> impl Iterator<Item = (Point, Point)> + use<> {
        boxes(self.state(world, cell)).iter().map(move |b| {
            let corner = |offset: usize| {
                std::array::from_fn(|i| f64::from(cell[i]) + f64::from(b[i + offset]) / 16.)
            };
            (corner(0), corner(3))
        })
    }
    fn state(&self, world: &str, cell: Cell) -> i32 {
        if cell[1] < 64 {
            return i32::from(!self.is_void(world) || crate::world::island(cell));
        }
        self.maps
            .get(world)
            .and_then(|map| map.columns.get(&column(cell)))
            .and_then(|col| col.get(&cell))
            .copied()
            .unwrap_or(0)
    }
    pub fn material(&self, world: &str, cell: Cell) -> Option<Item> {
        match self.state(world, cell) {
            89 => Some(Item::WaterBucket),
            105 => Some(Item::LavaBucket),
            v => state_name(v).and_then(Item::from_name),
        }
    }

    /// Validate remote container access using the server-side position.
    /// Ignore only the target itself while tracing to its center.
    pub fn reachable(&self, world: &str, pos: Point, cell: Cell) -> bool {
        let eye = [pos[0], pos[1] + 1.62, pos[2]];
        let p = cell.map(|i| f64::from(i) + 0.5);
        let distance = (eye[0] - p[0]).hypot(eye[1] - p[1]).hypot(eye[2] - p[2]);
        distance <= 5. && self.state(world, cell) != 0 && self.trace(world, eye, p, Some(cell))
    }
    pub fn medium(&self, world: &str, cell: Cell) -> Medium {
        match self.state(world, cell) {
            89..=104 => Medium::Water,
            105..=120 => Medium::Lava,
            4962 => Medium::Fire,
            7308 | 7310 | 7312 | 7314 | 10536 => Medium::Ladder,
            14792 => Medium::Slime,
            2362 => Medium::Web,
            8597 | 15174 => Medium::Ice,
            19461 => Medium::BlueIce,
            9081 => Medium::SoulSand,
            15154 => Medium::Hay,
            _ => Medium::Other,
        }
    }

    pub fn collides(&self, world: &str, pos: Point) -> bool {
        if !pos.iter().all(|n| n.is_finite() && n.abs() < 30_000_000.) {
            return true;
        }
        let [x, y, z] = pos.map(|n| n.floor() as i32);
        for i in x - 1..=x + 1 {
            for j in y - 1..=y + 2 {
                for k in z - 1..=z + 1 {
                    if self.shapes(world, [i, j, k]).any(|(lo, hi)| {
                        pos[0] + 0.3 > lo[0]
                            && pos[0] - 0.3 < hi[0]
                            && pos[1] + 1.8 > lo[1]
                            && pos[1] < hi[1]
                            && pos[2] + 0.3 > lo[2]
                            && pos[2] - 0.3 < hi[2]
                    }) {
                        return true;
                    }
                }
            }
        }
        false
    }
    #[cfg(test)]
    pub fn ground(&self, world: &str, mut pos: Point) -> bool {
        if self.collides(world, pos) {
            return false;
        }
        pos[1] -= 1e-5;
        self.collides(world, pos)
    }

    /// Walk grid planes in order. Crossing an edge or corner steps through all
    /// tied axes simultaneously. Only visited voxels require lookups.
    pub fn clear(&self, world: &str, from: Point, to: Point) -> bool {
        self.trace(world, from, to, None)
    }
    fn trace(&self, world: &str, from: Point, to: Point, except: Option<Cell>) -> bool {
        if !from
            .into_iter()
            .chain(to)
            .all(|n| n.is_finite() && n.abs() < 30_000_000.)
        {
            return false;
        }
        let mut cell = from.map(|v| v.floor() as i32);
        let target = to.map(|v| v.floor() as i32);
        let mut next = [f64::INFINITY; 3];
        let mut step = [0; 3];
        let mut interval = [0.; 3];
        for i in 0..3 {
            let d = to[i] - from[i];
            if cell[i] != target[i] {
                step[i] = if d > 0. { 1 } else { -1 };
                let edge = cell[i] + i32::from(d > 0.);
                next[i] = (f64::from(edge) - from[i]) / d;
                interval[i] = 1. / d.abs();
            }
        }
        for _ in 0..512 {
            let lower = [cell[0], cell[1] - 1, cell[2]];
            if Some(lower) != except
                && self.state(world, lower) == 9079
                && self
                    .shapes(world, lower)
                    .any(|(lo, hi)| intersects_ray(from, to, lo, hi))
            {
                return false;
            }
            if Some(cell) != except
                && self
                    .shapes(world, cell)
                    .any(|(lo, hi)| intersects_ray(from, to, lo, hi))
            {
                return false;
            }
            if cell == target {
                return true;
            }
            let t = next[0].min(next[1]).min(next[2]);
            for i in 0..3 {
                if next[i] == t {
                    cell[i] += step[i];
                    next[i] = if cell[i] == target[i] {
                        f64::INFINITY
                    } else {
                        next[i] + interval[i]
                    };
                }
            }
        }
        false
    }

    pub(crate) fn snapshot_column(&self, world: &str, chunk: Column) -> Option<&BlockColumn> {
        self.maps.get(world)?.columns.get(&chunk)
    }
    #[cfg(test)]
    pub fn chunk_updates(&self, world: &str, chunk: Column) -> Vec<Packet> {
        self.snapshot_column(world, chunk)
            .map_or_else(Vec::new, |col| Self::encode_column(chunk, col))
    }
    pub(crate) fn encode_column(chunk: Column, col: &BlockColumn) -> Vec<Packet> {
        if col.len() <= 16 {
            return col.iter().map(|(&p, &id)| update(p, id)).collect();
        }
        let mut sections = BTreeMap::<i32, Vec<i32>>::new();
        for (&[x, y, z], &id) in col.iter() {
            let local = ((x & 15) << 8) | ((z & 15) << 4) | (y & 15);
            sections.entry(y >> 4).or_default().push((id << 12) | local);
        }
        let [x, z] = chunk.map(i64::from);
        sections
            .into_iter()
            .map(|(y, values)| {
                let packed = (x << 42) | ((z & 0x3f_ffff) << 20) | i64::from(y);
                let mut data = packed.to_be_bytes().to_vec();
                var(&mut data, values.len() as i32);
                for v in values {
                    var(&mut data, v)
                }
                (87, data)
            })
            .collect()
    }
    pub fn lights(&self, world: &str, [cx, cz]: Column) -> Vec<(Cell, u8)> {
        let mut lights = vec![];
        if let Some(map) = self.maps.get(world) {
            for x in cx - 1..=cx + 1 {
                for z in cz - 1..=cz + 1 {
                    if let Some(col) = map.lights.get(&[x, z]) {
                        // Only sources within the Manhattan falloff can reach this column.
                        lights.extend(col.iter().filter_map(|(&cell, &level)| {
                            let dx = cell[0] - cx * 16;
                            let dz = cell[2] - cz * 16;
                            let distance =
                                (dx - dx.clamp(0, 15)).abs() + (dz - dz.clamp(0, 15)).abs();
                            (distance < i32::from(level)).then_some((cell, level))
                        }));
                    }
                }
            }
        }
        lights
    }
    pub fn light_revision(&self, world: &str) -> u64 {
        self.maps.get(world).map_or(0, |m| m.light_revision)
    }
    pub fn block_revision(&self, world: &str) -> u64 {
        self.maps.get(world).map_or(0, |m| m.revision)
    }
    /// Cells that differ from the untouched arena. Removed blocks report 0.
    pub(crate) fn arena_changes(&self, world: &str) -> Snapshot {
        let (Some(map), Some((_, base))) = (self.maps.get(world), self.arenas.get(world)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (key, column) in &map.columns {
            let old = base.columns.get(key);
            // Untouched columns are still shared with the template.
            if old.is_some_and(|old| Arc::ptr_eq(old, column)) {
                continue;
            }
            let before = |p: &Cell| old.and_then(|c| c.get(p)).copied().unwrap_or(0);
            out.extend(
                column
                    .iter()
                    .filter(|(p, state)| before(p) != **state)
                    .map(|(&p, &state)| (p, state)),
            );
        }
        for (key, old) in &base.columns {
            let now = map.columns.get(key);
            if now.is_some_and(|now| Arc::ptr_eq(old, now)) {
                continue;
            }
            out.extend(
                old.keys()
                    .filter(|p| now.is_none_or(|c| !c.contains_key(*p)))
                    .map(|&p| (p, 0)),
            );
        }
        out
    }
    pub fn is_arena(&self, world: &str) -> bool {
        self.arenas.contains_key(world)
    }
    pub fn cancel(&mut self, actor: i32) {
        self.digging.remove(&actor);
    }
    pub fn prepare_arena(
        &mut self,
        world: &str,
        index: usize,
        kit: obsidian_practice::Kit,
    ) -> Result<(), String> {
        use obsidian_practice::Kit;
        if index >= obsidian_practice::MAPS.len() {
            return Err("Unknown arena".into());
        }
        // Only Highlands has kit-specific terrain. Both bed kits use the same arena.
        let variant = match (index, kit) {
            (3, Kit::BedFight | Kit::FireballFight) => Kit::BedFight,
            (3, Kit::Bridge) => Kit::Bridge,
            _ => Kit::Classic,
        };
        if let Some(i) = self
            .templates
            .iter()
            .position(|(idx, k, _)| *idx == index && *k == variant)
        {
            let template = self.templates.remove(i);
            let mut edits = template.2.clone();
            self.templates.push(template);
            self.revision += 1;
            edits.revision = self.revision;
            edits.light_revision = self.revision;
            self.digging.retain(|_, m| m.world != world);
            self.maps.insert(world.into(), edits);
        } else {
            let cells = obsidian_practice::maps::build_for(index, kit)
                .into_iter()
                .map(|(pos, name)| {
                    state_id(name)
                        .map(|id| (pos, id))
                        .ok_or_else(|| format!("Unknown map block {name}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.restore(world, &cells)?;
            // Scheduled mutations use absolute ticks and cannot be reused.
            if self.maps[world].active.is_empty() {
                if self.templates.len() == 3 {
                    self.templates.remove(0);
                }
                self.templates
                    .push((index, variant, self.maps[world].clone()));
            }
        }
        self.protect_arena(world, index);
        Ok(())
    }
    pub fn due(&self, world: &str) -> bool {
        self.maps
            .get(world)
            .and_then(|m| m.active.first())
            .is_some_and(|(due, _)| *due <= self.clock)
    }
    pub fn protect_arena(&mut self, world: &str, index: usize) {
        self.arenas
            .insert(world.into(), (index, self.maps[world].clone()));
    }
    #[cfg(test)]
    pub fn reset_arena(&mut self, world: &str) {
        if let Some((_, base)) = self.arenas.get(world)
            && self.maps[world].revision != base.revision
        {
            self.revision += 1;
            let mut clean = base.clone();
            clean.revision = self.revision;
            clean.light_revision = self.revision;
            self.maps.insert(world.into(), clean);
            self.digging.retain(|_, m| m.world != world);
            self.arenas.get_mut(world).unwrap().1.revision = self.revision;
            crate::arena::replays::reset(world);
        }
    }
    pub fn set_regions(&mut self, regions: BTreeMap<String, Vec<crate::settings::Region>>) {
        self.regions = regions;
        self.digging.clear();
    }
    fn protected(&self, world: &str, p: Cell) -> bool {
        self.regions
            .get(world)
            .is_some_and(|v| v.iter().any(|r| r.contains(p)))
    }
    pub fn copy_world(&mut self, source: &str, dest: &str) -> Result<(), String> {
        if source == dest || self.is_arena(source) || self.is_arena(dest) {
            return Err("Cannot copy an arena or replace the source".into());
        }
        let mut copy = self.maps.get(source).cloned().unwrap_or_default();
        self.revision += 1;
        copy.revision = self.revision;
        copy.light_revision = self.revision;
        self.set_void(dest, self.is_void(source));
        self.digging.retain(|_, m| m.world != dest);
        self.maps.insert(dest.to_owned(), copy);
        Ok(())
    }
    pub fn remove(&mut self, world: &str) {
        self.arenas.remove(world);
        self.void.remove(world);
        self.maps.remove(world);
        self.digging.retain(|_, m| m.world != world);
    }
    pub fn snapshot(&self, world: &str) -> Snapshot {
        self.maps
            .get(world)
            .into_iter()
            .flat_map(|m| m.columns.values())
            .flat_map(|c| c.iter())
            .map(|(&p, &s)| (p, s))
            .collect()
    }
    pub fn restore(&mut self, world: &str, data: &[(Cell, i32)]) -> Result<(), String> {
        if data.len() > 262144 {
            return Err("too many block edits".into());
        }
        let mut edits = Edits::default();
        for &(p, state) in data {
            if !(64..320).contains(&p[1])
                || p[0].unsigned_abs() > 29_999_984
                || p[2].unsigned_abs() > 29_999_984
                || state_name(state).is_none()
            {
                return Err(format!("invalid block edit {p:?} = {state}"));
            }
            if state == 0 {
                continue;
            }
            if Arc::make_mut(edits.columns.entry(column(p)).or_default())
                .insert(p, state)
                .is_some()
            {
                return Err("duplicate block edit".into());
            }
            if (13493..=13502).contains(&state) {
                edits.hoppers.insert(p);
            }
            if emission(state) > 0 {
                Arc::make_mut(edits.lights.entry(column(p)).or_default())
                    .insert(p, emission(state));
            }
            edits.count += 1;
        }
        // A template replaces edits only. The instance owns the terrain type.
        self.digging.retain(|_, m| m.world != world);
        self.revision += 1;
        edits.revision = self.revision;
        edits.light_revision = self.revision;
        self.maps.insert(world.to_owned(), edits);
        for &(p, state) in data {
            self.schedule_state(world, p, state);
        }
        Ok(())
    }
    fn edit(&mut self, world: &str, p: Cell, state: i32) -> bool {
        if self.protected(world, p) {
            return false;
        }
        if !(64..320).contains(&p[1]) {
            return false;
        }
        if let Some((index, base)) = self.arenas.get(world)
            && (!(65..=69).contains(&p[1])
                || !obsidian_practice::maps::interior(*index, p[0], p[2])
                || base
                    .columns
                    .get(&column(p))
                    .is_some_and(|c| c.contains_key(&p)))
        {
            return false;
        }
        self.apply_edit(world, p, state)
    }

    /// Only the match controller may remove a protected bed objective.
    /// Keep the template intact for round resets.
    pub fn remove_bed(&mut self, world: &str, x: i32) -> Vec<Packet> {
        let p = [x, 65, 0];
        if x.unsigned_abs() != 16
            || !self.arenas.get(world).is_some_and(|(_, base)| {
                base.columns
                    .get(&column(p))
                    .is_some_and(|col| col.contains_key(&p))
            })
        {
            return vec![];
        }
        if self.apply_edit(world, p, 0) {
            vec![update(p, 0)]
        } else {
            vec![]
        }
    }

    pub(crate) fn replay_edit(&mut self, world: &str, p: Cell, state: i32) -> Option<Packet> {
        if !(64..320).contains(&p[1])
            || state_name(state).is_none()
            || p[0].unsigned_abs() > 29_999_984
            || p[2].unsigned_abs() > 29_999_984
        {
            return None;
        }
        let old = self.state(world, p);
        if old != state {
            if old != 0 && !self.commit_edit(world, p, 0) {
                return None;
            }
            if state != 0 && !self.commit_edit(world, p, state) {
                return None;
            }
        }
        Some(update(p, state))
    }
    fn apply_edit(&mut self, world: &str, p: Cell, state: i32) -> bool {
        let old = self.state(world, p);
        if !self.commit_edit(world, p, state) {
            return false;
        }
        crate::arena::replays::edit(world, p, state);
        self.refresh_mechanisms(world, p, old, state);
        self.wake(world, p);
        true
    }
    fn commit_edit(&mut self, world: &str, p: Cell, state: i32) -> bool {
        let old = self.state(world, p);
        let map = self.maps.entry(world.to_owned()).or_default();
        let k = column(p);
        if state == 0 {
            let Some(col) = map.columns.get_mut(&k) else {
                return false;
            };
            if Arc::make_mut(col).remove(&p).is_none() {
                return false;
            }
            if col.is_empty() {
                map.columns.remove(&k);
            }
            map.count -= 1;
        } else {
            if map.count >= 262144 {
                return false;
            }
            let col = map.columns.entry(k).or_default();
            if col.contains_key(&p) {
                return false;
            }
            Arc::make_mut(col).insert(p, state);
            map.count += 1;
        }
        self.digging.retain(|_, m| m.cell != p || m.world != world);
        self.revision += 1;
        map.revision = self.revision;
        if emission(old) != emission(state) {
            map.light_revision = self.revision;
            if emission(state) > 0 {
                Arc::make_mut(map.lights.entry(k).or_default()).insert(p, emission(state));
            } else if let Some(col) = map.lights.get_mut(&k) {
                Arc::make_mut(col).remove(&p);
                if col.is_empty() {
                    map.lights.remove(&k);
                }
            }
        }
        if (13493..=13502).contains(&state) {
            map.hoppers.insert(p);
        } else {
            map.hoppers.remove(&p);
        }
        true
    }
    // Return the first medium or solid block hit and the last empty cell.
    fn ray(&self, world: &str, from: Point, to: Point) -> Option<(Cell, Cell)> {
        if !from
            .into_iter()
            .chain(to)
            .all(|n| n.is_finite() && n.abs() < 30_000_000.)
        {
            return None;
        }
        let d: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        if d[0].hypot(d[1]).hypot(d[2]) > 5.001 {
            return None;
        }
        let mut cell = from.map(|a| a.floor() as i32);
        let mut prev = cell;
        for _ in 0..16 {
            if !matches!(self.state(world, cell),0|90..=104|106..=120) {
                return Some((cell, prev));
            }
            let t: [f64; 3] = std::array::from_fn(|i| {
                if d[i] == 0. {
                    f64::INFINITY
                } else {
                    (f64::from(cell[i] + i32::from(d[i] > 0.)) - from[i]) / d[i]
                }
            });
            let enter = t[0].min(t[1]).min(t[2]);
            if enter > 1. {
                break;
            }
            prev = cell;
            for i in 0..3 {
                if t[i] == enter {
                    cell[i] += d[i].signum() as i32
                }
            }
        }
        None
    }
    pub fn scoop(&mut self, world: &str, from: Point, to: Point) -> Option<(Item, Packet)> {
        let (p, _) = self.ray(world, from, to)?;
        let item = match self.state(world, p) {
            89 => Item::WaterBucket,
            105 => Item::LavaBucket,
            _ => return None,
        };
        self.edit(world, p, 0).then(|| (item, update(p, 0)))
    }
    pub fn pour(&mut self, world: &str, from: Point, to: Point, bucket: Item) -> Option<Packet> {
        let (hit, p) = self.ray(world, from, to)?;
        let state = match bucket {
            Item::WaterBucket => 89,
            Item::LavaBucket => 105,
            _ => return None,
        };
        (self.solid(world, hit) && self.edit(world, p, state)).then(|| update(p, state))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn interact(
        &mut self,
        world: &str,
        packet: &Packet,
        pos: Point,
        can_build: bool,
        stack: Stack,
        occupants: &[Point],
        actor: i32,
        now: u64,
    ) -> io::Result<Option<Change>> {
        self.interact_facing(
            world, packet, pos, can_build, stack, occupants, actor, now, 180.,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn interact_facing(
        &mut self,
        world: &str,
        packet: &Packet,
        pos: Point,
        can_build: bool,
        stack: Stack,
        occupants: &[Point],
        actor: i32,
        now: u64,
        yaw: f32,
    ) -> io::Result<Option<Change>> {
        let held = stack.item;
        if !pos.iter().all(|v| v.is_finite())
            || stack.count > held.max_stack()
            || stack.is_empty() && held != Item::Air
        {
            return Err(invalid());
        }
        let mut data = packet.1.as_slice();
        let placing = match packet.0 {
            USE_ON => true,
            ACTION => false,
            _ => return Ok(None),
        };
        let op = int(&mut data)?;
        if !placing && (4..=9).contains(&op) {
            return Ok(None);
        }
        if op < 0 || op > if placing { 1 } else { 3 } {
            return Err(invalid());
        }
        let clicked = unpack(bytes(&mut data)?);
        let face = usize::from(bytes::<1>(&mut data)?[0]);
        let offset = FACES.get(face).ok_or_else(invalid)?;
        let mut dest = clicked;
        let mut point = clicked.map(|i| f64::from(i) + 0.5);
        if placing {
            for i in 0..3 {
                dest[i] += offset[i];
                let f = f32::from_be_bytes(bytes(&mut data)?);
                if !(-0.001..=1.001).contains(&f) {
                    return Err(invalid());
                }
                point[i] = f64::from(clicked[i]) + f64::from(f.clamp(0.001, 0.999));
            }
            if bytes::<2>(&mut data)?.iter().any(|&v| v > 1) {
                return Err(invalid());
            }
        }
        let seq = int(&mut data)?;
        if seq < 0 || !data.is_empty() {
            return Err(invalid());
        }
        let mut ack = vec![];
        var(&mut ack, seq);
        let eye = [pos[0], pos[1] + 1.62, pos[2]];
        let range = (eye[0] - point[0])
            .hypot(eye[1] - point[1])
            .hypot(eye[2] - point[2]);
        let state = self.state(world, clicked);
        let adjacent_cell = dest;
        let upper = face == 0 || (face >= 2 && point[1] - f64::from(clicked[1]) > 0.5);
        let held_id = state_id(held.name());
        let merges = |target: i32, clicked_directly: bool| {
            slab(target).is_some_and(|(base, half)| {
                held_id == Some(base)
                    && half != 2
                    && (!clicked_directly
                        || if half == 0 {
                            face == 1 || (face >= 2 && upper)
                        } else {
                            face == 0 || (face >= 2 && !upper)
                        })
            })
        };
        if placing && (merges(state, true) || matches!(state, 8589 | 4962)) {
            dest = clicked;
        }
        let existing = self.state(world, dest);
        let combine = placing && merges(existing, false);
        let allowed = can_build
            && (64..320).contains(&dest[1])
            && !self.protected(world, dest)
            && range <= 5.
            && state != 0
            && self.trace(world, eye, point, Some(clicked));
        let adjacent = allowed.then(|| {
            FACES.map(|dir| {
                let p = std::array::from_fn(|i| dest[i] + dir[i]);
                (p, self.state(world, p))
            })
        });
        let mut placed = false;
        let mut broken = false;
        let mut drop_item = None;
        if placing {
            self.cancel(actor);
            let block = match held {
                Item::Hopper => Some([13493, 13493, 13495, 13494, 13497, 13496][face]),
                Item::Ladder if face >= 2 => Some(7308 + 2 * (face as i32 - 2)),
                Item::Ladder | Item::WaterBucket | Item::LavaBucket | Item::Air => None,
                Item::FlintAndSteel if face == 1 => Some(4962),
                Item::Torch if face != 1 => None,
                _ if combine => held_id.map(|id| id + 2),
                _ => held_id.map(|id| match id {
                    16005 | 16077 | 16101 if upper => id - 2,
                    5474 | 7346 => id + 20 * stair_direction(yaw) - if upper { 10 } else { 0 },
                    _ => id,
                }),
            };
            if allowed
                && (blocks_motion(state) || matches!(state, 8589 | 4962))
                && let Some(id) = block
            {
                let free = !shape_overlaps(pos, dest, id)
                    && !occupants.iter().any(|&p| shape_overlaps(p, dest, id));
                if free && (existing == 0 || combine || matches!(existing, 89..=120 | 4962 | 8589))
                {
                    placed =
                        (existing == 0 || self.edit(world, dest, 0)) && self.edit(world, dest, id);
                }
            }
        } else if allowed && !matches!(state, 88..=120) {
            let (duration, drop) = mining_stack(state, stack);
            let finish =
                match op {
                    0 => {
                        self.cancel(actor);
                        if duration > 0 {
                            self.digging.insert(
                                actor,
                                Mining {
                                    world: world.to_owned(),
                                    cell: clicked,
                                    state,
                                    tool: stack,
                                    finish: now.saturating_add(duration),
                                },
                            );
                        }
                        duration == 0
                    }
                    1 => {
                        if self.digging.get(&actor).is_some_and(|m| {
                            m.world != world || m.cell != clicked || m.tool != stack
                        }) {
                            self.cancel(actor);
                        }
                        false
                    }
                    3 => self.digging.remove(&actor).is_some_and(|m| {
                        m.world == world
                            && m.cell == clicked
                            && m.state == state
                            && m.tool == stack
                            // The client counts the start tick toward mining progress.
                            && now.saturating_add(50) >= m.finish
                    }),
                    _ => {
                        self.cancel(actor);
                        false
                    }
                };
            if finish && self.edit(world, clicked, 0) {
                broken = true;
                drop_item = drop;
                if state == 8597 {
                    let below = self.state(world, [clicked[0], clicked[1] - 1, clicked[2]]);
                    if blocks_motion(below) || (89..=120).contains(&below) {
                        self.edit(world, clicked, 89);
                    }
                }
            }
        } else {
            self.cancel(actor);
        }
        let mut reply = vec![];
        let mut broadcast = vec![];
        // Clients may have predicted replacement of the clicked cell instead
        // of placement next to it. Reconcile both before the sequence ack.
        if placing && !placed && range <= 8. && (-64..320).contains(&clicked[1]) {
            if clicked != dest {
                reply.push(update(clicked, state));
            }
            if dest != adjacent_cell && (-64..320).contains(&adjacent_cell[1]) {
                reply.push(update(adjacent_cell, self.state(world, adjacent_cell)));
            }
        }
        if range <= 8. && (-64..320).contains(&dest[1]) {
            let change = update(dest, self.state(world, dest));
            if placed || broken {
                broadcast.push(change.clone());
                for (p, old) in adjacent.into_iter().flatten() {
                    let now = self.state(world, p);
                    if old != now {
                        reply.push(update(p, now));
                        broadcast.push(update(p, now));
                    }
                }
            }
            reply.push(change);
        }
        reply.push((5, ack));
        Ok(Some(Change {
            reply,
            broadcast,
            placed,
            destination: dest,
            broken,
            drop_item,
            drop_count: if slab(state).is_some_and(|(_, half)| half == 2) {
                2
            } else {
                1
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thin_walls_raised_fences_and_upside_down_stairs() {
        let mut b = Blocks::default();
        b.restore(
            "w",
            &[
                ([0, 64, 0], 7308),
                ([2, 64, 0], 9079),
                ([4, 64, 0], 5484),
                ([6, 64, 0], 16003),
            ],
        )
        .unwrap();
        assert!(b.collides("w", [0.5, 64., 0.6]));
        assert!(!b.collides("w", [0.5, 64., 0.5]));
        assert!(b.collides("w", [2.5, 65.2, 0.5]));
        assert!(!b.clear("w", [2., 65.2, 0.5], [3., 65.2, 0.5]));
        assert!(b.clear("w", [4., 64.2, 0.1], [5., 64.2, 0.1]));
        assert!(!b.clear("w", [4., 64.2, 0.9], [5., 64.2, 0.9]));
        assert!(b.clear("w", [6., 64.2, 0.5], [7., 64.2, 0.5]));
        assert!(!b.clear("w", [6., 64.8, 0.5], [7., 64.8, 0.5]));
    }
    #[test]
    fn stacking_slab_checks_headroom_and_reconciles_before_ack() {
        let mut b = Blocks::default();
        let pos = [0.5, 64., 0.5];
        let slab = Stack::new(Item::OakSlab, 1);
        let mut packet = place_packet(-2);
        assert!(
            b.interact("w", &packet, pos, true, slab, &[], 1, 0)
                .unwrap()
                .unwrap()
                .placed
        );
        packet.1[1..9].copy_from_slice(&pack([-2, 64, 0]));
        packet.1[14..18].copy_from_slice(&0.5f32.to_be_bytes());
        let change = b
            .interact("w", &packet, pos, true, slab, &[[-1.5, 64.5, 0.5]], 1, 1)
            .unwrap()
            .unwrap();
        assert!(!change.placed);
        assert_eq!(change.reply.last(), Some(&(5, vec![129, 1])));
        assert_eq!(b.state("w", [-2, 64, 0]), 16005);
        assert!(
            b.interact("w", &packet, pos, true, slab, &[], 1, 2)
                .unwrap()
                .unwrap()
                .placed
        );
        assert_eq!(b.state("w", [-2, 64, 0]), 16007);
    }
    #[test]
    fn mining_ice_updates_the_fluid_before_ack_and_cannot_repeat() {
        let mut b = Blocks::default();
        let cell = [-2, 64, 0];
        b.restore("w", &[(cell, 8597)]).unwrap();
        let mut dig = |op, now| {
            let mut data = vec![op];
            data.extend(pack(cell));
            data.extend([1, 21]);
            b.interact(
                "w",
                &(ACTION, data),
                [0.5, 64., 0.5],
                true,
                Stack::new(Item::DiamondPickaxe, 1),
                &[],
                7,
                now,
            )
            .unwrap()
            .unwrap()
        };
        assert!(!dig(0, 0).broken);
        let change = dig(3, 500);
        assert!(change.broken);
        assert_eq!(change.reply, [update(cell, 89), (5, vec![21])]);
        assert_eq!(change.broadcast, [update(cell, 89)]);
        assert!(!dig(3, 550).broken);
    }
    #[test]
    fn oriented_stair_replaces_flow_and_has_a_matching_snapshot() {
        let mut b = Blocks::default();
        b.restore("w", &[([-2, 64, 0], 91)]).unwrap();
        let packet = place_packet(-2);
        // Target the floor underneath the fluid.
        let result = b
            .interact_facing(
                "w",
                &packet,
                [0.5, 64., 0.5],
                true,
                Stack::new(Item::OakStairs, 1),
                &[],
                1,
                0,
                90.,
            )
            .unwrap()
            .unwrap();
        assert!(result.placed);
        assert_eq!(b.snapshot("w"), vec![([-2, 64, 0], 5514)]);
        let mut c = Blocks::default();
        c.restore("w", &b.snapshot("w")).unwrap();
        assert_eq!(c.snapshot("w"), b.snapshot("w"));
    }
    #[test]
    fn ray_and_player_share_slab_and_stair_shapes() {
        let mut b = Blocks::default();
        b.restore("a", &[([0, 64, 0], 16005), ([2, 64, 0], 5474)])
            .unwrap();
        assert!(b.clear("a", [-0.5, 64.6, 0.5], [1.5, 64.6, 0.5]));
        assert!(!b.clear("a", [-0.5, 64.4, 0.5], [1.5, 64.4, 0.5]));
        assert!(!b.collides("a", [0.5, 64.5, 0.5]));
        assert!(b.collides("a", [0.5, 64.4, 0.5]));
        assert!(b.clear("a", [1.5, 64.8, 0.75], [3.5, 64.8, 0.75]));
        assert!(!b.clear("a", [1.5, 64.8, 0.25], [3.5, 64.8, 0.25]));
    }
    #[test]
    fn terrain_survives_template_not_world_deletion() {
        let mut b = Blocks::default();
        b.set_void("sky", true);
        assert!(b.solid("sky", [8, 63, 8]));
        assert!(!b.solid("sky", [16, 63, 8]));
        assert!(!b.collides("sky", [17., -130., 8.]));
        assert!(b.solid("world", [16, 63, 8]));
        b.restore("sky", &[([16, 64, 8], 1)]).unwrap();
        assert!(!b.solid("sky", [16, 63, 8]));
        assert!(b.solid("sky", [16, 64, 8]));
        b.remove("sky");
        assert!(b.solid("sky", [16, 63, 8]));
        assert!(!b.solid("sky", [16, 64, 8]));
    }
    #[test]
    fn workbench_requires_clear_reach() {
        let mut b = Blocks::default();
        let pos = [0.5, 64., 0.5];
        let table = [3, 64, 0];
        assert!(!b.reachable("w", pos, table));
        b.edit("w", table, 6866);
        assert!(b.reachable("w", pos, table));
        assert!(!b.reachable("w", [-10., 64., 0.5], table));
        b.edit("w", [2, 64, 0], 1);
        b.edit("w", [2, 65, 0], 1);
        assert!(!b.reachable("w", pos, table));
    }
    fn place_packet(x: i32) -> Packet {
        let mut d = vec![0];
        d.extend(pack([x, 63, 0]));
        d.push(1);
        for n in [0.5f32, 1., 0.5] {
            d.extend(n.to_be_bytes())
        }
        d.extend([0, 0, 129, 1]);
        (USE_ON, d)
    }
    #[test]
    fn light_halo_keeps_diagonal_border_only_inside_falloff() {
        let mut b = Blocks::default();
        b.restore(
            "w",
            &[
                ([16, 65, 16], 4926),
                ([22, 65, 22], 4926),
                ([-6, 65, -7], 4926),
                ([-7, 65, -7], 4926),
            ],
        )
        .unwrap();
        assert_eq!(
            b.lights("w", [0, 0]),
            [([-6, 65, -7], 14), ([16, 65, 16], 14)]
        );
    }
    #[test]
    fn arena_changes_list_placed_blocks_and_broken_beds_only() {
        let mut b = Blocks::default();
        b.prepare_arena("a", 3, obsidian_practice::Kit::BedFight)
            .unwrap();
        assert!(b.arena_changes("a").is_empty());
        assert!(b.arena_changes("unknown").is_empty());
        let free = [-6, 65, -7];
        assert!(b.edit("a", free, 14));
        assert!(!b.remove_bed("a", 16).is_empty());
        let mut changes = b.arena_changes("a");
        changes.sort();
        assert_eq!(changes, [(free, 14), ([16, 65, 0], 0)]);
        assert!(b.edit("a", free, 0));
        assert_eq!(b.arena_changes("a"), [([16, 65, 0], 0)]);
    }
    #[test]
    fn shared_arenas_detach_only_changed_columns() {
        use obsidian_practice::Kit;
        let mut b = Blocks::default();
        b.prepare_arena("a", 3, Kit::BuildUhc).unwrap();
        b.prepare_arena("b", 3, Kit::BuildUhc).unwrap();
        assert_ne!(b.block_revision("a"), b.block_revision("b"));
        let p = [0, 65, 0];
        let same = |b: &Blocks, k| Arc::ptr_eq(&b.maps["a"].columns[&k], &b.maps["b"].columns[&k]);
        assert!(same(&b, [0, 0]));
        assert!(b.edit("a", p, 4926));
        assert!(!same(&b, [0, 0]));
        assert!(same(&b, [-1, 0]));
        assert_eq!(b.state("b", p), 0);
        assert!(!b.lights("b", [0, 0]).iter().any(|(q, _)| q == &p));
        b.remove("a");
        b.prepare_arena("a", 3, Kit::BuildUhc).unwrap();
        assert_eq!(b.state("a", p), 0);
        assert!(same(&b, [0, 0]));
    }
    #[test]
    fn variants_and_eviction_keep_active_maps_intact() {
        use obsidian_practice::Kit;
        let mut b = Blocks::default();
        b.prepare_arena("bridge", 3, Kit::Bridge).unwrap();
        b.prepare_arena("bed", 3, Kit::BedFight).unwrap();
        b.prepare_arena("fire", 3, Kit::FireballFight).unwrap();
        assert_eq!(b.templates.len(), 2);
        assert_eq!(b.state("bridge", [16, 65, 0]), 0);
        assert_eq!(b.remove_bed("bed", 16).len(), 1);
        assert_ne!(b.state("fire", [16, 65, 0]), 0);
        let original = b.snapshot("bridge");
        for i in 0..obsidian_practice::MAPS.len() {
            b.prepare_arena("other", i, Kit::Classic).unwrap();
        }
        assert_eq!(b.templates.len(), 3);
        assert_eq!(original, b.snapshot("bridge"));
    }
    #[test]
    fn practice_reset_discards_structures_liquids_and_pending_flow() {
        let mut b = Blocks::default();
        for index in (0..obsidian_practice::MAPS.len()).filter(|&i| i != 6) {
            let base = obsidian_practice::maps::build(index)
                .into_iter()
                .map(|(p, name)| (p, state_id(name).unwrap()))
                .collect::<Vec<_>>();
            b.restore("w", &base).unwrap();
            b.protect_arena("w", index);
            let original = b.snapshot("w");
            assert!(!b.edit("w", [0, 64, 0], 0));
            assert!(!b.edit("w", [0, 70, 0], 14));
            assert!(!b.edit("w", [34, 65, 0], 14));
            assert!(b.edit("w", [0, 65, 0], 14));
            assert!(b.edit("w", [1, 65, 0], 89));
            assert!(b.edit("w", [2, 65, 0], 105));
            for _ in 0..12 {
                b.next_tick();
                b.advance("w", &[], 32);
            }
            b.reset_arena("w");
            assert_eq!(original, b.snapshot("w"));
            assert!(b.maps["w"].active.is_empty());
        }
    }
    #[test]
    fn only_objective_cell_is_removed_and_template_survives() {
        let mut b = Blocks::default();
        let data = [([16, 65, 0], 1), ([17, 65, 0], 1), ([-16, 65, 0], 1)];
        b.restore("w", &data).unwrap();
        assert!(b.remove_bed("w", 16).is_empty());
        b.protect_arena("w", 0);
        assert!(b.remove_bed("w", 17).is_empty());
        assert_eq!(b.remove_bed("w", 16), [update([16, 65, 0], 0)]);
        assert!(b.remove_bed("w", 16).is_empty());
        assert!(b.solid("w", [17, 65, 0]));
        assert!(b.solid("w", [-16, 65, 0]));
        b.reset_arena("w");
        assert!(b.solid("w", [16, 65, 0]));
    }
    #[test]
    fn denied_placement_corrects_both_cells_before_ack() {
        let mut b = Blocks::default();
        let change = b
            .interact(
                "a",
                &place_packet(-2),
                [0.5, 64., 0.5],
                false,
                Stack::new(Item::Stone, 1),
                &[],
                1,
                0,
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            change.reply,
            [
                update([-2, 63, 0], 1),
                update([-2, 64, 0], 0),
                (5, vec![129, 1])
            ]
        );
        assert!(change.broadcast.is_empty());
    }
    #[test]
    fn light_index_survives_restore_and_ignores_opaque_edits() {
        let mut b = Blocks::default();
        let p = [16, 65, 0];
        b.restore("w", &[(p, 4926)]).unwrap();
        let old = b.light_revision("w");
        assert!(b.edit("w", [1, 65, 1], 1));
        assert_eq!(b.light_revision("w"), old);
        assert_ne!(b.block_revision("w"), old);
        assert_eq!(b.lights("w", [0, 0]), [(p, 14)]);
        assert!(b.edit("w", p, 0));
        assert_ne!(b.light_revision("w"), old);
        assert!(b.lights("w", [0, 0]).is_empty());
    }
    #[test]
    fn placement_and_break() {
        let mut b = Blocks::default();
        let pos = [0.5, 64., 0.5];
        let packet = place_packet(-2);
        let change = b
            .interact(
                "a",
                &packet,
                pos,
                true,
                Stack::new(Item::Stone, 1),
                &[],
                1,
                0,
            )
            .unwrap()
            .unwrap();
        assert!(change.placed && !change.broken);
        assert_eq!(change.reply, [update([-2, 64, 0], 1), (5, vec![129, 1])]);
        assert_eq!(change.broadcast, [update([-2, 64, 0], 1)]);
        assert!(!b.solid("b", [-2, 64, 0]));
        assert!(b.ground("a", [-1.5, 65., 0.5]));
        assert!(!b.clear("a", pos, [-3., 64., 0.5]));
        assert!(b.clear("a", [-3., 65., 0.5], [1., 65., 0.5]));
        let mut d = vec![0];
        d.extend(pack([-2, 64, 0]));
        d.extend([1, 0]);
        let tool = Stack::new(Item::DiamondPickaxe, 1);
        let start = (ACTION, d.clone());
        d[0] = 3;
        let stop = (ACTION, d);
        b.interact("a", &start, pos, true, tool, &[], 1, 100)
            .unwrap();
        assert!(
            !b.interact("a", &stop, pos, true, tool, &[], 1, 110)
                .unwrap()
                .unwrap()
                .broken
        );
        b.interact("a", &start, pos, true, tool, &[], 1, 120)
            .unwrap();
        let result = b
            .interact("a", &stop, pos, true, tool, &[], 1, 500)
            .unwrap()
            .unwrap();
        assert_eq!(result.drop_item, Some(Item::Cobblestone));
        assert!(result.broken && !result.placed);
        assert!(b.clear("a", pos, [-3., 64., 0.5]));
    }
    #[test]
    fn reject_collisions_invalid_and_remote() {
        let mut b = Blocks::default();
        for x in [0, 2, 20] {
            let c = b
                .interact(
                    "a",
                    &place_packet(x),
                    [0.5, 64., 0.5],
                    true,
                    Stack::new(Item::Stone, 1),
                    &[[2.5, 64., 0.5]],
                    1,
                    0,
                )
                .unwrap()
                .unwrap();
            assert!(!c.placed && c.broadcast.is_empty());
            assert_eq!(c.reply.last(), Some(&(5, vec![129, 1])));
        }
        assert!(
            b.interact(
                "a",
                &(USE_ON, vec![0]),
                [0.; 3],
                true,
                Stack::new(Item::Stone, 1),
                &[],
                1,
                0
            )
            .is_err()
        );
    }
    #[test]
    fn streamed_changes() {
        let mut b = Blocks::default();
        assert!(b.edit("a", [64, 64, 0], 1));
        assert!(b.edit("a", [1, 64, 0], 4926));
        assert_eq!(b.chunk_updates("a", [4, 0]), [update([64, 64, 0], 1)]);
        let saved = b.snapshot("a");
        b.restore("b", &saved).unwrap();
        assert_eq!(b.lights("b", [0, 0]), [([1, 64, 0], 14)]);
        assert!(b.restore("b", &[([0, 63, 0], 1)]).is_err());
        assert_eq!(saved, b.snapshot("b"));
        b.remove("a");
        assert!(b.chunk_updates("a", [0, 0]).is_empty());
    }
    #[test]
    fn buckets_and_media() {
        let mut b = Blocks::default();
        let a = [0.5, 66., 0.5];
        let z = [0.5, 62., 0.5];
        b.pour("a", a, z, Item::LavaBucket).unwrap();
        assert_eq!(b.medium("a", [0, 64, 0]), Medium::Lava);
        assert!(!b.solid("a", [0, 64, 0]));
        assert_eq!(b.scoop("a", a, z).unwrap().0, Item::LavaBucket);
        assert!(b.scoop("a", a, z).is_none());
    }
    #[test]
    fn tool_delay_and_harvest_tier() {
        use Item::*;
        let mut pick = Stack::new(IronPickaxe, 1);
        assert!(pick.enchant("efficiency", 3));
        assert!(mining_stack(6884, pick).0 < mining(6884, IronPickaxe).0);
        assert_eq!(mining_stack(140, pick), mining(140, IronPickaxe));
        assert_eq!(mining_stack(13375, pick).1, Some(Anvil));
        assert_eq!(mining(5544, Air).1, Some(Chest));
        assert_eq!(mining(1, Air), (7500, None));
        assert_eq!(mining(1, DiamondPickaxe), (300, Some(Cobblestone)));
        assert_eq!(mining(6863, WoodenPickaxe).1, None);
        assert_eq!(mining(6863, IronPickaxe).1, Some(Diamond));
        assert_eq!(mining(136, WoodenPickaxe).1, Some(Coal));
        assert!(mining(140, DiamondAxe).0 < mining(140, DiamondPickaxe).0);
    }
    #[test]
    fn batch_per_section() {
        let mut b = Blocks::default();
        for n in 0..128 {
            b.edit("a", [n % 16, 64, n / 16], 1);
        }
        let updates = b.chunk_updates("a", [0, 0]);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, 87);
        assert_eq!(&updates[0].1[8..10], &[128, 1]);
    }
}

#[cfg(test)]
#[test]
#[ignore = "offline arena preparation benchmark"]
fn arena_preparation_benchmark() {
    use obsidian_practice::Kit;
    let mut b = Blocks::default();
    for (index, kit) in [(0, Kit::Classic), (7, Kit::Classic), (3, Kit::BuildUhc)] {
        let start = std::time::Instant::now();
        for i in 0..16 {
            let world = &format!("practice{i}");
            b.prepare_arena(world, index, kit).unwrap();
            std::hint::black_box(&b);
        }
        println!(
            "arena={} n=16 us={} cells={}",
            index,
            start.elapsed().as_micros(),
            b.maps["practice0"].count
        );
        for i in 0..16 {
            b.remove(&format!("practice{i}"));
        }
    }
}
