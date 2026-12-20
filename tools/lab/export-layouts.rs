//! Offline geometry export for render-maps.mjs. Does not launch Obsidian.
#[path = "../../plugins/practice/src/lobby.rs"]
mod lobby;
#[path = "../../plugins/practice/src/maps.rs"]
mod maps;
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for i in 0..7 {
        let data = if i == 0 {
            lobby::build()
        } else {
            maps::build(i - 1)
        };
        let base = if i == 0 { lobby::SPAWN[1] as i32 } else { 65 };
        for ([x, y, z], mat) in data {
            writeln!(out, "{i} {x} {} {z} {mat}", y - base)?;
        }
    }
    Ok(())
}
