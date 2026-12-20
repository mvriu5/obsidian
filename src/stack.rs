//! Java 26.4.1 item registry. One definition drives decoding names, IDs,
//! stack capacities and tool durability.
use crate::wire::var;

macro_rules! catalog {
    ($($kind:ident => ($id:literal, $key:literal, $limit:literal, $life:literal)),* $(,)?) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Hash)]
        pub enum Item { #[default] Air, $($kind,)* SplashHealing, SplashPoison, SplashSpeed }
        impl Item {
            const fn properties(self)->(i32,&'static str,u8,u16){
                match self {
                    Self::Air => (0,"air",0,0),
                    $( Self::$kind => ($id, $key, $limit, $life), )*
                    Self::SplashHealing|Self::SplashPoison|Self::SplashSpeed => (1467,"splash_potion",1,0),
                }
            }
            pub fn from_name(name:&str)->Option<Self>{
                match name.strip_prefix("minecraft:").unwrap_or(name){
                    $( $key => Some(Self::$kind), )*
                    "splash_healing"|"healing" => Some(Self::SplashHealing),
                    "splash_poison"|"poison" => Some(Self::SplashPoison),
                    "splash_speed"|"speed" => Some(Self::SplashSpeed),
                    _=>None,
                }
            }
        }
    };
}

