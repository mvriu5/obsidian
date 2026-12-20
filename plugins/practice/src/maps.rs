//! Coordinates are relative to the centre block. The walled playing surfaces
//! have normal friction, clear lines of sight and identical opposing halves.
use std::collections::BTreeMap;

type Material = &'static str;
type Cell = [i32; 3];
type Plan = BTreeMap<Cell, Material>;

// Signed distance to the rectangular or chamfered boundary in one quadrant.
fn margin(index: usize, x: i32, z: i32) -> i32 {
    let (length, width, diagonal) = match index {
        0 => (21, 15, 36),
        1 => (22, 16, 30),
        2 => (23, 14, 32),
        3 => (28, 21, 41),
        4 => (31, 23, 43),
        7 => (23, 16, 34),
        8 => (25, 17, 33),
        9 => (30, 22, 44),
        _ => (30, 24, 48),
    };
    (length - x).min(width - z).min(diagonal - x - z)
}

pub fn interior(index: usize, x: i32, z: i32) -> bool {
    // Let players actually fall off the ring before the host ends the round.
    if index == 6 {
        return x.unsigned_abs() <= 16 && z.unsigned_abs() <= 16;
    }
    index < crate::MAPS.len()
        && x.unsigned_abs() < 32
        && z.unsigned_abs() < 32
        && margin(index, x.abs(), z.abs()) > 0
}

fn paving(index: usize, x: i32, z: i32, edge: i32) -> Material {
    let pad = (x - 10).abs() + z;
    if index == 3 {
        return match pad {
            0 => "gold_block",
            2 => "oak_planks",
            _ if x + z == 2 => "mossy_cobblestone",
            _ if x + z == 0 => "glowstone",
            _ if (x + 3 * z) % 17 == 0 && z < 3 => "dirt",
            _ => "grass_block",
        };
    }
    let (tile, trim, accent, light) = match index {
        0 => (
            "polished_andesite",
            "stone_bricks",
            "copper_block",
            "polished_diorite",
        ),
        1 => (
            "sandstone",
            "polished_granite",
            "lapis_block",
            "quartz_block",
        ),
        4 => (
            "quartz_block",
            "polished_diorite",
            "diamond_block",
            "gold_block",
        ),
        7 => ("oak_planks", "dark_oak_log", "pink_wool", "smooth_quartz"),
        8 => (
            "smooth_quartz",
            "dark_prismarine",
            "oxidized_copper",
            "sea_lantern",
        ),
        9 => (
            "deepslate_tiles",
            "polished_blackstone_bricks",
            "amethyst_block",
            "pearlescent_froglight",
        ),
        5 => ("stone_bricks", "nether_bricks", "copper_block", "glowstone"),
        _ => (
            "snow_block",
            "polished_diorite",
            "amethyst_block",
            "quartz_block",
        ),
    };
    // Both spawn diamonds point towards the central star.
    match (x + z, pad) {
        (0, _) | (_, 0) => "gold_block",
        (4, _) | (_, 2) => accent,
        (1..=3, _) if x.min(z) == 0 => light,
        (1..=3, _) | (_, 1) => trim,
        _ if edge == 1 => trim,
        _ if edge == 2 && (x + z) % 4 == 0 => "glowstone",
        _ if edge == 2 => light,
        _ if index == 1 && (75..=89).contains(&(x * x + z * z)) => accent,
        _ if index == 2 && x == z && x < 10 => light,
        _ if index == 0 && x % 6 == 3 && z % 6 == 3 => trim,
        _ if index == 4 && (194..=217).contains(&(x * x + z * z)) => accent,
        _ if index == 4 && x.min(z) == 0 && x.max(z) % 4 == 0 => light,
        _ if index == 4 && x.min(z) == 1 => trim,
        _ if index == 5 && (x + z == 17 || x + z == 19) => trim,
        _ if index == 5 && x + z == 18 => accent,
        _ if index == 5 && z == 6 && (5..=11).contains(&x) => accent,
        _ if index == 5 && (x + 2 * z) % 13 == 0 => "andesite",
        _ if index == 7 && (x + 2 * z) % 19 == 0 => "pink_wool",
        _ if index == 7 && (x == 7 || z == 6) => "oak_wood",
        _ if index == 8 && (x * x + z * z + 4) % 80 < 9 => accent,
        _ if index == 9 && (108..=128).contains(&(x * x + z * z)) => light,
        _ if index == 9 && (x == z || x + z == 18) => accent,
        _ => tile,
    }
}

