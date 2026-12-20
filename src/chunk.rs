//! Overworld columns from Y = -64 through Y = 319.
use crate::wire::Packet;
use crate::{registry::BIOME, wire::var};
use std::sync::{
    Arc, LazyLock, OnceLock,
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, Receiver, SyncSender},
};

const LEVEL_CHUNK_WITH_LIGHT: i32 = 0x2f;
const SECTIONS: usize = 24;
const SOLID: usize = 8;
pub const FLOOR: i32 = -64 + SOLID as i32 * 16;

// Columns of the same kind share everything after the signed coordinates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Terrain {
    Flat,
    Island,
    Air,
}
static COLUMN: LazyLock<Vec<u8>> = LazyLock::new(|| encode(Terrain::Flat));
static ISLAND: LazyLock<Vec<u8>> = LazyLock::new(|| encode(Terrain::Island));
static AIR: LazyLock<Vec<u8>> = LazyLock::new(|| encode(Terrain::Air));

/// Shared *compressed* frames for public immutable terrain around spawn.
/// A compressed frame has the same bytes at any threshold that selects
/// compression. Never cache edits, lighting updates, or encrypted data.
pub fn compression_slot(body: &[u8]) -> Option<&'static OnceLock<Vec<u8>>> {
    const SIDE: usize = 25;
    const AREA: usize = SIDE * SIDE;
    static SLOTS: [OnceLock<Vec<u8>>; 2 * AREA + 1] = [const { OnceLock::new() }; 2 * AREA + 1];
    let (xy, data) = body.split_at_checked(8)?;
    let x = i32::from_be_bytes(xy[..4].try_into().ok()?);
    let z = i32::from_be_bytes(xy[4..].try_into().ok()?);
    if x.unsigned_abs() > 12 || z.unsigned_abs() > 12 {
        return None;
    }
    let i = (x + 12) as usize * SIDE + (z + 12) as usize;
    if data == COLUMN.as_slice() {
        Some(&SLOTS[i])
    } else if data == AIR.as_slice() {
        Some(&SLOTS[AREA + i])
    } else if x == 0 && z == 0 && data == ISLAND.as_slice() {
        Some(&SLOTS[2 * AREA])
    } else {
        None
    }
}

fn encode(kind: Terrain) -> Vec<u8> {
    let surface = if kind == Terrain::Air { 0 } else { SOLID };
    let mut bytes = Vec::with_capacity(3200);
    // Surface and both motion-blocking heightmaps. Heights are relative to
    // min Y. Seven 9-bit samples fit per word, with padding in the last word.
    var(&mut bytes, 3);
    for kind in [1, 4, 5] {
        var(&mut bytes, kind);
        var(&mut bytes, 37);
        for start in (0..256).step_by(7) {
            let mut word = 0_u64;
            for i in 0..7.min(256 - start) {
                word |= (surface as u64 * 16) << (9 * i);
            }
            bytes.extend(word.to_be_bytes());
        }
    }

    let mut sections = Vec::with_capacity(8 * SECTIONS);
    for index in 0..SECTIONS {
        let stone = kind == Terrain::Flat && index < SOLID;
        let island = kind == Terrain::Island && index + 1 == SOLID;
        let count: u16 = if stone {
            4096
        } else if island {
            1024
        } else {
            0
        };
        sections.extend(count.to_be_bytes());
        sections.extend([0, 0]); // No liquid.
        if island {
            // Four bits per entry, palette [air, stone]. X changes fastest,
            // then Z, then Y. Packed word count is implicit in protocol 779.
            sections.extend([4, 2, 0, 1]);
            sections.extend([0; 1536]); // Y 48..59
            sections.extend([0x11; 512]); // Y 60..63
        } else {
            sections.extend([0, u8::from(stone)]);
        }
        sections.push(0); // Single-biome palette.
        var(&mut sections, BIOME);
    }
    var(&mut bytes, sections.len() as i32);
    bytes.extend(sections);
    var(&mut bytes, 0); // No block entities.

    // Light bitsets use little-endian bytes. Bit zero denotes the layer
    // below the world. The client infers full skylight above the first
    // open layer. All block light is dark, including both boundary layers.
    let open = 1_u32 << (surface + 1);
    for mask in [open, 0, open - 1, (1 << (SECTIONS + 2)) - 1] {
        let length = 4 - mask.leading_zeros() / 8;
        var(&mut bytes, length as i32);
        bytes.extend_from_slice(&mask.to_le_bytes()[..length as usize]);
    }
    var(&mut bytes, 1);
    var(&mut bytes, 2048);
    bytes.extend([0xff; 2048]);
    var(&mut bytes, 0);
    bytes
}

