//! Modern Anvil terrain interchange, deliberately separate from live world storage.
//! Only the editable volume is imported. Preserve fluid levels and chest and
//! hopper states. Other properties, block entities (including inventory
//! contents), lighting, scheduled ticks and non-terrain tags are omitted.
use crate::blocks::{state_id, state_name};
use flate2::{
    Compression,
    read::{GzDecoder, ZlibDecoder},
    write::ZlibEncoder,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, Error, ErrorKind, Read, Seek, SeekFrom, Write},
    path::Path,
};

#[path = "schematic.rs"]
mod schematic;
pub use schematic::read_schematic;
type Block = ([i32; 3], i32);
const MAX_CELLS: usize = 262_144;
const MAX_CHUNK: usize = 4 << 20;
const MAX_REGION: usize = 128 << 20;
const SECTOR: usize = 4096;
fn bad() -> Error {
    Error::new(
        ErrorKind::InvalidData,
        "invalid or unsupported Anvil terrain",
    )
}

// Keep only scalars and containers used by section palettes. Strings are
// borrowed bytes because unrelated NBT strings may use modified UTF-8.
enum Tag<'a> {
    Num(i32),
    Text(&'a [u8]),
    List(Vec<Tag<'a>>),
    Compound(BTreeMap<&'a [u8], Tag<'a>>),
    Longs(&'a [u8]),
    Bytes(&'a [u8]),
    Skip,
}
impl<'a> Tag<'a> {
    fn get(&self, key: &str) -> Option<&Self> {
        if let Self::Compound(fields) = self {
            fields.get(key.as_bytes())
        } else {
            None
        }
    }
    fn num(&self, key: &str) -> io::Result<i32> {
        match self.get(key) {
            Some(Self::Num(n)) => Ok(*n),
            _ => Err(bad()),
        }
    }
}
struct Parser<'a> {
    rest: &'a [u8],
    budget: usize,
}
impl<'a> Parser<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let (a, b) = self.rest.split_at_checked(n).ok_or_else(bad)?;
        self.rest = b;
        Ok(a)
    }
    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn int(&mut self) -> io::Result<i32> {
        Ok(i32::from_be_bytes(
            self.take(4)?.try_into().map_err(|_| bad())?,
        ))
    }
    fn count(&mut self) -> io::Result<usize> {
        self.int()?.try_into().map_err(|_| bad())
    }
    fn text(&mut self) -> io::Result<&'a [u8]> {
        let n = u16::from_be_bytes(self.take(2)?.try_into().map_err(|_| bad())?);
        self.take(usize::from(n))
    }
    fn tag(&mut self, ty: u8, depth: usize) -> io::Result<Tag<'a>> {
        if self.budget == 0 || depth > 32 {
            return Err(bad());
        }
        self.budget -= 1;
        Ok(match ty {
            1 => Tag::Num(i32::from(self.byte()? as i8)),
            3 => Tag::Num(self.int()?),
            2 => Tag::Num(i32::from(i16::from_be_bytes(
                self.take(2)?.try_into().map_err(|_| bad())?,
            ))),
            4..=6 => {
                self.take(match ty {
                    5 => 4,
                    _ => 8,
                })?;
                Tag::Skip
            }
            7 | 11 | 12 => {
                let stride = match ty {
                    7 => 1,
                    11 => 4,
                    _ => 8,
                };
                let len = self.count()?.checked_mul(stride).ok_or_else(bad)?;
                let data = self.take(len)?;
                if ty == 7 {
                    Tag::Bytes(data)
                } else if ty == 12 {
                    Tag::Longs(data)
                } else {
                    Tag::Skip
                }
            }
            8 => Tag::Text(self.text()?),
            9 => {
                let element = self.byte()?;
                let n = self.count()?;
                if n > self.budget || element > 12 || (element == 0 && n != 0) {
                    return Err(bad());
                }
                let mut list = Vec::new();
                for _ in 0..n {
                    list.push(self.tag(element, depth + 1)?)
                }
                Tag::List(list)
            }
            10 => {
                let mut fields = BTreeMap::new();
                loop {
                    let t = self.byte()?;
                    if t == 0 {
                        break;
                    }
                    let key = self.text()?;
                    if fields.insert(key, self.tag(t, depth + 1)?).is_some() {
                        return Err(bad());
                    }
                }
                Tag::Compound(fields)
            }
            _ => return Err(bad()),
        })
    }
}