// Lantern galleries, curved roof lines and layered cherry crowns.
fn sakura(p: &mut Plan, x: i32, z: i32, d: i32) {
    if d == 0 {
        let u = if x == 23 { z } else { x };
        for y in 1..=6 {
            p.insert(
                [x, 64 + y, z],
                match (u % 6, y) {
                    (0, _) | (_, 1 | 5) => "dark_oak_log",
                    (3, 4) => "ochre_froglight",
                    (_, 6) => "nether_bricks",
                    _ => "smooth_quartz",
                },
            );
        }
    }
    if x <= 7 && (16..=18).contains(&z) {
        for y in [72, 75] {
            let h = y + (x / 6) * 2;
            p.insert([x, h, z], "nether_bricks");
            p.insert([x, h - 1, z], "polished_granite");
        }
        if x == 5 && z == 16 {
            for y in 65..=74 {
                p.insert([x, y, z], "polished_granite");
            }
        }
    }
    for (cx, cz, h) in [(15, 20, 78), (27, 6, 75), (5, 23, 76)] {
        let dx = x - cx;
        let r = dx * dx + (z - cz).pow(2);
        if r <= 1 {
            for y in 64..h {
                p.insert([x, y, z], "dark_oak_log");
            }
        }
        for dy in -3i32..=4 {
            if r + dy * dy * 2 <= 28 + (x * z + dy).rem_euclid(5) {
                p.insert(
                    [x, h + dy, z],
                    match (x + z * 2 + dy).rem_euclid(13) {
                        0 => "pearlescent_froglight",
                        1..=3 => "pink_wool",
                        _ => "cherry_leaves",
                    },
                );
            }
        }
    }
}
// Concentric sea-glass arches with gold finials above a prismarine sea wall.
fn reef(p: &mut Plan, x: i32, z: i32, d: i32) {
    if d == 0 {
        let t = (x + z * 2) % 7;
        for y in 1..=6 {
            p.insert(
                [x, 64 + y, z],
                match (t, y) {
                    (_, 1 | 6) => "dark_prismarine",
                    (0, _) => "quartz_pillar",
                    (3, 3) => "sea_lantern",
                    _ => "cyan_stained_glass",
                },
            );
        }
    }
    if (17..=19).contains(&z) && x <= 17 || (25..=27).contains(&x) && z <= 9 {
        let u = if x >= 25 { z } else { x };
        let offset = (u % 8 - 4).abs();
        let h = 76 - offset * offset / 4;
        for y in 65..=h {
            let mat = if y == h {
                "oxidized_copper"
            } else if y == h - 1 {
                "sea_lantern"
            } else if offset == 4 {
                "quartz_pillar"
            } else if offset == 3 || y == h - 2 {
                "dark_prismarine"
            } else {
                "light_blue_stained_glass"
            };
            p.insert([x, y, z], mat);
        }
        if offset == 0 {
            p.insert([x, h + 1, z], "gold_block");
        }
    }
    let r = (x - 21).pow(2) + (z - 15).pow(2);
    if (1..=12).contains(&r) && d < 0 {
        for y in 65..=84 - r / 2 {
            p.insert(
                [x, y, z],
                if y == 84 - r / 2 {
                    "sea_lantern"
                } else if r < 6 {
                    "warped_planks"
                } else {
                    "dark_prismarine"
                },
            );
        }
    }
}
// Obsidian observatory. A stepped eclipse hangs above each end gate.
fn eclipse(p: &mut Plan, x: i32, z: i32, d: i32) {
    if d == 0 {
        let u = if z == 22 { x } else { z };
        for y in 1..=6 + i32::from(u % 5 == 0) * 3 {
            p.insert(
                [x, 64 + y, z],
                match (u % 5, y) {
                    (0, 9) => "pearlescent_froglight",
                    (_, 6) => "amethyst_block",
                    (0, _) => "obsidian",
                    (_, 3) => "purple_stained_glass",
                    _ => "polished_blackstone_bricks",
                },
            );
        }
    }
    if (30..=31).contains(&x) && z <= 9 {
        for y in 70i32..=88 {
            let r = z * z + (y - 79).pow(2);
            if r <= 78 {
                p.insert(
                    [x, y, z],
                    match r {
                        0..=35 => "obsidian",
                        36..=42 => "gold_block",
                        43..=54 => "ochre_froglight",
                        55..=64 => "amethyst_block",
                        _ => "purpur_block",
                    },
                );
            }
        }
    }
    if (22..=25).contains(&z) && x % 8 <= 2 {
        let h = 84 - (x % 8 - 1).abs() * 3 - (z - 23).abs() * 2;
        for y in 65..=h {
            p.insert(
                [x, y, z],
                if y == h {
                    "pearlescent_froglight"
                } else if y >= h - 4 {
                    "amethyst_block"
                } else {
                    "obsidian"
                },
            );
        }
    }
}
fn citadel(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if d == 0 {
        let u = if x == 21 { z } else { x };
        let height = if u <= 5 { 9 } else { 6 };
        for y in 1..=height + i32::from(u % 2 == 0) {
            let material = match (u, y) {
                (0..=2, 1..=4) | (0..=1, 5) => "oak_wood",
                (3, 1..=5) | (2, 5..=6) | (0..=1, 6) => "nether_bricks",
                (0, 7) => "gold_block",
                (4, 3..=7) => "copper_block",
                (_, 1) => "cobblestone",
                (_, 4) if u % 4 == 0 => "glowstone",
                _ if y == height => "polished_andesite",
                _ => "stone_bricks",
            };
            plan.insert([x, 64 + y, z], material);
        }
    }
    // Hollow corner towers with a projecting crown and beacon.
    let r = (x - 21).abs().max((z - 15).abs());
    if r == 2 {
        for y in 0..=11 {
            plan.insert(
                [x, 64 + y, z],
                match y {
                    0..=2 | 9 => "nether_bricks",
                    7..=8 if x == 21 || z == 15 => "glowstone",
                    _ => "stone_bricks",
                },
            );
        }
    }
    if r <= 3 {
        plan.insert([x, 75, z], "polished_andesite");
        if r == 3 && (x + z) % 2 == 0 {
            plan.insert([x, 76, z], "stone_bricks");
        }
        if r == 0 {
            for y in 76..=79 {
                plan.insert([x, y, z], "oak_fence");
            }
            plan.insert([x, 80, z], "glowstone");
        }
    }
}

