//! Java Edition 26.4.1 item registry. Every wire ID resolves to a single
//! canonical item. Named variants retain game logic for supported items.
use crate::wire::var;
use std::{collections::HashMap, sync::LazyLock};

#[path = "item_registry.rs"]
mod item_registry;
use item_registry::ITEMS;

static BY_NAME: LazyLock<HashMap<&'static str, i32>> = LazyLock::new(|| {
    ITEMS
        .iter()
        .enumerate()
        .map(|(id, entry)| (entry.0, id as i32))
        .collect()
});

macro_rules! catalog {
    ($($kind:ident => $id:literal),* $(,)?) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Hash)]
        pub enum Item {
            #[default] Air,
            $( $kind, )*
            SplashHealing, SplashPoison, SplashSpeed,
            Registered(u16),
        }

        impl Item {
            pub const fn from_id(id: i32) -> Option<Self> {
                match id {
                    0 => Some(Self::Air),
                    $( $id => Some(Self::$kind), )*
                    n if n > 0 && (n as usize) < ITEMS.len() => Some(Self::Registered(n as u16)),
                    _ => None,
                }
            }

            pub const fn id(self) -> i32 {
                match self {
                    Self::Air => 0,
                    $( Self::$kind => $id, )*
                    Self::SplashHealing | Self::SplashPoison | Self::SplashSpeed => 1467,
                    Self::Registered(n) if (n as usize) < ITEMS.len() => n as i32,
                    Self::Registered(_) => 0,
                }
            }
        }
    };
}

catalog! {
    Stone => 1,
    Granite => 2,
    PolishedGranite => 3,
    Diorite => 4,
    PolishedDiorite => 5,
    Andesite => 6,
    PolishedAndesite => 7,
    GrassBlock => 66,
    Dirt => 67,
    Cobblestone => 74,
    OakPlanks => 75,
    Sand => 100,
    Gravel => 104,
    CoalOre => 105,
    IronOre => 107,
    CopperOre => 109,
    GoldOre => 111,
    DiamondOre => 119,
    CoalBlock => 124,
    AmethystBlock => 129,
    IronBlock => 131,
    CopperBlock => 132,
    GoldBlock => 140,
    DiamondBlock => 141,
    NetheriteBlock => 142,
    OakLog => 175,
    OakWood => 215,
    OakLeaves => 227,
    Glass => 243,
    LapisBlock => 245,
    Sandstone => 246,
    Cobweb => 249,
    WhiteWool => 262,
    BrownMushroom => 329,
    RedMushroom => 330,
    SugarCane => 339,
    OakSlab => 353,
    StoneSlab => 367,
    CobblestoneSlab => 372,
    Bricks => 388,
    MossyCobblestone => 405,
    Obsidian => 406,
    Torch => 407,
    Chest => 416,
    CraftingTable => 417,
    Furnace => 419,
    Ladder => 420,
    CobblestoneStairs => 421,
    Snow => 422,
    Ice => 423,
    SnowBlock => 424,
    Cactus => 429,
    Clay => 431,
    OakFence => 433,
    Pumpkin => 446,
    CarvedPumpkin => 447,
    JackOLantern => 448,
    SoulSand => 450,
    Glowstone => 457,
    StoneBricks => 465,
    IronBars => 480,
    GlassPane => 498,
    Melon => 499,
    Vine => 500,
    NetherBricks => 514,
    EnchantingTable => 524,
    EndStone => 526,
    EndStoneBricks => 527,
    EnderChest => 530,
    EmeraldBlock => 531,
    OakStairs => 532,
    Anvil => 570,
    QuartzBlock => 574,
    HayBlock => 596,
    PackedIce => 614,
    MagmaBlock => 672,
    BlueIce => 808,
    Redstone => 847,
    RedstoneTorch => 848,
    RedstoneBlock => 849,
    SlimeBlock => 854,
    Hopper => 857,
    Lever => 862,
    Tnt => 876,
    StoneButton => 879,
    OakButton => 881,
    StonePressurePlate => 894,
    OakPressurePlate => 898,
    OakDoor => 912,
    IronTrapdoor => 933,
    OakTrapdoor => 934,
    Rail => 970,
    FlintAndSteel => 1028,
    Bowl => 1029,
    Apple => 1030,
    Bow => 1031,
    Arrow => 1032,
    Coal => 1033,
    Charcoal => 1034,
    Diamond => 1035,
    Emerald => 1036,
    LapisLazuli => 1037,
    Quartz => 1038,
    AmethystShard => 1039,
    IronIngot => 1041,
    CopperIngot => 1043,
    GoldIngot => 1045,
    NetheriteIngot => 1046,
    WoodenSword => 1048,
    WoodenShovel => 1049,
    WoodenPickaxe => 1050,
    WoodenAxe => 1051,
    WoodenHoe => 1052,
    CopperSword => 1053,
    CopperShovel => 1054,
    CopperPickaxe => 1055,
    CopperAxe => 1056,
    CopperHoe => 1057,
    StoneSword => 1058,
    StoneShovel => 1059,
    StonePickaxe => 1060,
    StoneAxe => 1061,
    StoneHoe => 1062,
    GoldenSword => 1063,
    GoldenShovel => 1064,
    GoldenPickaxe => 1065,
    GoldenAxe => 1066,
    GoldenHoe => 1067,
    IronSword => 1068,
    IronShovel => 1069,
    IronPickaxe => 1070,
    IronAxe => 1071,
    IronHoe => 1072,
    DiamondSword => 1073,
    DiamondShovel => 1074,
    DiamondPickaxe => 1075,
    DiamondAxe => 1076,
    DiamondHoe => 1077,
    NetheriteSword => 1078,
    NetheriteShovel => 1079,
    NetheritePickaxe => 1080,
    NetheriteAxe => 1081,
    NetheriteHoe => 1082,
    Stick => 1083,
    MushroomStew => 1084,
    String => 1085,
    Feather => 1086,
    Gunpowder => 1087,
    WheatSeeds => 1088,
    Wheat => 1089,
    Bread => 1090,
    LeatherHelmet => 1091,
    LeatherChestplate => 1092,
    LeatherLeggings => 1093,
    LeatherBoots => 1094,
    CopperHelmet => 1095,
    CopperChestplate => 1096,
    CopperLeggings => 1097,
    CopperBoots => 1098,
    ChainmailHelmet => 1099,
    ChainmailChestplate => 1100,
    ChainmailLeggings => 1101,
    ChainmailBoots => 1102,
    IronHelmet => 1103,
    IronChestplate => 1104,
    IronLeggings => 1105,
    IronBoots => 1106,
    DiamondHelmet => 1107,
    DiamondChestplate => 1108,
    DiamondLeggings => 1109,
    DiamondBoots => 1110,
    GoldenHelmet => 1111,
    GoldenChestplate => 1112,
    GoldenLeggings => 1113,
    GoldenBoots => 1114,
    NetheriteHelmet => 1115,
    NetheriteChestplate => 1116,
    NetheriteLeggings => 1117,
    NetheriteBoots => 1118,
    Flint => 1119,
    CookedPorkchop => 1121,
    GoldenApple => 1123,
    Bucket => 1151,
    WaterBucket => 1152,
    LavaBucket => 1153,
    Snowball => 1155,
    Leather => 1157,
    MilkBucket => 1158,
    Brick => 1166,
    ClayBall => 1167,
    Paper => 1169,
    Book => 1170,
    SlimeBall => 1171,
    Egg => 1172,
    Compass => 1175,
    FishingRod => 1210,
    Clock => 1211,
    GlowstoneDust => 1213,
    BoneMeal => 1239,
    Bone => 1240,
    Sugar => 1241,
    Shears => 1279,
    MelonSlice => 1280,
    PumpkinSeeds => 1282,
    MelonSeeds => 1283,
    CookedBeef => 1285,
    EnderPearl => 1289,
    BlazeRod => 1290,
    GoldNugget => 1292,
    GlassBottle => 1294,
    BlazePowder => 1298,
    MagmaCream => 1299,
    EnderEye => 1302,
    Carrot => 1403,
    GoldenCarrot => 1408,
    NetherBrick => 1421,
    Shield => 1471,
    IronNugget => 1481,
    CopperNugget => 1482,
}