// Property order within each Java 779 state range. The default chest is
// north/single/dry and the default hopper is enabled and faces down.
const HORIZONTAL: [&str; 4] = ["north", "south", "west", "east"];
const HOPPER_DIRECTIONS: [&str; 5] = ["down", "north", "south", "west", "east"];
const CHEST_TYPES: [&str; 3] = ["single", "left", "right"];
const BOOL: [&str; 2] = ["true", "false"];

fn property_index(entry: &Tag<'_>, name: &str, values: &[&str], default: i32) -> io::Result<i32> {
    let Some(properties) = entry.get("properties").or_else(|| entry.get("Properties")) else {
        return Ok(default);
    };
    if !matches!(properties, Tag::Compound(_)) {
        return Err(bad());
    }
    match properties.get(name) {
        None => Ok(default),
        Some(Tag::Text(value)) => values
            .iter()
            .position(|v| v.as_bytes() == *value)
            .map(|i| i as i32)
            .ok_or_else(bad),
        _ => Err(bad()),
    }
}

fn palette_id(entry: &Tag<'_>) -> io::Result<i32> {
    let tag = entry
        .get("id")
        .or_else(|| entry.get("Name"))
        .unwrap_or(entry);
    let Tag::Text(raw) = tag else {
        return Err(bad());
    };
    let name = std::str::from_utf8(raw).map_err(|_| bad())?;
    if name.is_empty() {
        return Err(bad());
    }
    Ok(match name.strip_prefix("minecraft:").unwrap_or(name) {
        "air" | "void_air" | "cave_air" | "short_grass" | "tall_grass" | "fern" | "vine"
        | "light" => 0,
        "oak_slab" | "stone_slab" | "cobblestone_slab" => {
            state_id(name).ok_or_else(bad)?
                + 2 * (property_index(entry, "type", &["top", "bottom", "double"], 1)? - 1)
        }
        "oak_stairs" | "cobblestone_stairs" => {
            state_id(name).ok_or_else(bad)? + 20 * property_index(entry, "facing", &HORIZONTAL, 0)?
                - 10 * property_index(entry, "half", &["bottom", "top"], 0)?
        }
        "ladder" => 7308 + 2 * property_index(entry, "facing", &HORIZONTAL, 0)?,
        "hopper" => {
            let enabled = property_index(entry, "enabled", &BOOL, 0)?;
            let facing = property_index(entry, "facing", &HOPPER_DIRECTIONS, 0)?;
            13493 + enabled * 5 + facing
        }
        "chest" => {
            let facing = property_index(entry, "facing", &HORIZONTAL, 0)?;
            let side = property_index(entry, "type", &CHEST_TYPES, 0)?;
            let wet = property_index(entry, "waterlogged", &BOOL, 1)?;
            5543 + facing * 6 + side * 2 + wet
        }
        "water" | "lava" => {
            let base = state_id(name).ok_or_else(bad)?;
            let prop = entry
                .get("properties")
                .or_else(|| entry.get("Properties"))
                .and_then(|v| v.get("level"));
            if let Some(Tag::Text(raw)) = prop {
                let level = std::str::from_utf8(raw)
                    .ok()
                    .and_then(|v| v.parse::<i32>().ok())
                    .filter(|n| (0..=15).contains(n))
                    .ok_or_else(bad)?;
                base + level
            } else {
                base
            }
        }
        _ => state_id(name).unwrap_or(1),
    })
}
fn bits(count: usize) -> usize {
    ((count - 1).ilog2() + 1).max(4) as usize
}

fn decode(raw: &[u8], slot: usize, out: &mut Vec<Block>) -> io::Result<(i32, i32)> {
    let mut p = Parser {
        rest: raw,
        budget: 131072,
    };
    if p.byte()? != 10 {
        return Err(bad());
    }
    p.text()?;
    let root = p.tag(10, 0)?;
    if !p.rest.is_empty() {
        return Err(bad());
    }
    let x = root.num("xPos")?;
    let z = root.num("zPos")?;
    if x.unsigned_abs() >= 1_875_000
        || z.unsigned_abs() >= 1_875_000
        || (x.rem_euclid(32) + 32 * z.rem_euclid(32)) as usize != slot
    {
        return Err(bad());
    }
    let Some(Tag::List(sections)) = root.get("sections") else {
        return Err(bad());
    };
    let mut seen = BTreeSet::new();
    for section in sections {
        let y = section.num("Y")?;
        if !seen.insert(y) {
            return Err(bad());
        }
        if !(4..20).contains(&y) {
            continue;
        }
        let Some(states) = section.get("block_states") else {
            continue;
        };
        let Some(Tag::List(names)) = states.get("palette") else {
            return Err(bad());
        };
        if !(1..=4096).contains(&names.len()) {
            return Err(bad());
        }
        let palette = names
            .iter()
            .map(palette_id)
            .collect::<io::Result<Vec<_>>>()?;
        if palette == [0] {
            continue;
        }
        let mut words = Vec::new();
        let width = bits(palette.len().max(2));
        let per = 64 / width;
        if palette.len() > 1 {
            let Some(Tag::Longs(data)) = states.get("data") else {
                return Err(bad());
            };
            if data.len() != 4096usize.div_ceil(per) * 8 {
                return Err(bad());
            }
            for b in data.as_chunks::<8>().0 {
                words.push(u64::from_be_bytes(*b))
            }
        }
        for i in 0..4096usize {
            let index = if words.is_empty() {
                0
            } else {
                ((words[i / per] >> ((i % per) * width)) & ((1 << width) - 1)) as usize
            };
            let id = *palette.get(index).ok_or_else(bad)?;
            if id == 0 {
                continue;
            }
            if out.len() >= MAX_CELLS {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "Anvil import exceeds 262144 blocks",
                ));
            }
            let i = i as i32;
            out.push((
                [x * 16 + i % 16, y * 16 + i / 256, z * 16 + (i / 16) % 16],
                id,
            ));
        }
    }
    Ok((x.div_euclid(32), z.div_euclid(32)))
}

