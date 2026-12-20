//! Coordinates are relative to the centre block. All three playing surfaces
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
        _ => (23, 14, 32),
    };
    (length - x).min(width - z).min(diagonal - x - z)
}

pub fn interior(index: usize, x: i32, z: i32) -> bool {
    index < 3
        && x.unsigned_abs() < 32
        && z.unsigned_abs() < 32
        && margin(index, x.abs(), z.abs()) > 0
}

fn paving(index: usize, x: i32, z: i32, edge: i32) -> Material {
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
        _ => (
            "snow_block",
            "polished_diorite",
            "amethyst_block",
            "quartz_block",
        ),
    };
    // Both spawn diamonds point towards the central star.
    let pad = (x - 10).abs() + z;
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
        _ => tile,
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

/// Build one immutable template. Invalid indices have no corresponding arena.
pub fn build(index: usize) -> Vec<(Cell, Material)> {
    let Some(detail) = ([citadel, oasis, glacier] as [fn(&mut Plan, i32, i32, i32); 3])
        .get(index)
        .copied()
    else {
        return Vec::new();
    };
    let mut quadrant = Plan::new();
    for x in 0..=30 {
        for z in 0..=24 {
            let d = margin(index, x, z);
            if d >= 0 {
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
    fn symmetric_open_floor_with_complete_walls() {
        for index in 0..3 {
            let blocks = build(index);
            let plan: Plan = blocks.iter().copied().collect();
            assert_eq!(plan.len(), blocks.len());
            for (&[x, y, z], name) in &plan {
                assert!(x.abs() < 48 && z.abs() < 48 && (64..320).contains(&y));
                assert_eq!(plan.get(&[-x, y, z]), Some(name));
                assert_eq!(plan.get(&[x, y, -z]), Some(name));
            }
            for x in 0..=23 {
                for z in 0..=16 {
                    let d = margin(index, x, z);
                    if d < 0 {
                        continue;
                    }
                    let floor = plan[&[x, 64, z]];
                    assert!(!floor.contains("ice"));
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
                for z in -2..=2 {
                    assert!(!plan.contains_key(&[x, 65, z]));
                }
            }
        }
    }
}
