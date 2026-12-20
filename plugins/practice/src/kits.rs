//! Slots use the Java player inventory numbering. No kit modifies the lobby.
use super::Kit;
pub struct Loadout {
    pub slots: Vec<(usize, &'static str, u8)>,
    pub protection: u8,
    pub sharpness: u8,
}

impl Kit {
    pub fn loadout(self) -> Loadout {
        let iron = [
            "iron_helmet",
            "iron_chestplate",
            "iron_leggings",
            "iron_boots",
        ];
        let diamond = [
            "diamond_helmet",
            "diamond_chestplate",
            "diamond_leggings",
            "diamond_boots",
        ];
        let (armor, protection, sharpness, mut slots) = match self {
            Self::BedFight | Self::FireballFight => {
                let mut slots = vec![
                    (36, "stone_sword", 1),
                    (37, "white_wool", 64),
                    (38, "iron_pickaxe", 1),
                    (39, "shears", 1),
                    (40, "oak_planks", 32),
                    (44, "golden_apple", 3),
                    (9, "white_wool", 64),
                ];
                if self == Self::FireballFight {
                    slots.push((41, "fire_charge", 4));
                }
                (iron, 0, 0, slots)
            }
            Self::PearlFight => (
                diamond,
                1,
                2,
                vec![
                    (36, "diamond_sword", 1),
                    (37, "ender_pearl", 16),
                    (38, "splash_speed", 1),
                    (39, "golden_apple", 5),
                    (44, "cooked_beef", 16),
                ],
            ),
            Self::Archer => (
                [
                    "leather_helmet",
                    "leather_chestplate",
                    "leather_leggings",
                    "leather_boots",
                ],
                0,
                0,
                vec![
                    (36, "bow", 1),
                    (37, "golden_apple", 2),
                    (44, "cooked_beef", 8),
                    (9, "arrow", 64),
                ],
            ),
            Self::Bridge => (
                iron,
                0,
                0,
                vec![
                    (36, "iron_sword", 1),
                    (37, "bow", 1),
                    (38, "diamond_pickaxe", 1),
                    (39, "white_wool", 64),
                    (40, "cobblestone", 64),
                    (44, "golden_apple", 4),
                    (9, "arrow", 8),
                ],
            ),
            Self::StickFight => {
                return Loadout {
                    slots: vec![(36, "stick", 1)],
                    protection: 0,
                    sharpness: 0,
                };
            }
            Self::Boxing | Self::Sumo => {
                return Loadout {
                    slots: if self == Self::Boxing {
                        vec![(36, "diamond_sword", 1)]
                    } else {
                        Vec::new()
                    },
                    protection: 0,
                    sharpness: 0,
                };
            }
            Self::Soup => {
                let mut slots = vec![(36, "diamond_sword", 1)];
                slots.extend((9..36).chain(37..45).map(|i| (i, "mushroom_stew", 1)));
                (iron, 0, 0, slots)
            }
            Self::Gapple => (
                diamond,
                4,
                5,
                vec![
                    (36, "diamond_sword", 1),
                    (37, "golden_apple", 64),
                    (38, "splash_speed", 1),
                    (39, "splash_speed", 1),
                    (44, "cooked_beef", 32),
                    (9, "diamond_helmet", 1),
                    (10, "diamond_chestplate", 1),
                    (11, "diamond_leggings", 1),
                    (12, "diamond_boots", 1),
                ],
            ),
            Self::Classic => (
                iron,
                0,
                0,
                vec![
                    (36, "iron_sword", 1),
                    (37, "fishing_rod", 1),
                    (38, "bow", 1),
                    (39, "golden_apple", 3),
                    (40, "cooked_beef", 8),
                    (9, "arrow", 16),
                ],
            ),
            Self::NoDebuff => {
                let mut slots = vec![
                    (36, "diamond_sword", 1),
                    (37, "ender_pearl", 16),
                    (43, "splash_speed", 1),
                    (44, "cooked_beef", 64),
                    (9, "splash_speed", 1),
                ];
                slots.extend((10..36).chain(38..43).map(|i| (i, "splash_healing", 1)));
                (diamond, 2, 3, slots)
            }
            Self::BuildUhc => (
                diamond,
                2,
                3,
                vec![
                    (36, "diamond_sword", 1),
                    (37, "fishing_rod", 1),
                    (38, "bow", 1),
                    (39, "cobblestone", 64),
                    (40, "water_bucket", 1),
                    (41, "lava_bucket", 1),
                    (42, "diamond_pickaxe", 1),
                    (43, "golden_apple", 6),
                    (44, "golden_apple", 3),
                    (9, "arrow", 64),
                    (10, "oak_planks", 64),
                    (11, "diamond_axe", 1),
                    (12, "water_bucket", 1),
                    (13, "lava_bucket", 1),
                    (14, "cooked_beef", 16),
                ],
            ),
            Self::Combo => (
                diamond,
                4,
                5,
                vec![
                    (36, "diamond_sword", 1),
                    (37, "golden_apple", 32),
                    (38, "splash_speed", 1),
                    (39, "splash_speed", 1),
                    (44, "cooked_beef", 16),
                ],
            ),
        };
        slots.extend(
            armor
                .into_iter()
                .enumerate()
                .map(|(i, name)| (i + 5, name, 1)),
        );
        Loadout {
            slots,
            protection,
            sharpness,
        }
    }
}
