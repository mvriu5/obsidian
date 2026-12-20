//! The Astral Court. Coordinates are relative to the plaza paving at y=91.
use std::collections::BTreeMap;
type Cell = [i32; 3];
type Mat = &'static str;
type Plan = BTreeMap<Cell, Mat>;
pub const SPAWN: [f64; 3] = [0.5, 92., -17.5];
const IV: Mat = "smooth_quartz";
const RIB: Mat = "quartz_pillar";
const SUN: Mat = "gold_block";
const LIGHT: Mat = "sea_lantern";
const SLATE: Mat = "deepslate_tiles";
const DARK: Mat = "polished_blackstone_bricks";
const TILE: Mat = "dark_prismarine";
const AQUA: Mat = "oxidized_copper";
const BLUE: Mat = "warped_planks";
const GEM: Mat = "amethyst_block";
const VIOLET: Mat = "purple_stained_glass";
const SKY: Mat = "cyan_stained_glass";
const LAMP: Mat = "ochre_froglight";
const ROCK: Mat = "stone_bricks";
const BARK: Mat = "dark_oak_log";
const PINK: Mat = "cherry_leaves";
const GREEN: Mat = "moss_block";
const GRASS: Mat = "grass_block";
const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn noise(x: i32, z: i32) -> i32 {
    let mut h = (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x85ebca77);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    ((h ^ (h >> 15)) % 997) as i32
}
fn oct(x: i32, z: i32) -> i32 {
    x.abs().max(z.abs()) + x.abs().min(z.abs()) * 2 / 5
}
fn post(p: &mut Plan, x: i32, z: i32, lo: i32, hi: i32, m: Mat) {
    for y in lo..=hi {
        p.insert([x, y, z], m);
    }
}
fn island(p: &mut Plan, cx: i32, cz: i32, level: i32, r: i32) {
    for x in -r..=r {
        for z in -r..=r {
            let d = oct(x, z);
            if d > r {
                continue;
            }
            let u = x + cx;
            let v = z + cz;
            let n = noise(u, v);
            let depth = (2 + (r - d) * 2 / 3 + n % 4).min(26 + level);
            for j in 0..=depth {
                let m = match j {
                    0 => {
                        if d == r {
                            IV
                        } else {
                            GRASS
                        }
                    }
                    1 => SLATE,
                    2 if d % 3 == 0 => SUN,
                    3..=4 => ROCK,
                    _ if n % 17 == 0 => TILE,
                    _ if n % 4 == 0 => DARK,
                    _ => SLATE,
                };
                // Keep large islands hollow, with a continuous exterior shell.
                if j < 5 || j + 5 >= depth || d >= r - 2 {
                    p.insert([u, level - j, v], m);
                }
            }
            if n % 19 == 0 && d > r - 3 {
                post(p, u, v, (level - depth - 4).max(-27), level - depth, GREEN)
            }
        }
    }
}

fn lantern(p: &mut Plan, x: i32, y: i32, z: i32) {
    post(p, x, z, y, y + 1, DARK);
    post(p, x, z, y + 2, y + 3, "oak_fence");
    p.insert([x, y + 4, z], SUN);
    p.insert([x, y + 5, z], LAMP);
    p.insert([x, y + 6, z], TILE);
}