fn oasis(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if d == 0 || d == -1 {
        let u = if x >= 22 { z } else { x };
        for y in 1..=4 {
            plan.insert(
                [x, 64 + y, z],
                match (d, y) {
                    (0, 2) if u % 5 == 0 => "glowstone",
                    (0, 2) => "lapis_block",
                    (_, 4) => "end_stone_bricks",
                    _ => "sandstone",
                },
            );
        }
    }
    // Domed pavilions seen through three tiers of stepped arches.
    let r = (x - 8).pow(2) + (z - 20).pow(2);
    if r <= 16 {
        for y in 0..=13 {
            let material = match y {
                0 | 7 => "sandstone",
                1..=6 if (x - 8).abs() == 2 && (z - 20).abs() == 2 => "quartz_block",
                6 if r <= 6 => "glowstone",
                8 if r <= 13 => "gold_block",
                9 if r <= 10 => "lapis_block",
                10 if r <= 5 => "lapis_block",
                11 if r <= 1 => "lapis_block",
                12 if r == 0 => "gold_block",
                13 if r == 0 => "glowstone",
                _ => continue,
            };
            plan.insert([x, 64 + y, z], material);
        }
    }
    for (a, b, h) in [(19, 15, 10), (24, 6, 8), (3, 21, 9)] {
        if x == a && z == b {
            for y in 0..h {
                plan.insert([x, 64 + y, z], "oak_log");
            }
        }
        let dx = (x - a).abs();
        let dz = (z - b).abs();
        let span = dx.max(dz);
        if span <= 3 && (dx.min(dz) == 0 || (dx == dz && span < 3)) {
            plan.insert([x, 64 + h - (span / 2), z], "oak_leaves");
            if span == 0 {
                plan.insert([x, 65 + h, z], "oak_leaves");
            }
        }
    }
}