catalog! {
    Ice => (423,"ice",64,0),
    PackedIce => (614,"packed_ice",64,0),
    BlueIce => (808,"blue_ice",64,0),
    SoulSand => (450,"soul_sand",64,0),
    OakFence => (433,"oak_fence",64,0),
    OakDoor => (912,"oak_door",64,0),
    OakTrapdoor => (934,"oak_trapdoor",64,0),
    StoneSlab => (367,"stone_slab",64,0),
    CobblestoneSlab => (372,"cobblestone_slab",64,0),
    CobblestoneStairs => (421,"cobblestone_stairs",64,0),
    IronBars => (480,"iron_bars",64,0),
    GlassPane => (498,"glass_pane",64,0),
    EnchantingTable => (524,"enchanting_table",64,0),
    EnderChest => (530,"ender_chest",64,0),
    RedstoneTorch => (848,"redstone_torch",64,0),
    Hopper => (857,"hopper",64,0),
    Lever => (862,"lever",64,0),
    Compass => (1175,"compass",64,0),
    Clock => (1211,"clock",64,0),
    Gunpowder => (1087,"gunpowder",64,0),
    Stone => (1, "stone", 64, 0),
    Granite => (2, "granite", 64, 0),
    PolishedGranite => (3, "polished_granite", 64, 0),
    Diorite => (4, "diorite", 64, 0),
    PolishedDiorite => (5, "polished_diorite", 64, 0),
    Andesite => (6, "andesite", 64, 0),
    PolishedAndesite => (7, "polished_andesite", 64, 0),
    GrassBlock => (66, "grass_block", 64, 0),
    Dirt => (67, "dirt", 64, 0),
    Cobblestone => (74, "cobblestone", 64, 0),
    OakPlanks => (75, "oak_planks", 64, 0),
    Sand => (100, "sand", 64, 0),
    Gravel => (104, "gravel", 64, 0),
    CoalOre => (105, "coal_ore", 64, 0),
    IronOre => (107, "iron_ore", 64, 0),
    CopperOre => (109, "copper_ore", 64, 0),
    GoldOre => (111, "gold_ore", 64, 0),
    DiamondOre => (119, "diamond_ore", 64, 0),
    CoalBlock => (124, "coal_block", 64, 0),
    AmethystBlock => (129, "amethyst_block", 64, 0),
    IronBlock => (131, "iron_block", 64, 0),
    CopperBlock => (132, "copper_block", 64, 0),
    GoldBlock => (140, "gold_block", 64, 0),
    DiamondBlock => (141, "diamond_block", 64, 0),
    NetheriteBlock => (142, "netherite_block", 64, 0),
    OakLog => (175, "oak_log", 64, 0),
    OakWood => (215, "oak_wood", 64, 0),
    OakLeaves => (227, "oak_leaves", 64, 0),
    Glass => (243, "glass", 64, 0),
    LapisBlock => (245, "lapis_block", 64, 0),
    Sandstone => (246, "sandstone", 64, 0),
    Cobweb => (249, "cobweb", 64, 0),
    WhiteWool => (262, "white_wool", 64, 0),
    BrownMushroom => (329, "brown_mushroom", 64, 0),
    RedMushroom => (330, "red_mushroom", 64, 0),
    SugarCane => (339, "sugar_cane", 64, 0),
    OakSlab => (353, "oak_slab", 64, 0),
    Bricks => (388, "bricks", 64, 0),
    MossyCobblestone => (405, "mossy_cobblestone", 64, 0),
    Obsidian => (406, "obsidian", 64, 0),
    Torch => (407, "torch", 64, 0),
    Chest => (416, "chest", 64, 0),
    CraftingTable => (417, "crafting_table", 64, 0),
    Furnace => (419, "furnace", 64, 0),
    Ladder => (420, "ladder", 64, 0),
    Snow => (422, "snow", 64, 0),
    SnowBlock => (424, "snow_block", 64, 0),
    Cactus => (429, "cactus", 64, 0),
    Clay => (431, "clay", 64, 0),
    Pumpkin => (446, "pumpkin", 64, 0),
    CarvedPumpkin => (447, "carved_pumpkin", 64, 0),
    JackOLantern => (448, "jack_o_lantern", 64, 0),
    Glowstone => (457, "glowstone", 64, 0),
    StoneBricks => (465, "stone_bricks", 64, 0),
    Melon => (499, "melon", 64, 0),
    Vine => (500, "vine", 64, 0),
    NetherBricks => (514, "nether_bricks", 64, 0),
    EndStone => (526, "end_stone", 64, 0),
    EndStoneBricks => (527, "end_stone_bricks", 64, 0),
    EmeraldBlock => (531, "emerald_block", 64, 0),
    OakStairs => (532, "oak_stairs", 64, 0),
    Anvil => (570, "anvil", 64, 0),
    QuartzBlock => (574, "quartz_block", 64, 0),
    HayBlock => (596, "hay_block", 64, 0),
    MagmaBlock => (672, "magma_block", 64, 0),
    Redstone => (847, "redstone", 64, 0),
    RedstoneBlock => (849, "redstone_block", 64, 0),
    SlimeBlock => (854, "slime_block", 64, 0),
    Tnt => (876, "tnt", 64, 0),
    StoneButton => (879, "stone_button", 64, 0),
    OakButton => (881, "oak_button", 64, 0),
    StonePressurePlate => (894, "stone_pressure_plate", 64, 0),
    OakPressurePlate => (898, "oak_pressure_plate", 64, 0),
    IronTrapdoor => (933, "iron_trapdoor", 64, 0),
    Rail => (970, "rail", 64, 0),
    FlintAndSteel => (1028, "flint_and_steel", 1, 64),
    Bowl => (1029, "bowl", 64, 0),
    Apple => (1030, "apple", 64, 0),
    Bow => (1031, "bow", 1, 384),
    Arrow => (1032, "arrow", 64, 0),
    Coal => (1033, "coal", 64, 0),
    Charcoal => (1034, "charcoal", 64, 0),
    Diamond => (1035, "diamond", 64, 0),
    Emerald => (1036, "emerald", 64, 0),
    LapisLazuli => (1037, "lapis_lazuli", 64, 0),
    Quartz => (1038, "quartz", 64, 0),
    AmethystShard => (1039, "amethyst_shard", 64, 0),
    IronIngot => (1041, "iron_ingot", 64, 0),
    CopperIngot => (1043, "copper_ingot", 64, 0),
    GoldIngot => (1045, "gold_ingot", 64, 0),
    NetheriteIngot => (1046, "netherite_ingot", 64, 0),
    WoodenSword => (1048, "wooden_sword", 1, 59),
    WoodenShovel => (1049, "wooden_shovel", 1, 59),
    WoodenPickaxe => (1050, "wooden_pickaxe", 1, 59),
    WoodenAxe => (1051, "wooden_axe", 1, 59),
    WoodenHoe => (1052, "wooden_hoe", 1, 59),
    CopperSword => (1053, "copper_sword", 1, 190),
    CopperShovel => (1054, "copper_shovel", 1, 190),
    CopperPickaxe => (1055, "copper_pickaxe", 1, 190),
    CopperAxe => (1056, "copper_axe", 1, 190),
    CopperHoe => (1057, "copper_hoe", 1, 190),
    StoneSword => (1058, "stone_sword", 1, 131),
    StoneShovel => (1059, "stone_shovel", 1, 131),
    StonePickaxe => (1060, "stone_pickaxe", 1, 131),
    StoneAxe => (1061, "stone_axe", 1, 131),
    StoneHoe => (1062, "stone_hoe", 1, 131),
    GoldenSword => (1063, "golden_sword", 1, 32),
    GoldenShovel => (1064, "golden_shovel", 1, 32),
    GoldenPickaxe => (1065, "golden_pickaxe", 1, 32),
    GoldenAxe => (1066, "golden_axe", 1, 32),
    GoldenHoe => (1067, "golden_hoe", 1, 32),
    IronSword => (1068, "iron_sword", 1, 250),
    IronShovel => (1069, "iron_shovel", 1, 250),
    IronPickaxe => (1070, "iron_pickaxe", 1, 250),
    IronAxe => (1071, "iron_axe", 1, 250),
    IronHoe => (1072, "iron_hoe", 1, 250),
    DiamondSword => (1073, "diamond_sword", 1, 1561),
    DiamondShovel => (1074, "diamond_shovel", 1, 1561),
    DiamondPickaxe => (1075, "diamond_pickaxe", 1, 1561),
    DiamondAxe => (1076, "diamond_axe", 1, 1561),
    DiamondHoe => (1077, "diamond_hoe", 1, 1561),
    NetheriteSword => (1078, "netherite_sword", 1, 2031),
    NetheriteShovel => (1079, "netherite_shovel", 1, 2031),
    NetheritePickaxe => (1080, "netherite_pickaxe", 1, 2031),
    NetheriteAxe => (1081, "netherite_axe", 1, 2031),
    NetheriteHoe => (1082, "netherite_hoe", 1, 2031),
    Stick => (1083, "stick", 64, 0),
    MushroomStew => (1084, "mushroom_stew", 1, 0),
    String => (1085, "string", 64, 0),
    Feather => (1086, "feather", 64, 0),
    WheatSeeds => (1088, "wheat_seeds", 64, 0),
    Wheat => (1089, "wheat", 64, 0),
    Bread => (1090, "bread", 64, 0),
    LeatherHelmet => (1091, "leather_helmet", 1, 55),
    LeatherChestplate => (1092, "leather_chestplate", 1, 80),
    LeatherLeggings => (1093, "leather_leggings", 1, 75),
    LeatherBoots => (1094, "leather_boots", 1, 65),
    CopperHelmet => (1095, "copper_helmet", 1, 121),
    CopperChestplate => (1096, "copper_chestplate", 1, 176),
    CopperLeggings => (1097, "copper_leggings", 1, 165),
    CopperBoots => (1098, "copper_boots", 1, 143),
    ChainmailHelmet => (1099, "chainmail_helmet", 1, 165),
    ChainmailChestplate => (1100, "chainmail_chestplate", 1, 240),
    ChainmailLeggings => (1101, "chainmail_leggings", 1, 225),
    ChainmailBoots => (1102, "chainmail_boots", 1, 195),
    IronHelmet => (1103, "iron_helmet", 1, 165),
    IronChestplate => (1104, "iron_chestplate", 1, 240),
    IronLeggings => (1105, "iron_leggings", 1, 225),
    IronBoots => (1106, "iron_boots", 1, 195),
    DiamondHelmet => (1107, "diamond_helmet", 1, 363),
    DiamondChestplate => (1108, "diamond_chestplate", 1, 528),
    DiamondLeggings => (1109, "diamond_leggings", 1, 495),
    DiamondBoots => (1110, "diamond_boots", 1, 429),
    GoldenHelmet => (1111, "golden_helmet", 1, 77),
    GoldenChestplate => (1112, "golden_chestplate", 1, 112),
    GoldenLeggings => (1113, "golden_leggings", 1, 105),
    GoldenBoots => (1114, "golden_boots", 1, 91),
    NetheriteHelmet => (1115, "netherite_helmet", 1, 407),
    NetheriteChestplate => (1116, "netherite_chestplate", 1, 592),
    NetheriteLeggings => (1117, "netherite_leggings", 1, 555),
    NetheriteBoots => (1118, "netherite_boots", 1, 481),
    Flint => (1119, "flint", 64, 0),
    CookedPorkchop => (1121, "cooked_porkchop", 64, 0),
    GoldenApple => (1123, "golden_apple", 64, 0),
    MilkBucket => (1158,"milk_bucket",1,0),
    Bucket => (1151, "bucket", 16, 0),
    WaterBucket => (1152, "water_bucket", 1, 0),
    LavaBucket => (1153, "lava_bucket", 1, 0),
    Snowball => (1155, "snowball", 16, 0),
    Leather => (1157, "leather", 64, 0),
    Brick => (1166, "brick", 64, 0),
    ClayBall => (1167, "clay_ball", 64, 0),
    Paper => (1169, "paper", 64, 0),
    Book => (1170, "book", 64, 0),
    SlimeBall => (1171, "slime_ball", 64, 0),
    Egg => (1172, "egg", 16, 0),
    FishingRod => (1210, "fishing_rod", 1, 64),
    GlowstoneDust => (1213, "glowstone_dust", 64, 0),
    BoneMeal => (1239, "bone_meal", 64, 0),
    Bone => (1240, "bone", 64, 0),
    Sugar => (1241, "sugar", 64, 0),
    Shears => (1279, "shears", 1, 238),
    MelonSlice => (1280, "melon_slice", 64, 0),
    PumpkinSeeds => (1282, "pumpkin_seeds", 64, 0),
    MelonSeeds => (1283, "melon_seeds", 64, 0),
    CookedBeef => (1285, "cooked_beef", 64, 0),
    EnderPearl => (1289, "ender_pearl", 16, 0),
    BlazeRod => (1290, "blaze_rod", 64, 0),
    GoldNugget => (1292, "gold_nugget", 64, 0),
    GlassBottle => (1294, "glass_bottle", 64, 0),
    BlazePowder => (1298, "blaze_powder", 64, 0),
    MagmaCream => (1299, "magma_cream", 64, 0),
    EnderEye => (1302, "ender_eye", 64, 0),
    Carrot => (1403, "carrot", 64, 0),
    GoldenCarrot => (1408, "golden_carrot", 64, 0),
    NetherBrick => (1421, "nether_brick", 64, 0),
    Shield => (1471, "shield", 1, 336),
    IronNugget => (1481, "iron_nugget", 64, 0),
    CopperNugget => (1482, "copper_nugget", 64, 0),
}