fn tree(p: &mut Plan, cx: i32, cz: i32, y: i32, h: i32) {
    for i in 0..h {
        let x = cx + i / 5;
        post(p, x, cz, y + i, y + i + 1, BARK);
        if i < h / 2 {
            post(p, x, cz + 1, y + i, y + i, BARK);
        }
    }
    for (dx, dz, dy, r) in [
        (-4, 1, -1, 4),
        (1, 4, 0, 4),
        (5, 1, 1, 4),
        (-2, -3, 1, 4),
        (3, -3, -1, 3),
        (1, 0, 3, 5),
    ] {
        let (x, z, top) = (cx + dx, cz + dz, y + h + dy);
        for j in 0..=6 {
            let u = cx + 1 + (dx - 1) * j / 6;
            let v = cz + dz * j / 6;
            post(
                p,
                u,
                v,
                y + h - 5 + (dy + 4) * j / 6,
                y + h - 3 + (dy + 4) * j / 6,
                BARK,
            );
        }
        for a in -r..=r {
            for b in -r..=r {
                let n = noise(x + a, z + b);
                let d = a * a + b * b;
                if d > r * r + n % 5 - 2 {
                    continue;
                }
                let up = (r * r - d + 3).max(0) / 7;
                for k in -1..=up {
                    let m = if (n + k) % 9 == 0 {
                        "pink_wool"
                    } else if n % 8 == 1 && k < 0 {
                        "magenta_wool"
                    } else {
                        PINK
                    };
                    p.insert([x + a, top + k, z + b], m);
                }
                if n % 10 == 0 && d >= r * r / 2 {
                    post(p, x + a, z + b, top - 2 - n % 4, top - 2, PINK)
                }
                if n % 37 == 0 {
                    p.insert([x + a, top - 2, z + b], LAMP);
                }
            }
        }
    }
}
fn roof(p: &mut Plan, cx: i32, cz: i32, base: i32, r: i32) {
    // Upturned eaves, brass corners, patterned ridges and a stepped spire.
    for j in 0..=r {
        let w = r - j;
        for x in -w..=w {
            for z in -w..=w {
                let d = x.abs().max(z.abs());
                let corner = x.abs().min(z.abs());
                let lift = i32::from(corner + 1 >= r) + i32::from(corner == r);
                let y = base + j + lift;
                if d == w || j == 0 {
                    let m = if corner == w {
                        SUN
                    } else if j == 0 {
                        TILE
                    } else if x == 0 || z == 0 {
                        AQUA
                    } else if j % 3 == 1 {
                        BLUE
                    } else {
                        TILE
                    };
                    post(p, cx + x, cz + z, y - 1, y, m);
                    if j == 0 && d == w {
                        p.insert(
                            [cx + x, y - 2, cz + z],
                            if corner % 4 == 0 { SUN } else { DARK },
                        );
                    }
                }
            }
        }
    }
    let y = base + r;
    post(p, cx, cz, y, y + 4, SUN);
    p.insert([cx, y + 2, cz], LAMP);
    p.insert([cx, y + 5, cz], GEM);
}

fn tower(p: &mut Plan, cx: i32, cz: i32, base: i32, h: i32, r: i32) {
    for x in -r..=r {
        for z in -r..=r {
            let d = oct(x, z);
            if d > r {
                continue;
            }
            for j in 0..h {
                let u = x.abs().min(z.abs());
                let floor = j % 10;
                let m = if j < 2 {
                    DARK
                } else if j == 2 || j == h - 2 {
                    SUN
                } else if floor == 0 || floor == 9 {
                    IV
                } else if x == 0 || z == 0 {
                    if floor == 4 && j > 10 { LAMP } else { SKY }
                } else if u == 1 || x.abs() == z.abs() {
                    RIB
                } else if d == r {
                    IV
                } else {
                    SLATE
                };
                if d >= r - 1 || floor == 0 || j == h - 1 {
                    p.insert([cx + x, base + j, cz + z], m);
                }
            }
        }
    }
    for j in (10..h - 3).step_by(10) {
        for x in -r - 1..=r + 1 {
            for z in -r - 1..=r + 1 {
                if oct(x, z) == r + 1 {
                    p.insert([cx + x, base + j, cz + z], TILE);
                    p.insert(
                        [cx + x, base + j - 1, cz + z],
                        if x == 0 || z == 0 { SUN } else { DARK },
                    );
                }
            }
        }
    }
    for (a, b) in DIRECTIONS {
        let x = cx + a * r;
        let z = cz + b * r;
        for off in [-2, 2] {
            let u = x + b * off;
            let v = z + a * off;
            post(p, u, v, base + 1, base + h - 3, RIB);
            for y in [2, h - 4] {
                p.insert([u, base + y, v], SUN);
            }
        }
    }
    roof(p, cx, cz, base + h, r + 2);
    if h >= 26 {
        tower(p, cx, cz, base + h + r - 1, 10, r - 2);
    }
}