fn glacier(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if (-2..=0).contains(&d) {
        let ridge = 4 + (x * 7 + z * 13) % 3 - d;
        for y in 1..=ridge {
            let material = match y {
                1 => "polished_diorite",
                2 if (x + z) % 5 == 0 => "glowstone",
                _ if y == ridge => "snow_block",
                _ if y >= ridge - 2 => "packed_ice",
                _ => "blue_ice",
            };
            plan.insert([x, 64 + y, z], material);
        }
    }
    // Faceted crystal groups on the far side of the snow shelf.
    for (a, b, height) in [
        (0, 19, 16),
        (4, 18, 11),
        (11, 19, 13),
        (16, 18, 9),
        (22, 15, 18),
        (26, 9, 13),
        (27, 3, 10),
    ] {
        let r = (x - a).abs() + (z - b).abs();
        if r > 3 {
            continue;
        }
        let cap = height - r * 3;
        for y in 0..=cap {
            let material = match y {
                _ if y == cap => "snow_block",
                _ if y == cap - 1 => "glass",
                _ if y >= height - 5 => "packed_ice",
                _ if x < a => "amethyst_block",
                _ => "blue_ice",
            };
            plan.insert([x, 64 + y, z], material);
        }
    }
}

// Shallow banks never require more than a one-block step. The entire
// nine-block central strip stays at spawn elevation for bow and rod duels.
fn highlands(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if d > 0 {
        let hill = ((x - 15).abs() + 2 * (z - 14).abs()).min(2 * x + (z - 17).abs());
        let rise = i32::from(hill <= 9) + i32::from(hill <= 4);
        for y in 1..=rise {
            plan.insert(
                [x, 64 + y, z],
                if y == rise { "grass_block" } else { "dirt" },
            );
        }
        return;
    }
    if d >= -1 {
        let h = 6 + (x * 7 + z * 11) % 3;
        for y in 0..=h {
            let block = match y {
                _ if y == h => "grass_block",
                _ if y >= h - 2 => "dirt",
                _ if (x + y + 2 * z) % 5 == 0 => "mossy_cobblestone",
                _ if (2 * x + z) % 3 == 0 => "andesite",
                _ => "stone",
            };
            plan.insert([x, 64 + y, z], block);
        }
    }
    // Pines on the ridgeline. Each tier tapers to a single leaf.
    for (a, b, h) in [
        (0, 22, 10),
        (8, 22, 7),
        (16, 22, 12),
        (23, 19, 8),
        (29, 12, 10),
        (29, 4, 7),
    ] {
        let span = (x - a).abs() + (z - b).abs();
        if span > 3 {
            continue;
        }
        if span == 0 {
            for y in 0..h + 6 {
                plan.insert([x, 64 + y, z], "oak_log");
            }
        }
        for i in 0..=6 {
            if span <= [3, 2, 1, 2, 1, 1, 0][i] {
                plan.insert([x, 64 + h + i as i32, z], "oak_leaves");
            }
        }
    }
}

fn zenith(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if d > 0 {
        return;
    }
    if d >= -1 {
        for y in 0..=5 {
            let block = match y {
                1 => "polished_diorite",
                2..=4 if (x + 2 * z) % 7 != 0 => "glass",
                5 if (x + z) % 4 == 0 => "diamond_block",
                _ => "quartz_block",
            };
            plan.insert([x, 64 + y, z], block);
        }
    }
    // Colonnades and their stepped cornices, on both axes.
    for (along, out) in [(x, z - 25), (z, x - 33)] {
        if out.abs() > 2 || along > 13 {
            continue;
        }
        let offset = (along % 6 - 3).abs();
        for y in 0..=14 {
            let block = match y {
                0..=4 => "polished_diorite",
                5 | 12 if offset < 2 => "gold_block",
                6..=11 if offset == 0 && out.abs() <= 1 => "quartz_block",
                6..=11 if offset == 0 => "diamond_block",
                13 => "quartz_block",
                14 if along % 3 == 0 => "glowstone",
                _ => continue,
            };
            plan.insert([x, 64 + y, z], block);
        }
        // Floating sun disk above each temple.
        if out == 0 {
            for y in 16..=26 {
                match along * along + (y - 21) * (y - 21) {
                    20..=28 => {
                        plan.insert([x, 64 + y, z], "gold_block");
                    }
                    0..=4 => {
                        plan.insert([x, 64 + y, z], "glowstone");
                    }
                    _ => {}
                }
            }
        }
    }
    // Clouds between temples are entirely beyond the playable area.
    for (a, b, h) in [(23, 23, 11), (27, 24, 12), (29, 21, 10)] {
        for dy in -2..=2 {
            if (a - x).pow(2) + (b - z).pow(2) + dy * dy * 3 <= 15 {
                plan.insert([x, 64 + h + dy, z], "white_wool");
            }
        }
    }
}