impl Item {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.strip_prefix("minecraft:").unwrap_or(name) {
            "splash_healing" | "healing" => Some(Self::SplashHealing),
            "splash_poison" | "poison" => Some(Self::SplashPoison),
            "splash_speed" | "speed" => Some(Self::SplashSpeed),
            key => Self::from_id(*BY_NAME.get(key)?),
        }
    }

    pub fn is_sword(self) -> bool {
        self.name().ends_with("_sword")
    }
    pub fn is_pickaxe(self) -> bool {
        self.name().ends_with("_pickaxe")
    }
    pub fn is_placeable(self) -> bool {
        ITEMS[self.id() as usize].3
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
    pub const fn name(self) -> &'static str {
        ITEMS[self.id() as usize].0
    }
    pub const fn max_stack(self) -> u8 {
        // Air is an empty slot, never a storable stack.
        if self.id() == 0 {
            0
        } else {
            ITEMS[self.id() as usize].1
        }
    }
    pub const fn durability(self) -> u16 {
        ITEMS[self.id() as usize].2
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
    pub(crate) stew: Option<(u8, u16)>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stew: Option<(String, u16)>,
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
            stew: stack.stew.and_then(|(id, duration)| {
                STEW_EFFECTS
                    .iter()
                    .find(|(_, value)| *value == id)
                    .map(|(name, _)| ((*name).into(), duration))
            }),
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
            || (!item.is_sword()
                && (self.sharpness != 0 || (self.knockback != 0 && item != Item::Stick)))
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
        if let Some((effect, duration)) = &self.stew
            && !stack.set_stew(effect, *duration)
        {
            return Err("invalid stew effect".into());
        }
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

const STEW_EFFECTS: &[(&str, u8)] = &[
    ("jump_boost", 7),
    ("nausea", 8),
    ("regeneration", 9),
    ("fire_resistance", 11),
    ("blindness", 14),
    ("night_vision", 15),
    ("weakness", 17),
    ("poison", 18),
    ("wither", 19),
    ("saturation", 22),
];

impl Stack {
    pub fn set_stew(&mut self, effect: &str, duration: u16) -> bool {
        if self.item.id() != 1518 || duration == 0 {
            return false;
        }
        let key = effect.strip_prefix("minecraft:").unwrap_or(effect);
        let Some(&(_, id)) = STEW_EFFECTS.iter().find(|(name, _)| *name == key) else {
            return false;
        };
        self.stew = Some((id, duration));
        true
    }

    pub const fn new(item: Item, count: u8) -> Self {
        let item = match item {
            Item::Registered(id) => match Item::from_id(id as i32) {
                Some(canonical) => canonical,
                None => Item::Air,
            },
            other => other,
        };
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
            stew: None,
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
        self.count == 0 || self.item.id() == 0
    }

    pub fn enchant(&mut self, kind: &str, level: u8) -> bool {
        let item = self.item;
        let field = match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "sharpness" if item.is_sword() && level <= 5 => &mut self.sharpness,
            "knockback" if (item.is_sword() || item == Item::Stick) && level <= 2 => {
                &mut self.knockback
            }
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
            self.stew.is_some(),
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
        if let Some((id, duration)) = self.stew {
            out.extend([56, 1, id]);
            var(out, i32::from(duration));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_item_has_one_canonical_name_and_round_trips() {
        assert_eq!(ITEMS.len(), 1686);
        assert_eq!(BY_NAME.len(), ITEMS.len());
        for (index, &(name, limit, durability, _)) in ITEMS.iter().enumerate() {
            let id = index as i32;
            let item = Item::from_id(id).unwrap();
            assert_eq!(item.id(), id);
            assert_eq!(item.name(), name);
            assert_eq!(Item::from_name(name), Some(item));
            assert_eq!(Item::from_name(&format!("minecraft:{name}")), Some(item));
            assert_eq!(item.durability(), durability);
            let mut stack = Stack::new(item, u8::MAX);
            if id == 0 {
                assert!(stack.is_empty());
                assert_eq!(encoded(stack), [0]);
                continue;
            }
            assert_eq!(stack.count, limit);
            stack.damage = durability.saturating_sub(1);
            let data = encoded(stack);
            let mut wire = data.as_slice();
            assert_eq!(crate::wire::int(&mut wire).unwrap(), i32::from(limit));
            assert_eq!(crate::wire::int(&mut wire).unwrap(), id);
            let snapshot = SavedStack::snapshot(stack).unwrap();
            let json = serde_json::to_string(&snapshot).unwrap();
            let restored: SavedStack = serde_json::from_str(&json).unwrap();
            assert_eq!(restored.restore().unwrap(), stack);
        }
    }

    #[test]
    fn registry_boundaries_canonicalize_explicit_registered_values() {
        assert_eq!(Item::from_id(-1), None);
        assert_eq!(Item::from_id(1686), None);
        assert_eq!(Item::from_name("custom:stone"), None);
        assert!(Stack::new(Item::Registered(u16::MAX), 1).is_empty());
        assert_eq!(
            Stack::new(Item::Registered(1073), 1).item,
            Item::DiamondSword
        );
        assert_eq!(Item::from_name("honey_bottle").unwrap().max_stack(), 16);
        assert_eq!(Item::from_name("elytra").unwrap().durability(), 432);
        assert!(!Item::from_name("elytra").unwrap().is_placeable());
        assert!(Item::from_name("white_banner").unwrap().is_placeable());
    }

    #[test]
    fn stew_effect_uses_holder_id_and_varint_duration() {
        let mut stew = Stack::new(Item::from_name("suspicious_stew").unwrap(), 1);
        assert!(!stew.set_stew("poison", 0));
        assert!(!stew.set_stew("unknown", 200));
        assert!(stew.set_stew("minecraft:poison", 220));
        assert!(encoded(stew).ends_with(&[56, 1, 18, 220, 1]));
        let mut saved = SavedStack::snapshot(stew).unwrap();
        assert_eq!(saved.restore().unwrap(), stew);
        saved.item = "stone".into();
        assert!(saved.restore().is_err());
    }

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
                count: 2,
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
            let stack = Stack::new(item, 1);
            assert_eq!(
                SavedStack::snapshot(stack).unwrap().restore().unwrap(),
                stack
            );
            assert_eq!(
                encoded(Stack::new(item, 1)),
                [1, 187, 11, 1, 0, 54, 1, potion, 0, 0, 0]
            );
        }
        let plain = Stack::new(Item::from_name("splash_potion").unwrap(), 1);
        assert_eq!(encoded(plain), [1, 187, 11, 0, 0]);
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