pub fn chunk(x: i32, z: i32) -> (i32, Vec<u8>) {
    frame(x, z, &COLUMN)
}

fn frame(x: i32, z: i32, column: &[u8]) -> Packet {
    let mut payload = Vec::with_capacity(8 + column.len());
    payload.extend(x.to_be_bytes());
    payload.extend(z.to_be_bytes());
    payload.extend_from_slice(column);
    (LEVEL_CHUNK_WITH_LIGHT, payload)
}

pub type Coord = [i32; 2];
pub type Light = ([i32; 3], u8);
/// One immutable snapshot per column and block revision. Multiple workers can
/// prepare views of the same column without repeating the flood calculation.
pub struct Lighting {
    at: Coord,
    sources: std::sync::Mutex<Vec<Light>>,
    empty: bool,
    encoded: OnceLock<Packet>,
}

impl Lighting {
    pub fn new(at: Coord, sources: Vec<Light>) -> Self {
        Self {
            at,
            empty: sources.is_empty(),
            sources: std::sync::Mutex::new(sources),
            encoded: OnceLock::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.empty
    }

    fn packet(&self) -> Packet {
        self.encoded
            .get_or_init(|| {
                // OnceLock serializes the first encoding. Retain the packet, not all
                // overlapping source lists for the lifetime of a cached column.
                let sources = std::mem::take(&mut *self.sources.lock().expect("light sources"));
                illumination(self.at, &sources)
            })
            .clone()
    }
}

/// Copy-on-write in Blocks preserves immutable snapshots through worker jobs.
/// A slot can only be reused while it points to the exact same column.
pub struct Overlay {
    at: Coord,
    cells: crate::blocks::BlockColumn,
    encoded: OnceLock<Vec<Packet>>,
}
impl Overlay {
    pub fn new(at: Coord, cells: &crate::blocks::BlockColumn) -> Self {
        Self {
            at,
            cells: Arc::clone(cells),
            encoded: OnceLock::new(),
        }
    }
    pub fn matches(&self, cells: &crate::blocks::BlockColumn) -> bool {
        Arc::ptr_eq(&self.cells, cells)
    }
    pub fn packets(&self) -> &[Packet] {
        self.encoded
            .get_or_init(|| crate::blocks::Blocks::encode_column(self.at, &self.cells))
    }
}

pub struct Request {
    pub at: Coord,
    pub terrain: bool,
    pub void: bool,
    pub lights: Arc<Lighting>,
    pub overlay: Option<Arc<Overlay>>,
}

pub struct ResultFrame {
    pub at: Coord,
    pub terrain: Option<Packet>,
    pub light: Option<Packet>,
    pub lit: bool,
    pub overlay: Option<Arc<Overlay>>,
}

type Job = (Vec<Request>, SyncSender<Vec<ResultFrame>>);

// Only the immutable substrate is cached across worlds. Edits are applied
// at delivery time, so queued frames cannot undo an intervening block edit.
static WORKERS: LazyLock<Vec<SyncSender<Job>>> = LazyLock::new(|| {
    let count =
        std::thread::available_parallelism().map_or(1, |v| v.get().saturating_sub(1).clamp(1, 4));
    (0..count).map(worker).collect()
});
fn worker(id: usize) -> SyncSender<Job> {
    let (tx, rx) = mpsc::sync_channel::<Job>(64);
    std::thread::Builder::new()
        .name(format!("chunk-stream-{id}"))
        .spawn(move || {
            for (requests, reply) in rx {
                let mut frames = Vec::with_capacity(requests.len());
                for Request {
                    at,
                    terrain,
                    void,
                    lights,
                    overlay,
                } in requests
                {
                    let base = terrain.then(|| match (void, at) {
                        (false, [x, z]) => chunk(x, z),
                        (true, [0, 0]) => frame(0, 0, &ISLAND),
                        (true, [x, z]) => frame(x, z, &AIR),
                    });
                    let lit = !lights.is_empty();
                    let light = (!terrain || lit).then(|| lights.packet());
                    if let Some(ref edits) = overlay {
                        edits.packets();
                    }
                    frames.push(ResultFrame {
                        at,
                        terrain: base,
                        light,
                        lit,
                        overlay,
                    });
                }
                let _ = reply.try_send(frames);
            }
        })
        .expect("start chunk worker");
    tx
}

pub fn submit(requests: Vec<Request>) -> Result<Receiver<Vec<ResultFrame>>, Vec<Request>> {
    let (tx, rx) = mpsc::sync_channel(1);
    // Login bursts at a common spawn should not queue on a single worker.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let first = NEXT.fetch_add(1, Ordering::Relaxed) % WORKERS.len();
    let mut job = (requests, tx);
    for i in 0..WORKERS.len() {
        match WORKERS[(first + i) % WORKERS.len()].try_send(job) {
            Ok(()) => return Ok(rx),
            Err(mpsc::TrySendError::Full(j) | mpsc::TrySendError::Disconnected(j)) => job = j,
        }
    }
    Err(job.0)
}

// Block light is separate from sky light. Use max-composition and a
// Manhattan falloff, including sources across chunk borders. This first
// approximation does not account for shadows cast by edited blocks.
fn illumination([cx, cz]: Coord, sources: &[Light]) -> Packet {
    let mut body = Vec::new();
    var(&mut body, cx);
    var(&mut body, cz);
    let mut layers: [Option<Box<[u8; 2048]>>; SECTIONS] = std::array::from_fn(|_| None);
    let mut mask = 0u32;
    for &([x, y, z], power) in sources {
        let sx = x - cx * 16;
        let sz = z - cz * 16;
        let power = i32::from(power.min(15));
        for z in (sz - power + 1).max(0)..(sz + power).min(16) {
            let reach = power - (z - sz).abs();
            for x in (sx - reach + 1).max(0)..(sx + reach).min(16) {
                let peak = reach - (x - sx).abs();
                for h in (y - peak + 1).max(FLOOR)..(y + peak).min(320) {
                    let level = (peak - (h - y).abs()) as u8;
                    let section = (h as usize + 64) / 16;
                    mask |= 1 << (section + 1);
                    let layer = layers[section].get_or_insert_with(|| Box::new([0; 2048]));
                    let index = ((h % 16 * 16 + z) * 16 + x) as usize;
                    let shift = (index % 2) * 4;
                    let byte = &mut layer[index / 2];
                    if (*byte >> shift) & 15 < level {
                        *byte = (*byte & !(15 << shift)) | (level << shift);
                    }
                }
            }
        }
    }
    for bits in [0, mask, 0, ((1 << (SECTIONS + 2)) - 1) ^ mask] {
        let len = (4 - bits.leading_zeros() / 8) as usize;
        var(&mut body, len as i32);
        body.extend(&bits.to_le_bytes()[..len]);
    }
    var(&mut body, 0);
    var(&mut body, mask.count_ones() as i32);
    for layer in layers.iter().flatten() {
        var(&mut body, 2048);
        body.extend_from_slice(layer.as_slice());
    }
    (50, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn void_and_spawn_chunk_have_distinct_heightmaps_and_palettes() {
        for (island, column) in [(true, ISLAND.as_slice()), (false, AIR.as_slice())] {
            let mut data = column;
            assert_eq!(read_var(&mut data), 3);
            for kind in [1, 4, 5] {
                assert_eq!(read_var(&mut data), kind);
                assert_eq!(read_var(&mut data), 37);
                let first = u64::from_be_bytes(data[..8].try_into().unwrap()) & 511;
                assert_eq!(first, if island { 128 } else { 0 });
                data = &data[37 * 8..];
            }
            let length = read_var(&mut data);
            let mut section = &data[..length];
            for index in 0..24 {
                if island && index == 7 {
                    assert_eq!(&section[..8], &[4, 0, 0, 0, 4, 2, 0, 1]);
                    for y in 48..64 {
                        let offset = 8 + (y - 48) * 128;
                        let stone = crate::world::island([8, y as i32, 7]);
                        let byte = if stone { 0x11 } else { 0 };
                        assert!(section[offset..offset + 128].iter().all(|&b| b == byte));
                    }
                    section = &section[2056..];
                } else {
                    assert_eq!(&section[..6], &[0; 6]);
                    section = &section[6..];
                }
                assert_eq!(read_var(&mut section), 0);
                assert_eq!(read_var(&mut section), BIOME as usize);
            }
            assert!(section.is_empty());
        }
    }

    #[test]
    fn encoded_light_drops_input_without_changing_lit_flag() {
        let sources = vec![([16, 64, 0], 14)];
        let expected = illumination([0, 0], &sources);
        let lit = Lighting::new([0, 0], sources);
        assert_eq!(lit.packet(), expected);
        assert!(lit.sources.lock().unwrap().is_empty());
        assert!(!lit.is_empty());
        assert_eq!(lit.packet(), expected);
    }
    #[test]
    fn adjacent_torch_lights_border_and_removal_clears_mask() {
        let (id, body) = illumination([0, 0], &[([16, 64, 0], 14)]);
        assert_eq!(id, 50);
        let mut data = &body[2..];
        assert_eq!(read_var(&mut data), 0);
        assert_eq!(read_var(&mut data), 2);
        assert_eq!(&data[..2], &[0, 2]);
        data = &data[2..];
        assert_eq!(read_var(&mut data), 0);
        let empty = read_var(&mut data);
        data = &data[empty..];
        assert_eq!(read_var(&mut data), 0);
        assert_eq!(read_var(&mut data), 1);
        assert_eq!(read_var(&mut data), 2048);
        assert_eq!(data[7], 0xdc);
        assert_eq!(
            illumination([0, 0], &[]).1,
            [0, 0, 0, 0, 0, 4, 255, 255, 255, 3, 0, 0]
        );
    }

    fn read_var(data: &mut &[u8]) -> usize {
        let mut n = 0;
        for shift in (0..35).step_by(7) {
            let byte = data[0];
            *data = &data[1..];
            n |= usize::from(byte & 127) << shift;
            if byte < 128 {
                return n;
            }
        }
        panic!("invalid VarInt")
    }

    #[test]
    fn overworld_column_matches_spawn_and_light() {
        let (id, payload) = chunk(-2, 9);
        assert_eq!(id, 47);
        assert_eq!(&payload[..8], &[255, 255, 255, 254, 0, 0, 0, 9]);
        let mut data = &payload[8..];
        assert_eq!(read_var(&mut data), 3);
        for kind in [1, 4, 5] {
            assert_eq!(read_var(&mut data), kind);
            assert_eq!(read_var(&mut data), 37);
            for column in 0..256 {
                let offset = column / 7 * 8;
                let word = u64::from_be_bytes(data[offset..offset + 8].try_into().unwrap());
                assert_eq!((word >> (column % 7 * 9)) & 511, 128);
            }
            data = &data[37 * 8..];
        }
        let length = read_var(&mut data);
        let rest = data.len() - length;
        for bottom in (-64..320).step_by(16) {
            let solid = bottom < 64;
            assert_eq!(
                &data[..7],
                &[if solid { 16 } else { 0 }, 0, 0, 0, 0, u8::from(solid), 0]
            );
            data = &data[7..];
            assert_eq!(read_var(&mut data), BIOME as usize);
        }
        assert_eq!(data.len(), rest);
        assert_eq!(read_var(&mut data), 0);
        assert_eq!(&data[..12], &[2, 0, 2, 0, 2, 255, 1, 4, 255, 255, 255, 3]);
        data = &data[12..];
        assert_eq!(read_var(&mut data), 1);
        assert_eq!(read_var(&mut data), 2048);
        assert_eq!(&data[..2048], &[255; 2048]);
        assert_eq!(&data[2048..], &[0]);
    }
}