fn ember(plan: &mut Plan, x: i32, z: i32, d: i32) {
    if d > 0 {
        return;
    }
    if d >= -1 {
        let u = if x >= 30 { z } else { x };
        let h = 6 + i32::from(u % 6 == 0) * 3;
        for y in 0..=h {
            let block = match y {
                0..=1 => "obsidian",
                2 if u % 6 != 0 => "copper_block",
                4 if u % 6 == 0 => "glowstone",
                _ if y == h => "netherite_block",
                _ => "nether_bricks",
            };
            plan.insert([x, 64 + y, z], block);
        }
    }
    // Forge stacks with inset glowing seams. Avoid live lava or damaging
    // magma so a wall combo doesn't introduce environmental damage.
    for (a, b, h) in [
        (0, 27, 15),
        (13, 27, 11),
        (24, 26, 17),
        (31, 20, 13),
        (33, 8, 15),
    ] {
        let dx = (a - x).abs();
        let dz = (b - z).abs();
        let r = dx.max(dz);
        if r > 3 {
            continue;
        }
        for y in 0..=h + 2 {
            let block = match (r, y) {
                (3, _) if y == h || y == 6 => "netherite_block",
                (3, _) if y < 6 => "nether_bricks",
                (3, _) => continue,
                (2, _) if y > h && dx + dz == 4 => "obsidian",
                (_, _) if y > h => continue,
                (2, _) if y > 6 && dx.min(dz) == 0 => "glowstone",
                (2, _) if y > 6 && dx.min(dz) == 1 => "copper_block",
                (2, _) => "obsidian",
                (_, _) if y == h => "glowstone",
                _ => continue,
            };
            plan.insert([x, 64 + y, z], block);
        }
    }
}

/// A player's feet can still overlap the last edge block. Allow that overlap
/// and normal jumps. A fall or a clean launch beyond the rim ends the round.
pub fn sumo_out([x, y, z]: [f64; 3]) -> bool {
    y < 70.95 || (x - 0.5).hypot(z - 0.5) > 8.5
}

fn dohyo(plan: &mut Plan, x: i32, z: i32, _: i32) {
    let r2 = x * x + z * z;
    if r2 <= 52 {
        let surface = match r2 {
            42.. => "smooth_quartz",
            34.. => "dark_oak_log",
            _ if x == 2 && z <= 1 => "white_wool",
            _ if x == 4 && z == 0 => "gold_block",
            _ => "oak_planks",
        };
        plan.insert([x, 70, z], surface);
        plan.insert(
            [x, 69, z],
            if r2 >= 42 {
                "gold_block"
            } else {
                "dark_oak_log"
            },
        );
        if r2 <= 36 {
            plan.insert([x, 68, z], "polished_blackstone_bricks");
        }
    }
    // A dark recessed basin creates a clear visual drop below the ring.
    if x.max(z) <= 19 {
        plan.insert(
            [x, 64, z],
            if (85..=98).contains(&r2) {
                "cyan_stained_glass"
            } else {
                "obsidian"
            },
        );
    }
    // North and south viewing decks and timber gates.
    if (11..=15).contains(&z) && x <= 9 {
        for y in 65..=72 {
            plan.insert(
                [x, y, z],
                match y {
                    72 => "dark_oak_log",
                    71 if x % 4 == 0 => "ochre_froglight",
                    70 => "copper_block",
                    _ => "deepslate_tiles",
                },
            );
        }
    }
    if z == 14 {
        if x == 5 {
            for y in 73..=81 {
                plan.insert(
                    [x, y, z],
                    if y <= 74 {
                        "polished_blackstone_bricks"
                    } else {
                        "polished_granite"
                    },
                );
            }
        }
        if x <= 6 {
            plan.insert([x, 79, z], "polished_granite");
        }
        if x <= 8 {
            plan.insert([x, 81, z], "polished_granite");
            plan.insert([x, 82 + i32::from(x >= 7), z], "dark_oak_log");
        }
        if x == 3 {
            plan.insert([x, 78, z], "ochre_froglight");
        }
    }
    // Mirrored flowering trees stand outside the knockback area.
    let distance = (x - 14).abs() + (z - 6).abs();
    if distance <= 3 {
        for y in 65..=69 {
            plan.insert([x, y, z], if y == 69 { "moss_block" } else { "andesite" });
        }
        if distance == 0 {
            for y in 70..=76 {
                plan.insert([x, y, z], "dark_oak_log");
            }
        }
        for y in 75i32..=79 {
            if distance + (y - 77).abs() <= 3 {
                plan.insert(
                    [x, y, z],
                    if y == 77 && distance == 1 {
                        "pearlescent_froglight"
                    } else {
                        "cherry_leaves"
                    },
                );
            }
        }
    }
}

