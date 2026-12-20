//! Offline geometry export for render-maps.mjs. Does not launch Obsidian.
//! Build with cargo build -p obsidian-practice, then pass
//! --extern obsidian_practice=target/debug/libobsidian_practice.rlib to rustc.
use obsidian_practice::{MAPS, lobby, maps};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for i in 0..=MAPS.len() {
        let data = if i == 0 {
            lobby::build()
        } else {
            maps::build(i - 1)
        };
        let base = match i {
            0 => lobby::SPAWN[1] as i32,
            7 => 71,
            _ => 65,
        };
        for ([x, y, z], mat) in data {
            writeln!(out, "{i} {x} {} {z} {mat}", y - base)?;
        }
    }
    Ok(())
}