fn load(mut file: impl Read + Seek) -> io::Result<Vec<Block>> {
    let len = file.seek(SeekFrom::End(0))?;
    if len < 8192 || !len.is_multiple_of(4096) {
        return Err(bad());
    }
    file.rewind()?;
    let mut table = [0; SECTOR];
    file.read_exact(&mut table)?;
    let mut ranges = BTreeSet::new();
    let mut out = vec![];
    let mut total = 0;
    let mut region = None;
    for (slot, entry) in table.as_chunks::<4>().0.iter().enumerate() {
        let loc = u32::from_be_bytes(*entry);
        if loc == 0 {
            continue;
        }
        let start = loc >> 8;
        let sectors = loc & 255;
        if start < 2
            || sectors == 0
            || u64::from(start + sectors) * 4096 > len
            || (start..start + sectors).any(|s| !ranges.insert(s))
        {
            return Err(bad());
        }
        file.seek(SeekFrom::Start(u64::from(start) * 4096))?;
        let mut b = [0; 4];
        file.read_exact(&mut b)?;
        let size = u32::from_be_bytes(b);
        if !(2..=sectors * 4096 - 4).contains(&size) {
            return Err(bad());
        }
        let mut body = vec![0; size as usize];
        file.read_exact(&mut body)?;
        let data = &body[1..];
        let reader: Box<dyn Read + '_> = match body[0] {
            1 => Box::new(GzDecoder::new(data)),
            2 => Box::new(ZlibDecoder::new(data)),
            3 => Box::new(data),
            _ => {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "unsupported Anvil compression or external chunk",
                ));
            }
        };
        let mut raw = vec![];
        reader.take((MAX_CHUNK + 1) as u64).read_to_end(&mut raw)?;
        total += raw.len();
        if raw.len() > MAX_CHUNK || total > MAX_REGION {
            return Err(bad());
        }
        let coords = decode(&raw, slot, &mut out)?;
        if region.replace(coords).is_some_and(|r| r != coords) {
            return Err(bad());
        }
    }
    Ok(out)
}
pub fn read_region(path: &Path) -> io::Result<Vec<Block>> {
    load(File::open(path)?)
}