/// Highlands has multiple objectives, each with its own immutable template.
pub fn build_for(index: usize, kit: super::Kit) -> Vec<(Cell, Material)> {
    use super::Kit;
    let base = build(index);
    if index != 3 || !matches!(kit, Kit::BedFight | Kit::FireballFight | Kit::Bridge) {
        return base;
    }
    let bridge = kit == Kit::Bridge;
    let mut plan: Plan = base.into_iter().collect();
    if bridge {
        // The flats beneath the span are one block lower. The match host
        // handles falls there, so all maps can share the same world type.
        plan.retain(|&[x, _, z], _| {
            !interior(3, x, z) || (x.abs() >= 9 && x.abs() <= 21 && z.abs() <= 5)
        });
        for x in -8..=8 {
            for z in -1..=1 {
                let tile = if x == 0 {
                    "sea_lantern"
                } else if z == 0 {
                    "oak_planks"
                } else {
                    "dark_oak_log"
                };
                plan.insert([x, 64, z], tile);
            }
        }
    }
    for sign in [-1, 1] {
        let tone = if sign < 0 {
            "warped_planks"
        } else {
            "polished_granite"
        };
        let accent = if sign < 0 {
            "cyan_stained_glass"
        } else {
            "pink_wool"
        };
        for dx in -2i32..=2 {
            for z in -2i32..=2 {
                let edge = dx.abs().max(z.abs());
                let tile = match edge {
                    2 => tone,
                    1 if !bridge => "smooth_quartz",
                    _ => "gold_block",
                };
                plan.insert([sign * (16 + dx), 64, z], tile);
            }
        }
        for z in [-3, 3] {
            for y in 65..=70 {
                let material = match y {
                    65 | 69 => "polished_blackstone_bricks",
                    68 => "ochre_froglight",
                    _ => tone,
                };
                plan.insert([sign * 18, y, z], material);
            }
        }
        for z in -4..=4 {
            plan.insert([sign * 18, 70, z], tone);
            plan.insert([sign * 18, 71, z], accent);
        }
        if !bridge {
            plan.insert([sign * 16, 65, 0], "pink_wool");
        }
    }
    plan.into_iter().collect()
}

