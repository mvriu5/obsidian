use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use std::io::{self, Error, ErrorKind, Read, Write};

// Obsidian currently expects only small client messages. Bound decompressed
// packets as well as wire bytes before allocating anything from peer lengths.
const MAX_INBOUND: usize = 65536;
const MAX_FRAME: usize = (1 << 21) - 1;
pub type Packet = (i32, Vec<u8>);
pub fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "invalid Java packet")
}
pub fn var(b: &mut Vec<u8>, i: i32) {
    b.extend_from_slice(encoded(i as u32, &mut [0; 5]));
}
fn encoded(mut n: u32, buffer: &mut [u8; 5]) -> &[u8] {
    let mut used = 0;
    while n >= 128 {
        buffer[used] = (n as u8) | 128;
        used += 1;
        n >>= 7;
    }
    buffer[used] = n as u8;
    &buffer[..=used]
}
pub fn string(b: &mut Vec<u8>, s: &str) {
    var(b, s.len() as i32);
    b.extend(s.as_bytes());
}
pub fn bytes<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
pub fn int(r: &mut impl Read) -> io::Result<i32> {
    let mut n = 0;
    for shift in (0..35).step_by(7) {
        let [b] = bytes(r)?;
        if shift == 28 && b > 15 {
            return Err(invalid());
        }
        n |= ((b & 127) as i32) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err(invalid())
}
pub fn text(r: &mut &[u8], max: usize) -> io::Result<String> {
    let n = int(r)? as usize;
    if n > max || n > r.len() {
        return Err(invalid());
    }
    let (a, b) = r.split_at(n);
    *r = b;
    String::from_utf8(a.to_vec()).map_err(|_| invalid())
}
pub fn read(r: &mut impl Read) -> io::Result<Packet> {
    receive(r, None)
}

fn frame_len(r: &mut impl Read) -> io::Result<(usize, usize)> {
    let mut n = 0;
    for shift in [0, 7, 14] {
        let [b] = bytes(r)?;
        n |= usize::from(b & 127) << shift;
        if b < 128 {
            return Ok((n, shift / 7 + 1));
        }
    }
    Err(invalid())
}

pub fn receive(r: &mut impl Read, threshold: Option<usize>) -> io::Result<Packet> {
    receive_counted(r, threshold).map(|p| p.0)
}

pub fn receive_counted(r: &mut impl Read, threshold: Option<usize>) -> io::Result<(Packet, usize)> {
    let (n, prefix) = frame_len(r)?;
    // Allow room for the compression header and zlib overhead.
    let limit = if threshold.is_some() {
        MAX_INBOUND + 1024
    } else {
        MAX_INBOUND
    };
    if !(1..=limit).contains(&n) {
        return Err(invalid());
    }
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    let mut rest = buf.as_slice();
    if let Some(min) = threshold {
        let size = usize::try_from(int(&mut rest)?).map_err(|_| invalid())?;
        if size == 0 {
            if rest.len() >= min || rest.len() > MAX_INBOUND {
                return Err(invalid());
            }
        } else {
            if !(min..=MAX_INBOUND).contains(&size) {
                return Err(invalid());
            }
            // A spare byte lets the inflater read the checksum and exposes overflow.
            let mut unpacked = vec![0; size + 1];
            let mut z = Decompress::new(true);
            let status = z
                .decompress(rest, &mut unpacked, FlushDecompress::Finish)
                .map_err(|_| invalid())?;
            if status != Status::StreamEnd
                || z.total_in() != rest.len() as u64
                || z.total_out() != size as u64
            {
                return Err(invalid());
            }
            unpacked.truncate(size);
            buf = unpacked;
            rest = &buf;
        }
    }
    let id = int(&mut rest)?;
    if id < 0 {
        return Err(invalid());
    }
    // Reuse the receive allocation, including for inflated frames.
    let len = rest.len();
    let offset = buf.len() - len;
    buf.copy_within(offset.., 0);
    buf.truncate(len);
    Ok(((id, buf), n + prefix))
}

/// Check the 779 packet envelope before handing a frame to the game thread.
/// Fields of variable-length messages remain the responsibility of their handler.
pub fn validate_play((id, body): &Packet) -> io::Result<()> {
    if !(0..=68).contains(id) {
        return Err(invalid());
    }
    let size = match *id {
        13 | 16 | 44 | 46 => 0,
        28 | 38 => 8,
        30 => 25,
        31 => 33,
        32 => 9,
        33 | 43 => 1,
        54 => 2,
        _ => return Ok(()),
    };
    if body.len() != size {
        return Err(invalid());
    }
    if matches!(*id, 30..=33) && body[size - 1] & !3 != 0 {
        return Err(invalid());
    }
    // Validate the entire movement before any part can change authoritative state.
    let mut fields = body.as_slice();
    if matches!(*id, 30 | 31) {
        for _ in 0..3 {
            if !f64::from_be_bytes(bytes(&mut fields)?).is_finite() {
                return Err(invalid());
            }
        }
    }
    if matches!(*id, 31 | 32) {
        for _ in 0..2 {
            if !f32::from_be_bytes(bytes(&mut fields)?).is_finite() {
                return Err(invalid());
            }
        }
    }
    Ok(())
}
pub fn send(w: &mut impl Write, packet: Packet) -> io::Result<()> {
    transmit(w, packet, None)
}

pub fn transmit(w: &mut impl Write, packet: Packet, threshold: Option<usize>) -> io::Result<()> {
    let mut frame = Vec::with_capacity(packet.1.len().saturating_add(12).min(MAX_FRAME));
    append_frame(&mut frame, packet, threshold)?;
    w.write_all(&frame)
}

// Append one frame without allocating temporary buffers for the packet ID and
// length fields. Compressed frames reserve three bytes for an unknown length.
pub fn append_frame(
    frame: &mut Vec<u8>,
    packet: Packet,
    threshold: Option<usize>,
) -> io::Result<()> {
    append_balanced(frame, packet, threshold, false)
}

pub fn append_balanced(
    frame: &mut Vec<u8>,
    (id, body): Packet,
    threshold: Option<usize>,
    constrained: bool,
) -> io::Result<()> {
    if id < 0 || body.len() >= MAX_FRAME {
        return Err(invalid());
    }
    let kind = id;
    let terrain = id == 47;
    let mut header = [0; 5];
    let id = encoded(id as u32, &mut header);
    let size = id.len() + body.len();
    if threshold.is_some_and(|min| size >= min) {
        let slot = if terrain {
            crate::chunk::compression_slot(&body)
        } else {
            None
        };
        if let Some(bytes) = slot.and_then(|s| s.get()) {
            crate::network::cache(true);
            frame.extend_from_slice(bytes);
            return Ok(());
        }
        if slot.is_some() {
            crate::network::cache(false);
        }
        let cached = frame_slot(kind, &body);
        if let Some(cell) = cached
            && let Ok(entry) = cell.try_lock()
            && let Some(entry) = entry.as_ref()
            && entry.id == kind
            && entry.body == body
        {
            frame.extend_from_slice(&entry.frame);
            crate::network::cache(true);
            return Ok(());
        }
        let start = frame.len();
        frame.extend([0; 3]);
        var(frame, size as i32);
        // Spend extra CPU only on larger payloads while delivery has debt.
        // Both levels use the same negotiated threshold and zlib format.
        let compression = if constrained && size >= 4096 {
            Compression::new(3)
        } else {
            Compression::fast()
        };
        let mut z = ZlibEncoder::new(&mut *frame, compression);
        z.write_all(id)?;
        z.write_all(&body)?;
        z.finish()?;
        let n = frame.len() - start - 3;
        if n > MAX_FRAME {
            frame.truncate(start);
            return Err(invalid());
        }
        let mut prefix = [0; 5];
        let length = encoded(n as u32, &mut prefix);
        let count = length.len();
        if count < 3 {
            frame.copy_within(start + 3.., start + count);
            frame.truncate(start + count + n);
        }
        frame[start..start + count].copy_from_slice(length);
        if let Some(slot) = slot {
            slot.get_or_init(|| frame[start..].to_vec());
        }
        if let Some(cell) = cached {
            crate::network::cache(false);
            if let Ok(mut entry) = cell.try_lock() {
                *entry = Some(Compressed {
                    id: kind,
                    body,
                    frame: frame[start..].to_vec(),
                });
            }
        }
    } else {
        let n = size + usize::from(threshold.is_some());
        if n > MAX_FRAME {
            return Err(invalid());
        }
        frame.reserve(n + 3);
        var(frame, n as i32);
        if threshold.is_some() {
            frame.push(0);
        }
        frame.extend_from_slice(id);
        frame.extend_from_slice(&body);
    }
    Ok(())
}
// Cache plaintext compressed frames only. Encryption state belongs to each
// connection. An exact payload comparison protects against hash collisions.
struct Compressed {
    id: i32,
    body: Vec<u8>,
    frame: Vec<u8>,
}
type CacheSlot = std::sync::Mutex<Option<Compressed>>;
fn frame_slot(id: i32, body: &[u8]) -> Option<&'static CacheSlot> {
    use std::hash::{Hash, Hasher};
    static CELLS: [CacheSlot; 64] = [const { CacheSlot::new(None) }; 64];
    if !matches!(id, 50 | 87) || !(256..=32768).contains(&body.len()) {
        return None;
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut hash);
    Some(&CELLS[hash.finish() as usize % CELLS.len()])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counted_frames_include_prefix_and_cache_only_matching_light() {
        let mut bytes = vec![];
        for value in [7, 7, 9] {
            let start = bytes.len();
            let packet = (50, vec![value; 8192]);
            append_balanced(&mut bytes, packet.clone(), Some(256), true).unwrap();
            let mut reader = &bytes[start..];
            assert_eq!(
                receive_counted(&mut reader, Some(256)).unwrap(),
                (packet, bytes.len() - start)
            );
            assert!(reader.is_empty());
        }
        let mut plain = vec![];
        append_frame(&mut plain, (50, vec![7; 8192]), None).unwrap();
        assert_eq!(
            receive_counted(&mut plain.as_slice(), None).unwrap().1,
            plain.len()
        );
    }
    #[test]
    fn cached_terrain_compression_preserves_frame_boundaries_and_thresholds() {
        let mut modified = crate::chunk::chunk(2, -3);
        modified.1[20] ^= 1;
        let mut bytes = Vec::new();
        let base = crate::chunk::chunk(2, -3);
        let frames = [
            (base.clone(), Some(0)),
            (modified, Some(0)),
            (base.clone(), Some(256)),
            (base.clone(), Some(65536)),
            (base, None),
        ];
        for (frame, threshold) in &frames {
            append_frame(&mut bytes, frame.clone(), *threshold).unwrap();
        }
        let mut reader = bytes.as_slice();
        for (packet, threshold) in frames {
            assert_eq!(receive(&mut reader, threshold).unwrap(), packet);
        }
        assert!(reader.is_empty());
    }
    #[test]
    fn movement_must_be_valid_before_dispatch() {
        let mut pos_rot = vec![0; 33];
        pos_rot[32] = 3;
        assert!(validate_play(&(31, pos_rot.clone())).is_ok());
        pos_rot[32] = 4;
        assert!(validate_play(&(31, pos_rot.clone())).is_err());
        pos_rot[32] = 0;
        pos_rot[28..32].copy_from_slice(&f32::INFINITY.to_be_bytes());
        assert!(validate_play(&(31, pos_rot)).is_err());
        let mut position = vec![0; 25];
        position[..8].copy_from_slice(&f64::NAN.to_be_bytes());
        assert!(validate_play(&(30, position)).is_err());
        assert!(validate_play(&(28, vec![0; 7])).is_err());
        assert!(validate_play(&(69, vec![])).is_err());
    }
    #[test]
    fn concatenated_frame_boundaries() {
        // Deterministic incompressible bytes exercise the three-byte length prefix.
        use rand::{RngCore, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(779);
        for compression in [None, Some(0), Some(256)] {
            let mut encoded = vec![];
            let mut packets = vec![];
            for n in [0, 1, 125, 126, 127, 128, 255, 256, 16383, 16384, 60000] {
                let mut payload = vec![0; n];
                rng.fill_bytes(&mut payload);
                let p = (n as i32, payload);
                append_frame(&mut encoded, p.clone(), compression).unwrap();
                packets.push(p);
            }
            let mut stream = encoded.as_slice();
            for p in packets {
                assert_eq!(receive(&mut stream, compression).unwrap(), p);
            }
            assert!(stream.is_empty());
        }
    }
    #[test]
    fn threshold_includes_packet_id() {
        for threshold in [None, Some(0), Some(4), Some(5)] {
            let mut stream = vec![];
            let packet = (128, vec![1, 2]);
            transmit(&mut stream, packet.clone(), threshold).unwrap();
            assert_eq!(
                stream[1],
                match threshold {
                    None => 128,
                    Some(5) => 0,
                    _ => 4,
                }
            );
            transmit(&mut stream, (0, vec![]), threshold).unwrap();
            let mut input = stream.as_slice();
            assert_eq!(receive(&mut input, threshold).unwrap(), packet);
            assert_eq!(receive(&mut input, threshold).unwrap(), (0, vec![]));
            assert!(input.is_empty());
        }
    }
    #[test]
    fn rejects_invalid_compression() {
        let mut frame = vec![];
        transmit(&mut frame, (1, vec![5; 32]), Some(1)).unwrap();
        assert!(receive(&mut frame.as_slice(), Some(34)).is_err());
        for forged in [32, 34] {
            let mut bad = frame.clone();
            bad[1] = forged;
            assert!(receive(&mut bad.as_slice(), Some(1)).is_err());
        }
        let mut trailing = frame.clone();
        trailing[0] += 1;
        trailing.push(0);
        assert!(receive(&mut trailing.as_slice(), Some(1)).is_err());
        frame[0] -= 1;
        frame.pop();
        assert!(receive(&mut frame.as_slice(), Some(1)).is_err());
        assert!(receive(&mut &[2, 0, 1][..], Some(1)).is_err());
        assert!(receive(&mut &[3, 129, 128, 4][..], Some(1)).is_err());
    }
    #[test]
    fn signed() {
        for i in [0, 127, 128, 779, i32::MAX, -1, i32::MIN] {
            let mut b = vec![];
            var(&mut b, i);
            assert_eq!(int(&mut b.as_slice()).unwrap(), i)
        }
    }
    #[test]
    fn bounds() {
        for b in [
            &[0][..],
            &[0x80; 5],
            &[0xff, 0xff, 0xff, 0xff, 0x10],
            &[3, 1],
            &[128, 128, 128, 0],
            &[5, 255, 255, 255, 255, 15],
        ] {
            assert!(read(&mut &*b).is_err())
        }
    }
}