impl Item {
    pub fn is_sword(self) -> bool {
        self.name().ends_with("_sword")
    }
    pub fn is_pickaxe(self) -> bool {
        self.name().ends_with("_pickaxe")
    }
    pub fn is_placeable(self) -> bool {
        matches!(self.id(), 1..=999)
            || matches!(
                self,
                Self::WaterBucket | Self::LavaBucket | Self::FlintAndSteel
            )
    }
    pub const fn tier(self) -> u8 {
        match self.id() {
            1048..=1052 | 1063..=1067 => 1,
            1053..=1062 => 2,
            1068..=1072 => 3,
            1073..=1077 => 4,
            1078..=1082 => 5,
            _ => 0,
        }
    }
    pub const fn mining_speed(self) -> f32 {
        match self.id() {
            1048..=1052 => 2.,
            1053..=1057 => 5.,
            1058..=1062 => 4.,
            1063..=1067 => 12.,
            1068..=1072 => 6.,
            1073..=1077 => 8.,
            1078..=1082 => 9.,
            _ => 1.,
        }
    }
    pub const fn armor_slot(self) -> Option<usize> {
        match self.id() {
            n @ 1091..=1118 => Some(5 + (n - 1091) as usize % 4),
            _ => None,
        }
    }
    pub const fn armor_points(self) -> u8 {
        let Some(slot) = self.armor_slot() else {
            return 0;
        };
        (match self.id() {
            1091..=1094 => [1, 3, 2, 1],
            1095..=1098 => [2, 4, 3, 1],
            1099..=1102 => [2, 5, 4, 1],
            1103..=1106 => [2, 6, 5, 2],
            1111..=1114 => [2, 5, 3, 1],
            _ => [3, 8, 6, 3],
        })[slot - 5]
    }
    pub const fn id(self) -> i32 {
        self.properties().0
    }
    pub const fn name(self) -> &'static str {
        self.properties().1
    }
    pub const fn max_stack(self) -> u8 {
        self.properties().2
    }
    pub const fn durability(self) -> u16 {
        self.properties().3
    }

    const fn potion(self) -> Option<u8> {
        match self {
            Self::SplashHealing => Some(25), // Instant Health II
            Self::SplashPoison => Some(28),
            Self::SplashSpeed => Some(13),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Stack {
    pub item: Item,
    pub count: u8,
    pub damage: u16,
    pub sharpness: u8,
    pub knockback: u8,
    pub protection: u8,
    pub efficiency: u8,
    pub feather_falling: u8,
    pub fire_aspect: u8,
    pub power: u8,
    pub punch: u8,
    pub unbreaking: u8,
    pub(crate) label: Option<[u8; 48]>,
}

/// Stable on-disk keys avoid registry renumbering and distinguish potions
/// whose protocol item ID is shared. Only occupied slots have a SavedStack.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedStack {
    item: String,
    count: u8,
    damage: u16,
    sharpness: u8,
    knockback: u8,
    protection: u8,
    #[serde(default)]
    efficiency: u8,
    #[serde(default)]
    feather_falling: u8,
    #[serde(default)]
    fire_aspect: u8,
    #[serde(default)]
    power: u8,
    #[serde(default)]
    punch: u8,
    #[serde(default)]
    unbreaking: u8,
    name: Option<String>,
}

impl Item {
    fn save_key(self) -> &'static str {
        match self {
            Self::SplashHealing => "splash_healing",
            Self::SplashPoison => "splash_poison",
            Self::SplashSpeed => "splash_speed",
            _ => self.name(),
        }
    }
}