/// Build one immutable template. Invalid indices have no corresponding arena.
pub fn build(index: usize) -> Vec<(Cell, Material)> {
    let detail: fn(&mut Plan, i32, i32, i32) = match index {
        0 => citadel,
        1 => oasis,
        2 => glacier,
        3 => highlands,
        4 => zenith,
        5 => ember,
        6 => dohyo,
        7 => sakura,
        8 => reef,
        9 => eclipse,
        _ => return Vec::new(),
    };
    let mut quadrant = Plan::new();
    for x in 0..=36 {
        for z in 0..=30 {
            let d = margin(index, x, z);
            if index != 6 && d >= 0 {
                quadrant.insert([x, 64, z], paving(index, x, z, d));
            }
            detail(&mut quadrant, x, z, d);
        }
    }
    let mut blocks = Vec::with_capacity(quadrant.len() * 4);
    for ([x, y, z], material) in quadrant {
        blocks.push(([x, y, z], material));
        if x != 0 {
            blocks.push(([-x, y, z], material));
        }
        if z != 0 {
            blocks.push(([x, y, -z], material));
        }
        if x != 0 && z != 0 {
            blocks.push(([-x, y, -z], material));
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn objective_templates_keep_spawns_clear_and_separate() {
        use crate::Kit;
        let bridge: Plan = build_for(3, Kit::Bridge).into_iter().collect();
        let beds: Plan = build_for(3, Kit::BedFight).into_iter().collect();
        assert_eq!(build_for(3, Kit::BuildUhc), build(3));
        for x in -8..=8 {
            for z in -17..=17 {
                assert_eq!(bridge.contains_key(&[x, 64, z]), (-1..=1).contains(&z));
            }
        }
        for sign in [-1, 1] {
            for plan in [&beds, &bridge] {
                assert!(plan.contains_key(&[sign * 10, 64, 0]));
                assert!(!plan.contains_key(&[sign * 10, 65, 0]));
            }
            assert_eq!(beds[&[sign * 16, 65, 0]], "pink_wool");
            for x in 15..=17 {
                for z in -1..=1 {
                    assert_eq!(bridge[&[x * sign, 64, z]], "gold_block");
                    assert!(!bridge.contains_key(&[x * sign, 65, z]));
                }
            }
        }
    }
    #[test]
    fn dohyo_is_open_and_has_a_clear_drop() {
        let blocks = build(6);
        let plan: Plan = blocks.iter().copied().collect();
        assert_eq!(plan.len(), blocks.len());
        for (&[x, y, z], name) in &plan {
            assert_eq!(plan.get(&[-x, y, z]), Some(name));
            assert_eq!(plan.get(&[x, y, -z]), Some(name));
            if x * x + z * z <= 52 {
                assert!(y <= 70);
                assert!(!sumo_out([x as f64 + 0.5, 71., z as f64 + 0.5]));
            } else if x.abs().max(z.abs()) <= 10 {
                assert_eq!(y, 64);
            }
        }
        for x in -7..=7 {
            assert!(plan.contains_key(&[x, 70, 0]));
        }
        assert!(plan.contains_key(&[0, 72, -13]));
        assert!(interior(6, 9, 0));
        assert!(sumo_out([8., 70.9, 0.5]));
        assert!(sumo_out([9.1, 72., 0.5]));
        assert!(!sumo_out([7.9, 72., 0.5]));
    }
    #[test]
    fn symmetric_open_floor_with_complete_walls() {
        for index in (0..crate::MAPS.len()).filter(|&i| i != 6) {
            let blocks = build(index);
            let plan: Plan = blocks.iter().copied().collect();
            assert_eq!(plan.len(), blocks.len());
            for (&[x, y, z], name) in &plan {
                assert!(x.abs() < 48 && z.abs() < 48 && (64..320).contains(&y));
                assert_eq!(plan.get(&[-x, y, z]), Some(name));
                assert_eq!(plan.get(&[x, y, -z]), Some(name));
            }
            for x in 0..=32 {
                for z in 0..=25 {
                    let d = margin(index, x, z);
                    assert_eq!(interior(index, -x, z), d > 0);
                    if d < 0 {
                        continue;
                    }
                    let floor = plan[&[x, 64, z]];
                    assert!(!floor.contains("ice"));
                    if index == 3 && d > 0 {
                        assert!(!plan.contains_key(&[x, 67, z]));
                        let elevation =
                            |i, j| (65..=66).filter(|&y| plan.contains_key(&[i, y, j])).count();
                        assert!(elevation(x, z).abs_diff(elevation(x - 1, z)) <= 1);
                        assert!(elevation(x, z).abs_diff(elevation(x, z - 1)) <= 1);
                        continue;
                    }
                    for y in 65..=68 {
                        assert_eq!(
                            plan.contains_key(&[x, y, z]),
                            d == 0
                                || (index == 0 && x == 19 && z >= 13)
                                || (index == 0 && z == 13 && x >= 19),
                            "{index} {x} {y} {z}"
                        );
                    }
                }
            }
            for x in -12..=12 {
                for z in -4..=4 {
                    assert!(!plan.contains_key(&[x, 65, z]));
                }
            }
        }
    }
}