fn boulevard(p: &mut Plan) {
    for x in -34i32..=34 {
        for z in -34i32..=34 {
            let d = oct(x, z);
            if d > 34 {
                continue;
            }
            let (a, b) = (x.abs(), z.abs());
            let path = a.min(b);
            let n = noise(x, z);
            let m = if d <= 12 {
                let radius = ((a * a + b * b) as f64).sqrt();
                let axis = path == 0 || a == b;
                if d <= 1 {
                    GEM
                } else if d == 12 || d == 9 || d == 4 && axis {
                    SUN
                } else if axis && d < 9 {
                    IV
                } else if radius < 8.5
                    && (path * 3 + a.max(b) <= 9 || (a - b).abs() * 3 + a.max(b) <= 7)
                {
                    AQUA
                } else if d <= 9 || d == 11 {
                    SLATE
                } else {
                    TILE
                }
            } else if path <= 6 {
                match path {
                    6 => DARK,
                    5 => {
                        if (a + b) % 5 == 0 {
                            LIGHT
                        } else {
                            SUN
                        }
                    }
                    4 => TILE,
                    0 if (a + b) % 4 == 0 => AQUA,
                    _ if n % 8 == 0 => "calcite",
                    _ => IV,
                }
            } else if d >= 33 {
                SLATE
            } else if n % 5 == 1 {
                GREEN
            } else {
                GRASS
            };
            p.insert([x, 0, z], m);
            if d == 34 && path > 6 {
                post(p, x, z, 1, if (a + b) % 4 == 0 { 2 } else { 1 }, IV);
            }
            if path == 7 && (14..=31).contains(&d) {
                p.insert([x, 1, z], IV);
            }
            if path >= 8 && (13..=32).contains(&d) && n % 5 == 0 {
                let h = 1 + n % 3;
                post(
                    p,
                    x,
                    z,
                    1,
                    h,
                    if n % 4 == 0 {
                        "flowering_azalea_leaves"
                    } else {
                        "oak_leaves"
                    },
                );
            }
        }
    }
    for s in [-1, 1] {
        for t in [-1, 1] {
            for i in [13, 20, 28] {
                lantern(p, s * 6, 1, t * i);
                lantern(p, s * i, 1, t * 6);
            }
            tree(p, s * 17, t * 14, 1, 9);
            tree(p, s * 11, t * 25, 1, 7);
            tower(p, s * 23, t * 20, 1, 20, 4);
        }
    }
    // Floating processional bridges and curved balustrades.
    for (a, b) in DIRECTIONS {
        for i in 32..=52 {
            for j in -5i32..=5 {
                let x = a * i + b * j;
                let z = b * i + a * j;
                post(p, x, z, -2, 0, if j.abs() == 5 { DARK } else { IV });
                if j.abs() == 4 {
                    p.insert([x, 0, z], SUN);
                }
                if j.abs() == 5 {
                    post(p, x, z, 1, 1, IV);
                    if i % 5 == 0 {
                        lantern(p, x, 1, z);
                    }
                }
                if j.abs() == 5 && i < 50 {
                    post(p, x, z, -3 - ((i - 41).abs() / 2), -3, TILE);
                }
            }
        }
    }
}

