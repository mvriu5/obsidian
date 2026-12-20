//! From the repository root, compile this example with rustc --edition 2024
//! and run the resulting binary to regenerate docs/images/practice.svg.
#[path = "../src/maps.rs"]
mod maps;

use std::{collections::BTreeMap, fmt::Write};

fn palette(material: &str) -> u32 {
    match material {
        "stone_bricks" => 0x7d7797,
        "polished_andesite" => 0xacaac1,
        "polished_diorite" => 0xdeddec,
        "copper_block" => 0xec8558,
        "oak_wood" | "oak_fence" | "oak_log" => 0x925434,
        "oak_leaves" => 0x3bb484,
        "nether_bricks" => 0x4b345e,
        "cobblestone" => 0x605878,
        "sandstone" => 0xffd791,
        "end_stone_bricks" => 0xffeca7,
        "polished_granite" => 0xcf795c,
        "lapis_block" => 0x2862ce,
        "snow_block" => 0xe7fbff,
        "packed_ice" => 0x7dc7ff,
        "blue_ice" => 0x3a80ea,
        "amethyst_block" => 0xac80ec,
        "glass" => 0xaaf6ff,
        "glowstone" => 0xfff099,
        "gold_block" => 0xffb835,
        "quartz_block" => 0xfffcf4,
        _ => panic!("missing material {material}"),
    }
}

fn shade(color: u32, light: i32) -> u32 {
    let c = |shift: u32| (((color >> shift) & 255) as i32 * light / 100).min(255) as u32;
    (c(16) << 16) | (c(8) << 8) | c(0)
}

fn render(svg: &mut String, index: usize) {
    // At an isometric angle every visible face splits into two triangles
    // on the same lattice. Keep the nearest cube for each triangle.
    let mut surface = BTreeMap::new();
    for ([x, y, z], material) in maps::build(index) {
        let y = y - 64;
        let u = x - z;
        let v = x + z - 2 * y;
        let depth = x + y + z;
        let color = palette(material);
        let grain = (13 * x + 7 * z + 3 * y).rem_euclid(9) - 4;
        // A triangle is identified by its vertical base and tip direction.
        for (dx, dy, tip, light) in [
            (0, -1, -1, 100),
            (0, -1, 1, 100),
            (-1, 0, 1, 64),
            (0, 1, -1, 64),
            (1, 0, -1, 81),
            (0, 1, 1, 81),
        ] {
            let slot = surface
                .entry((u + dx, v + dy, tip))
                .or_insert((i32::MIN, 0));
            if slot.0 < depth {
                *slot = (depth, shade(color, light + grain));
            }
        }
    }
    let mut paths = BTreeMap::<u32, String>::new();
    let top = surface.keys().map(|(_, v, _)| *v).min().unwrap() - 1;
    let bottom = surface.keys().map(|(_, v, _)| *v).max().unwrap() + 1;
    let width = surface.keys().map(|(u, _, _)| u.abs()).max().unwrap() + 1;
    let scale = (174.0 / f64::from(width)).min(224.0 * 1.732 / f64::from(bottom - top));
    for ((u, v, tip), (_, color)) in surface {
        write!(
            paths.entry(color).or_default(),
            "M{} {}v2l{} -1z",
            u,
            v - 1,
            tip
        )
        .unwrap();
    }
    let sy = scale / 1.732;
    let cy = 132.0 - sy * f64::from(top + bottom) * 0.5;
    write!(svg,r#"<g transform="translate(0 {cy:.2}) scale({scale:.3} {sy:.3})" stroke-width=".12" stroke-linejoin="round">"#).unwrap();
    for (color, path) in paths {
        writeln!(
            svg,
            r##"<path fill="#{color:06x}" stroke="#{color:06x}" d="{path}"/>"##
        )
        .unwrap();
    }
    svg.push_str("</g>");
}

fn main() {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="312" viewBox="0 0 1200 312" role="img" aria-labelledby="title description">
<title id="title">Obsidian practice arenas</title>
<desc id="description">Isometric views of Citadel's fortified courtyard, the golden domes and palms of Oasis, and the crystal peaks of Glacier.</desc>
<defs><pattern id="dots" width="13" height="13" patternUnits="userSpaceOnUse"><circle cx="4" cy="4" r="1.3" fill="#141625" opacity=".14"/></pattern></defs>
<g font-family="Arial, Helvetica, sans-serif" fill="#141625">"##,
    );
    for (i, (title, bg)) in [
        ("Citadel", "#c5afff"),
        ("Oasis", "#ffdba7"),
        ("Glacier", "#a0f4e3"),
    ]
    .iter()
    .enumerate()
    {
        let x = 200 + 400 * i;
        let n = i + 1;
        write!(
            svg,
            r##"<g transform="translate({x} 0)">
<rect x="-194" y="4" width="388" height="304" rx="23"/>
<rect x="-191" y="7" width="382" height="244" rx="20" fill="{bg}"/>
<rect x="-191" y="7" width="382" height="244" rx="20" fill="url(#dots)"/>
<ellipse cy="181" rx="129" ry="39" opacity=".13"/>
<text x="-166" y="287" fill="{bg}" font-size="18" font-weight="bold" letter-spacing="2">0{n}</text>
<text x="-119" y="288" fill="#fffdf3" font-size="26" font-weight="bold">{title}</text>"##
        )
        .unwrap();
        render(&mut svg, i);
        svg.push_str("</g>");
    }
    svg.push_str("</g></svg>\n");
    std::fs::write("docs/images/practice.svg", svg).unwrap();
}