impl SavedStack {
    pub(crate) fn snapshot(stack: Stack) -> Result<Self, String> {
        let saved = Self {
            item: stack.item.save_key().to_owned(),
            count: stack.count,
            damage: stack.damage,
            sharpness: stack.sharpness,
            knockback: stack.knockback,
            protection: stack.protection,
            efficiency: stack.efficiency,
            feather_falling: stack.feather_falling,
            fire_aspect: stack.fire_aspect,
            power: stack.power,
            punch: stack.punch,
            unbreaking: stack.unbreaking,
            name: stack.custom_name().map(str::to_owned),
        };
        // Avoid silently discarding unusual in-memory component data.
        if saved.restore()? != stack {
            return Err("unrepresentable stack components".into());
        }
        Ok(saved)
    }

    pub(crate) fn restore(&self) -> Result<Stack, String> {
        let item = Item::from_name(&self.item)
            .filter(|item| item.save_key() == self.item)
            .ok_or("unknown inventory item")?;
        if !(1..=item.max_stack()).contains(&self.count) {
            return Err("invalid inventory stack count".into());
        }
        if self.damage > 0 && self.damage >= item.durability() {
            return Err("invalid inventory item damage".into());
        }
        if self.sharpness > 5
            || self.knockback > 2
            || self.protection > 4
            || (!item.is_sword() && (self.sharpness != 0 || self.knockback != 0))
            || (item.armor_slot().is_none() && self.protection != 0)
        {
            return Err("invalid inventory enchantments".into());
        }
        let mut stack = Stack {
            damage: self.damage,
            sharpness: self.sharpness,
            knockback: self.knockback,
            protection: self.protection,
            ..Stack::new(item, self.count)
        };
        for (kind, level) in [
            ("efficiency", self.efficiency),
            ("feather_falling", self.feather_falling),
            ("fire_aspect", self.fire_aspect),
            ("power", self.power),
            ("punch", self.punch),
            ("unbreaking", self.unbreaking),
        ] {
            if level != 0 && !stack.enchant(kind, level) {
                return Err("invalid inventory enchantments".into());
            }
        }
        if let Some(name) = &self.name {
            if name.is_empty() || name.len() > 48 || name.contains('\0') {
                return Err("invalid inventory item name".into());
            }
            stack = stack.with_name(name);
        }
        Ok(stack)
    }
}