fn text(b: &mut Vec<u8>, name: &str) {
    b.extend((name.len() as u16).to_be_bytes());
    b.extend(name.as_bytes());
}
fn tag(b: &mut Vec<u8>, kind: u8, name: &str) {
    b.push(kind);
    text(b, name)
}
fn list(b: &mut Vec<u8>, name: &str, element: u8, count: usize) {
    tag(b, 9, name);
    b.push(element);
    b.extend((count as i32).to_be_bytes());
}
fn properties(b: &mut Vec<u8>, entries: &[(&str, &str)]) {
    tag(b, 10, "properties");
    for (name, value) in entries {
        tag(b, 8, name);
        text(b, value);
    }
    b.push(0);
}
fn section(b: &mut Vec<u8>, y: i32, states: &[i32]) -> io::Result<()> {
    tag(b, 1, "Y");
    b.push(y as u8);
    tag(b, 10, "biomes");
    list(b, "palette", 8, 1);
    text(b, "minecraft:plains");
    b.push(0);
    tag(b, 10, "block_states");
    let mut palette = BTreeMap::new();
    for &state in states {
        palette.insert(state, 0u64);
    }
    list(b, "palette", 10, palette.len());
    for (i, (&state, index)) in palette.iter_mut().enumerate() {
        *index = i as u64;
        tag(b, 8, "id");
        text(
            b,
            match state {
                0 => "minecraft:air",
                1 => "minecraft:stone",
                _ => state_name(state).ok_or_else(bad)?,
            },
        );
        match state {
            89..=120 => properties(b, &[("level", &((state - 89) % 16).to_string())]),
            13493..=13502 => {
                let i = (state - 13493) as usize;
                properties(
                    b,
                    &[
                        ("enabled", BOOL[i / 5]),
                        ("facing", HOPPER_DIRECTIONS[i % 5]),
                    ],
                );
            }
            16003 | 16005 | 16007 | 16075 | 16077 | 16079 | 16099 | 16101 | 16103 => {
                let base = state_id(state_name(state).ok_or_else(bad)?).ok_or_else(bad)?;
                properties(
                    b,
                    &[
                        (
                            "type",
                            ["top", "bottom", "double"][((state - base + 2) / 2) as usize],
                        ),
                        ("waterlogged", "false"),
                    ],
                )
            }
            5464..=5534 | 7336..=7406 => {
                let base = state_id(state_name(state).ok_or_else(bad)?).ok_or_else(bad)?;
                let n = (state - base + 10) as usize;
                properties(
                    b,
                    &[
                        ("facing", HORIZONTAL[n / 20]),
                        (
                            "half",
                            if n.is_multiple_of(20) {
                                "top"
                            } else {
                                "bottom"
                            },
                        ),
                        ("shape", "straight"),
                        ("waterlogged", "false"),
                    ],
                )
            }
            7308 | 7310 | 7312 | 7314 => properties(
                b,
                &[
                    ("facing", HORIZONTAL[((state - 7308) / 2) as usize]),
                    ("waterlogged", "false"),
                ],
            ),
            5543..=5566 => {
                let i = (state - 5543) as usize;
                properties(
                    b,
                    &[
                        ("facing", HORIZONTAL[i / 6]),
                        ("type", CHEST_TYPES[i / 2 % 3]),
                        ("waterlogged", BOOL[i % 2]),
                    ],
                );
            }
            _ => {}
        }
        b.push(0);
    }
    if palette.len() > 1 {
        let width = bits(palette.len());
        let per = 64 / width;
        tag(b, 12, "data");
        b.extend((states.len().div_ceil(per) as i32).to_be_bytes());
        for group in states.chunks(per) {
            let mut word = 0u64;
            for (i, state) in group.iter().enumerate() {
                word |= palette[state] << (width * i)
            }
            b.extend(word.to_be_bytes());
        }
    }
    b.extend([0, 0]);
    Ok(())
}
fn encode(x: i32, z: i32, cells: &[Block]) -> io::Result<Vec<u8>> {
    let mut b = vec![10, 0, 0];
    for (name, value) in [
        ("DataVersion", 5141),
        ("xPos", x),
        ("zPos", z),
        ("yPos", -4),
    ] {
        tag(&mut b, 3, name);
        b.extend(value.to_be_bytes());
    }
    tag(&mut b, 8, "status");
    text(&mut b, "minecraft:full");
    list(&mut b, "sections", 10, 24);
    for y in -4..20 {
        if y < 4 || !cells.iter().any(|([_, by, _], _)| by / 16 == y) {
            section(&mut b, y, &[i32::from(y < 4)])?;
            continue;
        }
        let mut states = [0; 4096];
        for &([bx, by, bz], state) in cells {
            if by / 16 == y {
                states[((bx & 15) + 16 * (bz & 15) + 256 * (by & 15)) as usize] = state;
            }
        }
        section(&mut b, y, &states)?;
    }
    b.push(0);
    let mut compressed = ZlibEncoder::new(vec![], Compression::fast());
    compressed.write_all(&b)?;
    compressed.finish()
}
fn region_bytes(rx: i32, rz: i32, cells: &[Block]) -> io::Result<Vec<u8>> {
    if cells.len() > MAX_CELLS {
        return Err(bad());
    }
    let mut groups = BTreeMap::new();
    for &([x, y, z], id) in cells {
        if x.div_euclid(512) != rx || z.div_euclid(512) != rz {
            continue;
        }
        if !(64..320).contains(&y)
            || x.unsigned_abs() >= 30_000_000
            || z.unsigned_abs() >= 30_000_000
        {
            return Err(bad());
        }
        groups
            .entry((x.div_euclid(16), z.div_euclid(16)))
            .or_insert_with(Vec::new)
            .push(([x, y, z], id));
    }
    let mut bytes = vec![0; 8192];
    for ((x, z), group) in groups {
        let chunk = encode(x, z, &group)?;
        let slot = 4 * ((x & 31) + 32 * (z & 31)) as usize;
        let sectors = (chunk.len() + 5).div_ceil(SECTOR);
        if sectors > 255 {
            return Err(bad());
        }
        let start = bytes.len() / SECTOR;
        let loc = ((start << 8) | sectors) as u32;
        bytes[slot..slot + 4].copy_from_slice(&loc.to_be_bytes());
        bytes.extend(((chunk.len() + 1) as u32).to_be_bytes());
        bytes.push(2);
        bytes.extend(chunk);
        bytes.resize((start + sectors) * SECTOR, 0);
    }
    Ok(bytes)
}
/// Terrain-only export. Never overwrite an existing region or original save.
pub fn write_region(path: &Path, rx: i32, rz: i32, cells: &[Block]) -> io::Result<()> {
    let bytes = region_bytes(rx, rz, cells)?;
    let mut f = File::create_new(path)?;
    f.write_all(&bytes)?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn round_trip_every_chest_and_hopper_state() {
        let expected: Vec<Block> = (5543..=5566)
            .chain(13493..=13502)
            .enumerate()
            .map(|(i, state)| ([(i % 16) as i32, 65, (i / 16) as i32], state))
            .collect();
        let actual = load(Cursor::new(region_bytes(0, 0, &expected).unwrap())).unwrap();
        assert_eq!(actual, expected);
    }
    #[test]
    fn classic_and_current_palette_properties() {
        for (name, props) in [("Name", "Properties"), ("id", "properties")] {
            let entry = |id: &'static [u8], facing: &'static [u8]| {
                Tag::Compound(BTreeMap::from([
                    (name.as_bytes(), Tag::Text(id)),
                    (
                        props.as_bytes(),
                        Tag::Compound(BTreeMap::from([
                            ("facing".as_bytes(), Tag::Text(facing)),
                            ("enabled".as_bytes(), Tag::Text(b"false")),
                            ("type".as_bytes(), Tag::Text(b"left")),
                        ])),
                    ),
                ]))
            };
            assert_eq!(
                palette_id(&entry(b"minecraft:hopper", b"west")).unwrap(),
                13501
            );
            assert_eq!(
                palette_id(&entry(b"minecraft:chest", b"south")).unwrap(),
                5552
            );
            assert!(palette_id(&entry(b"minecraft:hopper", b"up")).is_err());
            assert!(palette_id(&entry(b"minecraft:chest", b"down")).is_err());
        }
        assert_eq!(palette_id(&Tag::Text(b"minecraft:hopper")).unwrap(), 13493);
        assert_eq!(palette_id(&Tag::Text(b"minecraft:chest")).unwrap(), 5544);
    }
    #[test]
    fn region_round_trip_negative_coords_and_section_edges() {
        let mut blocks = vec![
            ([-1, 64, -1], 1),
            ([-2, 64, -1], 95),
            ([-2, 65, -1], 16003),
            ([-2, 66, -1], 16079),
            ([-2, 67, -1], 16101),
            ([-2, 68, -1], 5464),
            ([-2, 69, -1], 7406),
            ([-2, 70, -1], 7312),
            ([-3, 64, -1], 113),
            ([-512, 319, -512], 1),
            ([-16, 79, -16], 1),
            ([-32, 80, -31], 1),
        ];
        let mut actual = load(Cursor::new(region_bytes(-1, -1, &blocks).unwrap())).unwrap();
        actual.sort();
        blocks.sort();
        assert_eq!(actual, blocks);
    }
    #[test]
    fn malformed_region_and_bounded_nbt() {
        let mut b = region_bytes(0, 0, &[([0, 64, 0], 1)]).unwrap();
        b[8192..8196].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(load(Cursor::new(b)).is_err());
        assert!(decode(&[10, 0, 0, 9, 0, 0, 10, 127, 255, 255, 255], 0, &mut vec![]).is_err());
        let mut nested = vec![10, 0, 0];
        for i in 0..40 {
            nested.extend([10, 0, 1, i])
        }
        assert!(decode(&nested, 0, &mut vec![]).is_err());
    }
    #[test]
    fn palette_versions() {
        for name in ["Name", "id"] {
            let entry = Tag::Compound(BTreeMap::from([(
                name.as_bytes(),
                Tag::Text(b"minecraft:stone"),
            )]));
            assert_eq!(palette_id(&entry).unwrap(), 1);
        }
        assert_eq!(bits(16), 4);
        assert_eq!(bits(17), 5);
    }
}
