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
    let mut n = i as u32;
    while n >= 128 {
        b.push((n as u8) | 128);
        n >>= 7;
    }
    b.push(n as u8);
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

fn frame_len(r: &mut impl Read) -> io::Result<usize> {
    let mut n = 0;
    for shift in [0, 7, 14] {
        let [b] = bytes(r)?;
        n |= usize::from(b & 127) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err(invalid())
}

pub fn receive(r: &mut impl Read, threshold: Option<usize>) -> io::Result<Packet> {
    let n = frame_len(r)?;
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
    let mut unpacked;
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
            unpacked = vec![0; size + 1];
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
            rest = &unpacked[..size];
        }
    }
    let id = int(&mut rest)?;
    if id < 0 {
        return Err(invalid());
    }
    Ok((id, rest.to_vec()))
}
pub fn send(w: &mut impl Write, packet: Packet) -> io::Result<()> {
    transmit(w, packet, None)
}

pub fn transmit(
    w: &mut impl Write,
    (id, body): Packet,
    threshold: Option<usize>,
) -> io::Result<()> {
    if id < 0 || body.len() >= MAX_FRAME {
        return Err(invalid());
    }
    let mut header = Vec::with_capacity(5);
    var(&mut header, id);
    let size = header.len() + body.len();
    let mut frame = Vec::with_capacity(size + 8);
    // Reserve room for the outer length until the encoded size is known.
    frame.extend([0; 3]);
    if threshold.is_some_and(|min| size >= min) {
        var(&mut frame, size as i32);
        let mut z = ZlibEncoder::new(&mut frame, Compression::fast());
        z.write_all(&header)?;
        z.write_all(&body)?;
        z.finish()?;
    } else {
        if threshold.is_some() {
            frame.push(0);
        }
        frame.extend(header);
        frame.extend(body);
    }
    let n = frame.len() - 3;
    if n > MAX_FRAME {
        return Err(invalid());
    }
    let mut prefix = Vec::with_capacity(3);
    var(&mut prefix, n as i32);
    let offset = 3 - prefix.len();
    frame[offset..3].copy_from_slice(&prefix);
    w.write_all(&frame[offset..])
}
#[cfg(test)]
mod tests {
    use super::*;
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