impl Stack {
    pub const fn new(item: Item, count: u8) -> Self {
        let limit = item.max_stack();
        let count = if count > limit { limit } else { count };
        Self {
            item: if count == 0 { Item::Air } else { item },
            count,
            damage: 0,
            sharpness: 0,
            knockback: 0,
            protection: 0,
            efficiency: 0,
            feather_falling: 0,
            fire_aspect: 0,
            power: 0,
            punch: 0,
            unbreaking: 0,
            label: None,
        }
    }

    pub const fn max_stack(self) -> u8 {
        self.item.max_stack()
    }
    pub fn with_name(mut self, name: &str) -> Self {
        let mut bytes = [0; 48];
        let name = name.split('\0').next().unwrap_or_default();
        let short = &name[..name.floor_char_boundary(48)];
        bytes[..short.len()].copy_from_slice(short.as_bytes());
        self.label = (!short.is_empty() && !self.is_empty()).then_some(bytes);
        self
    }
    pub fn custom_name(&self) -> Option<&str> {
        let bytes = self.label.as_ref()?;
        std::str::from_utf8(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())])
            .ok()
    }
    pub const fn is_empty(self) -> bool {
        self.count == 0 || matches!(self.item, Item::Air)
    }

    pub fn enchant(&mut self, kind: &str, level: u8) -> bool {
        let item = self.item;
        let field = match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "sharpness" if item.is_sword() && level <= 5 => &mut self.sharpness,
            "knockback" if item.is_sword() && level <= 2 => &mut self.knockback,
            "fire_aspect" if item.is_sword() && level <= 2 => &mut self.fire_aspect,
            "power" if item == Item::Bow && level <= 5 => &mut self.power,
            "punch" if item == Item::Bow && level <= 2 => &mut self.punch,
            "efficiency"
                if level <= 5 && (item == Item::Shears || item.tier() > 0 && !item.is_sword()) =>
            {
                &mut self.efficiency
            }
            "feather_falling" if item.armor_slot() == Some(8) && level <= 4 => {
                &mut self.feather_falling
            }
            "protection" if item.armor_slot().is_some() && level <= 4 => &mut self.protection,
            "unbreaking" if item.durability() > 0 && level <= 3 => &mut self.unbreaking,
            _ => return false,
        };
        *field = level;
        true
    }

    pub fn repair(&mut self, amount: u16) -> bool {
        if self.item.durability() == 0 || self.damage == 0 || amount == 0 {
            return false;
        }
        self.damage = self.damage.saturating_sub(amount);
        true
    }
    pub fn merge_enchantments(&mut self, other: Stack) -> bool {
        if self.item != other.item || self.item.durability() == 0 {
            return false;
        }
        let before = *self;
        let merge = |a: u8, b: u8, cap: u8| {
            if a == b && b != 0 {
                a.saturating_add(1).min(cap)
            } else {
                a.max(b).min(cap)
            }
        };
        self.sharpness = merge(self.sharpness, other.sharpness, 5);
        self.knockback = merge(self.knockback, other.knockback, 2);
        self.protection = merge(self.protection, other.protection, 4);
        self.efficiency = merge(self.efficiency, other.efficiency, 5);
        self.feather_falling = merge(self.feather_falling, other.feather_falling, 4);
        self.fire_aspect = merge(self.fire_aspect, other.fire_aspect, 2);
        self.power = merge(self.power, other.power, 5);
        self.punch = merge(self.punch, other.punch, 2);
        self.unbreaking = merge(self.unbreaking, other.unbreaking, 3);
        before != *self
    }

    /// Returns true only for the hit that breaks the item.
    pub fn damage(&mut self, amount: u16) -> bool {
        let limit = self.item.durability();
        if self.is_empty() || limit == 0 {
            return false;
        }
        let amount = if self.unbreaking == 0 {
            amount
        } else {
            use rand::Rng;
            let mut rng = rand::thread_rng();
            let chance = 1. / (1. + f64::from(self.unbreaking));
            let chance = if self.item.armor_slot().is_some() {
                0.6 + 0.4 * chance
            } else {
                chance
            };
            (0..amount).filter(|_| rng.gen_bool(chance)).count() as u16
        };
        self.damage = self.damage.saturating_add(amount);
        if self.damage < limit {
            return false;
        }
        *self = Self::default();
        true
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        if self.is_empty() {
            out.push(0);
            return;
        }
        var(out, i32::from(self.count.min(self.max_stack())));
        var(out, self.item.id());

        // Enchantment holder IDs follow the dynamic registry order in registry.rs.
        let enchants = [
            (8, self.efficiency),
            (9, self.feather_falling),
            (10, self.fire_aspect),
            (17, self.knockback),
            (26, self.power),
            (28, self.protection),
            (29, self.punch),
            (33, self.sharpness),
            (40, self.unbreaking),
        ];
        let levels = enchants.iter().filter(|(_, l)| *l != 0).count();
        let worn = self.damage > 0 && self.item.durability() > 0;
        let block = self.item.is_sword();
        let potion = self.item.potion();
        let additions = [
            worn,
            levels != 0,
            block,
            potion.is_some(),
            self.label.is_some(),
        ];
        out.extend([additions.into_iter().filter(|b| *b).count() as u8, 0]);

        if worn {
            out.push(3);
            var(out, i32::from(self.damage));
        }
        if let Some(name) = self.custom_name() {
            // Network NBT string tag with Java modified UTF-8 code units.
            out.extend([6, 8]);
            let start = out.len();
            out.extend([0, 0]);
            for unit in name.encode_utf16() {
                match unit {
                    1..=127 => out.push(unit as u8),
                    0..=2047 => out.extend([0xc0 | (unit >> 6) as u8, 0x80 | (unit & 63) as u8]),
                    _ => out.extend([
                        0xe0 | (unit >> 12) as u8,
                        0x80 | ((unit >> 6) & 63) as u8,
                        0x80 | (unit & 63) as u8,
                    ]),
                }
            }
            let len = (out.len() - start - 2) as u16;
            out[start..start + 2].copy_from_slice(&len.to_be_bytes());
        }
        if levels > 0 {
            out.extend([13, levels as u8]);
            for (id, level) in enchants {
                if level != 0 {
                    out.push(id);
                    var(out, i32::from(level));
                }
            }
        }
        if block {
            // blocks_attacks: instant activation, no disable cooldown.
            out.push(37);
            out.extend([0; 8]);
            out.push(1); // One damage reduction rule, any damage type.
            out.extend(180f32.to_be_bytes());
            out.push(0);
            out.extend(0f32.to_be_bytes());
            out.extend(0.5f32.to_be_bytes());
            // No automatic item wear, bypass tag or custom sounds.
            out.extend([0; 15]);
        }
        if let Some(id) = potion {
            // Present potion holder, no custom color, effects or name.
            out.extend([54, 1, id, 0, 0, 0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_components_fail_instead_of_truncating_or_clamping() {
        let valid = SavedStack::snapshot(Stack::new(Item::DiamondSword, 1)).unwrap();
        for bad in [
            SavedStack {
                count: 0,
                ..valid.clone()
            },
            SavedStack {
                count: 2,
                ..valid.clone()
            },
            SavedStack {
                damage: 1561,
                ..valid.clone()
            },
            SavedStack {
                sharpness: 6,
                ..valid.clone()
            },
            SavedStack {
                knockback: 3,
                ..valid.clone()
            },
            SavedStack {
                protection: 1,
                ..valid.clone()
            },
            SavedStack {
                name: Some("🐉".repeat(13)),
                ..valid.clone()
            },
            SavedStack {
                name: Some("foo\0bar".into()),
                ..valid.clone()
            },
            SavedStack {
                item: "unknown".into(),
                ..valid.clone()
            },
            SavedStack {
                item: "stone".into(),
                damage: 1,
                ..valid.clone()
            },
            SavedStack {
                item: "splash_potion".into(),
                ..valid.clone()
            },
        ] {
            assert!(bad.restore().is_err());
        }
        assert!(SavedStack::snapshot(Stack::default()).is_err());
        assert_eq!(valid.restore().unwrap(), Stack::new(Item::DiamondSword, 1));
    }

    fn encoded(stack: Stack) -> Vec<u8> {
        let mut bytes = vec![];
        stack.encode(&mut bytes);
        bytes
    }

    #[test]
    fn wear_is_saturating_and_break_removes_components() {
        let mut sword = Stack::new(Item::DiamondSword, 5);
        assert_eq!(sword.count, 1);
        sword.sharpness = 3;
        assert!(!sword.damage(1560));
        assert!(sword.damage(u16::MAX));
        assert_eq!(sword, Stack::default());
        assert_eq!(encoded(sword), [0]);
        assert!(!sword.damage(1));
    }

    #[test]
    fn sword_component_boundaries() {
        let mut sword = Stack::new(Item::DiamondSword, 1);
        sword.sharpness = 3;
        sword.knockback = 2;
        sword.damage(128);
        let bytes = encoded(sword);
        assert_eq!(
            &bytes[..15],
            &[1, 177, 8, 3, 0, 3, 128, 1, 13, 2, 17, 2, 33, 3, 37]
        );
        assert_eq!(bytes.len(), 15 + 8 + 1 + 13 + 15);
        assert_eq!(&bytes[33..37], &0.5f32.to_be_bytes());
    }

    #[test]
    fn potion_variants_share_item_but_not_contents() {
        for (item, potion) in [
            (Item::SplashHealing, 25),
            (Item::SplashPoison, 28),
            (Item::SplashSpeed, 13),
        ] {
            assert_eq!(
                encoded(Stack::new(item, 1)),
                [1, 187, 11, 1, 0, 54, 1, potion, 0, 0, 0]
            );
        }
    }

    #[test]
    fn names_and_tiers() {
        assert_eq!(
            Item::from_name("minecraft:wooden_pickaxe"),
            Some(Item::WoodenPickaxe)
        );
        assert_eq!(Item::GoldenPickaxe.tier(), 1);
        assert!(Item::GoldenPickaxe.mining_speed() > Item::IronPickaxe.mining_speed());
        assert_eq!(Item::ChainmailChestplate.armor_points(), 5);
        let s = Stack::new(Item::Stone, 1).with_name("⛏");
        assert_eq!(s.custom_name(), Some("⛏"));
        assert_eq!(encoded(s), [1, 1, 1, 0, 6, 8, 0, 3, 0xe2, 0x9b, 0x8f]);
        assert_eq!(
            s.with_name(&"🪨".repeat(20)).custom_name().unwrap().len(),
            48
        );
    }

    #[test]
    fn anvil_merges_supported_enchantments_and_preserves_wire_ids() {
        let mut bow = Stack::new(Item::Bow, 1);
        assert!(!bow.enchant("fire_aspect", 1));
        assert!(!bow.enchant("power", 6));
        assert!(bow.enchant("minecraft:power", 4));
        assert!(bow.enchant("unbreaking", 3));
        let mut other = bow;
        assert!(other.enchant("punch", 2));
        assert!(bow.merge_enchantments(other));
        assert_eq!(bow.power, 5);
        assert_eq!(bow.unbreaking, 3);
        assert_eq!(bow.punch, 2);
        let bytes = encoded(bow);
        assert!(bytes.ends_with(&[13, 3, 26, 5, 29, 2, 40, 3]));
        assert_eq!(SavedStack::snapshot(bow).unwrap().restore().unwrap(), bow);
        assert!(!bow.merge_enchantments(Stack::new(Item::DiamondSword, 1)));
        bow.damage = 200;
        assert!(bow.repair(127));
        assert_eq!(bow.damage, 73);
    }

    #[test]
    fn ordinary_and_enchanted_slots() {
        assert_eq!(encoded(Stack::new(Item::Stone, 80)), [64, 1, 0, 0]);
        let mut helmet = Stack::new(Item::DiamondHelmet, 1);
        helmet.protection = 4;
        assert_eq!(encoded(helmet), [1, 211, 8, 1, 0, 13, 1, 28, 4]);
    }
}
