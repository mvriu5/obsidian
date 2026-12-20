//! Sponge/WorldEdit .schem v2/v3. The caller supplies the minimum corner.
//! Air is skipped so an overlay never carves a hole in the destination.
use super::*;

pub fn read_schematic(path: &Path, origin: [i32; 3]) -> io::Result<Vec<Block>> {
    const MAX: usize = 16 << 20;
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX as u64 {
        return Err(bad());
    }
    let mut bytes = Vec::new();
    file.take(MAX as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut raw = Vec::new();
        GzDecoder::new(bytes.as_slice())
            .take(MAX as u64 + 1)
            .read_to_end(&mut raw)?;
        bytes = raw;
    }
    if bytes.len() > MAX {
        return Err(bad());
    }
    decode_schematic(&bytes, origin)
}

fn state(raw: &[u8]) -> io::Result<i32> {
    let entry = std::str::from_utf8(raw).map_err(|_| bad())?;
    let mut props = BTreeMap::new();
    let name = if let Some((name, rest)) = entry.split_once('[') {
        for pair in rest.strip_suffix(']').ok_or_else(bad)?.split(',') {
            let (k, v) = pair.split_once('=').ok_or_else(bad)?;
            if props
                .insert(k.as_bytes(), Tag::Text(v.as_bytes()))
                .is_some()
            {
                return Err(bad());
            }
        }
        name
    } else {
        entry
    };
    if state_id(name).is_none()
        && !matches!(
            name.strip_prefix("minecraft:").unwrap_or(name),
            "cave_air" | "void_air" | "short_grass" | "tall_grass" | "vine" | "light" | "fern"
        )
    {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("Unsupported schematic block {name}"),
        ));
    }
    palette_id(&Tag::Compound(BTreeMap::from([
        ("Name".as_bytes(), Tag::Text(name.as_bytes())),
        ("Properties".as_bytes(), Tag::Compound(props)),
    ])))
}

fn decode_schematic(bytes: &[u8], origin: [i32; 3]) -> io::Result<Vec<Block>> {
    let mut parser = Parser {
        rest: bytes,
        budget: 131072,
    };
    if parser.byte()? != 10 {
        return Err(bad());
    }
    parser.text()?;
    let root = parser.tag(10, 0)?;
    if !parser.rest.is_empty() {
        return Err(bad());
    }
    let schem = root.get("Schematic").unwrap_or(&root);
    let (blocks, data_key) = match schem.num("Version")? {
        2 => (schem, "BlockData"),
        3 => (schem.get("Blocks").ok_or_else(bad)?, "Data"),
        _ => return Err(bad()),
    };
    let [width, height, length] = [
        schem.num("Width")?,
        schem.num("Height")?,
        schem.num("Length")?,
    ];
    if width <= 0 || height <= 0 || length <= 0 {
        return Err(bad());
    }
    let n = width
        .checked_mul(height)
        .and_then(|v| v.checked_mul(length))
        .filter(|&v| v <= 2_097_152)
        .ok_or_else(bad)?;
    let Some(Tag::Compound(entries)) = blocks.get("Palette") else {
        return Err(bad());
    };
    if entries.is_empty() || entries.len() > 65536 {
        return Err(bad());
    }
    let mut palette = BTreeMap::new();
    for (raw, id) in entries {
        let Tag::Num(id @ 0..=65535) = id else {
            return Err(bad());
        };
        if palette.insert(*id, state(raw)?).is_some() {
            return Err(bad());
        }
    }
    let Some(Tag::Bytes(encoded)) = blocks.get(data_key) else {
        return Err(bad());
    };
    let mut data = *encoded;
    let mut out = Vec::new();
    for index in 0..n {
        let id = crate::wire::int(&mut data)?;
        let &block = palette.get(&id).ok_or_else(bad)?;
        if block == 0 {
            continue;
        }
        let delta = [
            index % width,
            index / (width * length),
            index / width % length,
        ];
        let mut pos = origin;
        for i in 0..3 {
            pos[i] = pos[i].checked_add(delta[i]).ok_or_else(bad)?;
        }
        if !(64..320).contains(&pos[1])
            || pos[0].unsigned_abs() > 29_999_984
            || pos[2].unsigned_abs() > 29_999_984
            || out.len() >= MAX_CELLS
        {
            return Err(bad());
        }
        out.push((pos, block));
    }
    if !data.is_empty() {
        return Err(bad());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(version: i32) -> Vec<u8> {
        let mut b = vec![10, 0, 0];
        if version == 3 {
            tag(&mut b, 10, "Schematic");
        }
        tag(&mut b, 3, "Version");
        b.extend(version.to_be_bytes());
        for (k, v) in [("Width", 2i16), ("Height", 2), ("Length", 2)] {
            tag(&mut b, 2, k);
            b.extend(v.to_be_bytes());
        }
        if version == 3 {
            tag(&mut b, 10, "Blocks");
        }
        tag(&mut b, 10, "Palette");
        for (name, id) in [("minecraft:air", 0i32), ("minecraft:water[level=3]", 1)] {
            tag(&mut b, 3, name);
            b.extend(id.to_be_bytes());
        }
        b.push(0);
        tag(&mut b, 7, if version == 3 { "Data" } else { "BlockData" });
        b.extend(8i32.to_be_bytes());
        b.extend([0, 1, 1, 0, 1, 0, 0, 0, 0]);
        if version == 3 {
            b.extend([0, 0])
        }
        b
    }
    #[test]
    fn imports_both_versions_with_x_then_z_then_y_order() {
        for v in [2, 3] {
            let mut buf = fixture(v);
            assert_eq!(
                decode_schematic(&buf, [1, 70, -3]).unwrap(),
                vec![([2, 70, -3], 92), ([1, 70, -2], 92), ([1, 71, -3], 92)]
            );
            assert!(decode_schematic(&buf, [i32::MAX, 70, 0]).is_err());
            buf.pop();
            assert!(decode_schematic(&buf, [0, 64, 0]).is_err());
        }
        assert!(state(b"custom:unsupported").is_err());
    }
}