fn portal(p: &mut Plan) {
    // Double-sided astronomical instrument framing a floating amethyst.
    for i in -13i32..=13 {
        for j in -13i32..=13 {
            let sq = i * i + j * j;
            let m = match sq {
                137..=163 => SLATE,
                119..=136 => SUN,
                100..=118 => IV,
                78..=86 => AQUA,
                _ => continue,
            };
            for z in 20..=22 {
                p.insert([i, 15 + j, z], m);
            }
            if (i == 0 || j == 0 || i.abs() == j.abs()) && sq > 96 {
                post(p, i, 19, 15 + j, 15 + j, if sq < 130 { LIGHT } else { SUN });
            }
        }
    }
    for side in [-1, 1] {
        for i in 0..=7 {
            let x = side * (11 - i);
            post(p, x, 21, 1, 10 - i, DARK);
            post(p, x, 20, 1, 9 - i, if i % 3 == 0 { SUN } else { IV });
        }
        for x in [9, 13] {
            post(p, x * side, 21, 1, 15, RIB);
            post(p, x * side, 21, 15, 17, SUN);
        }
    }
    for y in -7i32..=7 {
        let r = (7 - y.abs()) * 3 / 5;
        for x in -r..=r {
            for z in -r..=r {
                if x.abs() + z.abs() <= r {
                    let m = if x == 0 && z <= 0 {
                        "pearlescent_froglight"
                    } else if x <= 0 && z <= 0 {
                        GEM
                    } else if z < 0 {
                        "purpur_block"
                    } else {
                        VIOLET
                    };
                    p.insert([x, 15 + y, 20 + z], m);
                }
            }
        }
    }
    for y in 1..=4 {
        for x in -5..=5 {
            for z in -5..=5 {
                if oct(x, z) <= 6 - y {
                    p.insert(
                        [x, y, z + 20],
                        if y == 3 {
                            SUN
                        } else if y == 4 {
                            SKY
                        } else {
                            SLATE
                        },
                    );
                }
            }
        }
    }
}

pub fn build() -> Vec<(Cell, Mat)> {
    let mut p = Plan::new();
    island(&mut p, 0, 0, 0, 34);
    for (a, b) in DIRECTIONS {
        island(&mut p, 54 * a, 54 * b, 0, 11);
        tower(&mut p, 58 * a, 58 * b, 1, 20, 4);
        for s in [-1, 1] {
            tree(&mut p, 54 * a + 7 * b * s, 54 * b + 7 * a * s, 1, 6);
        }
    }
    boulevard(&mut p);
    for a in [-1, 1] {
        for b in [-1, 1] {
            let (x, z) = (a * 42, b * 40);
            island(&mut p, x, z, 4, 13);
            tower(&mut p, x, z, 5, 30, 6);
            for (u, v) in [(x - 8 * a, z), (x, z - 8 * b)] {
                tower(&mut p, u, v, 5, 16, 3);
            }
            for i in 0..3 {
                let (u, v) = (a * (31 + i * 11), b * (50 - i * 15));
                island(&mut p, u, v, 9 + 4 * i, 4);
                tree(&mut p, u, v, 10 + 4 * i, 5);
            }
        }
    }
    for s in [-1, 1] {
        tower(&mut p, 17 * s, 28, 1, 30, 5);
        for x in [15, 16, 17] {
            post(&mut p, x * s, 31, -26, 0, "light_blue_stained_glass");
        }
    }
    portal(&mut p);
    p.into_iter()
        .map(|([x, y, z], m)| ([x, y + 91, z], m))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walkable_plaza_and_bridges() {
        let cells = build();
        assert!(cells.len() < 262144);
        let p: Plan = cells.into_iter().collect();
        assert!(
            p.keys()
                .all(|[x, y, z]| (64..320).contains(y) && x.abs() < 80 && z.abs() < 80)
        );
        for (a, b) in DIRECTIONS {
            for i in 0..=50 {
                if b == 1 && i >= 14 {
                    break;
                }
                let (x, z) = (a * i, b * i);
                assert!(p.contains_key(&[x, 91, z]));
                for y in 92..=93 {
                    assert!(!p.contains_key(&[x, y, z]), "{x} {y} {z}");
                }
            }
        }
    }
}
