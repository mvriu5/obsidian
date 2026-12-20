//! Initial Java 26.4.1 play packets for the local duel arena.
use crate::registry::DIMENSION;
use crate::wire::{bytes, int, invalid, string, var};
use std::io;

#[derive(Debug)]
pub struct Confirmation {
    pub ticket: i32,
    pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
impl Confirmation {
    pub fn matches(&self, target: [f64; 3]) -> bool {
        self.pos
            .iter()
            .zip(target)
            .all(|(a, b)| (a - b).abs() <= 1e-5)
    }
}

/// Java 779 acknowledges the teleport with its resulting position and view.
pub fn confirmation(r: &mut &[u8]) -> io::Result<Confirmation> {
    let ticket = int(r)?;
    let mut pos = [0.; 3];
    for axis in &mut pos {
        *axis = f64::from_be_bytes(bytes(r)?);
    }
    let yaw = f32::from_be_bytes(bytes(r)?);
    let pitch = f32::from_be_bytes(bytes(r)?);
    if !r.is_empty() || !pos.iter().all(|v| v.is_finite()) || !yaw.is_finite() || !pitch.is_finite()
    {
        return Err(invalid());
    }
    Ok(Confirmation {
        ticket,
        pos,
        yaw,
        pitch,
    })
}

const WORLD: &str = "minecraft:overworld";

pub fn teleport(pos: [f64; 3], seq: i32) -> (i32, Vec<u8>) {
    correction(pos, seq, 0., 0.)
}
pub fn correction(pos: [f64; 3], seq: i32, yaw: f32, pitch: f32) -> (i32, Vec<u8>) {
    let mut body = Vec::with_capacity(65);
    var(&mut body, seq);
    for coord in pos {
        body.extend(coord.to_be_bytes());
    }
    body.extend([0; 24]);
    body.extend(yaw.to_be_bytes());
    body.extend(pitch.to_be_bytes());
    body.extend([0; 4]);
    (0x4a, body)
}

pub fn packets(id: i32, x: f64, z: f64, y: f64, max: usize, online: bool) -> Vec<(i32, Vec<u8>)> {
    let mut login = id.to_be_bytes().to_vec();
    login.extend([0, 1]); // non-hardcore, one world
    string(&mut login, WORLD);
    var(&mut login, max as i32);
    login.extend([crate::world::view() as u8, 3]);
    login.extend([0, 1, 0]); // normal debug info, respawn screen, unrestricted crafting
    var(&mut login, DIMENSION);
    string(&mut login, WORLD);
    // 26.4 removed the hashed seed and debug flag from the spawn data.
    login.extend([0, 0, 1, 0]); // survival, no previous mode, flat, no death location
    login.extend([0, 63, u8::from(online), 0]);

    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    let mut center = Vec::new();
    var(&mut center, bx.div_euclid(16));
    var(&mut center, bz.div_euclid(16));

    let mut spawn = Vec::new();
    string(&mut spawn, WORLD);
    let axis = |n: i32| (n as u64) & 0x03ff_ffff;
    let block = (axis(bx) << 38) | (axis(bz) << 12) | ((y.floor() as i32 as u64) & 0xfff);
    spawn.extend(block.to_be_bytes());
    spawn.extend([0; 8]); // yaw, pitch

    vec![
        (0x33, login),
        (0x61, center),
        (0x64, spawn),
        (0x28, vec![13, 0, 0, 0, 0]), // begin waiting for chunks
        teleport([x, y, z], 1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn teleport_ack_with_rotation() {
        let mut b = vec![];
        var(&mut b, 300);
        for n in [-0.5_f64, 64., 16.25] {
            b.extend(n.to_be_bytes())
        }
        for angle in [90_f32, -25.5] {
            b.extend(angle.to_be_bytes())
        }
        let ack = confirmation(&mut b.as_slice()).unwrap();
        assert_eq!((ack.ticket, ack.yaw, ack.pitch), (300, 90., -25.5));
        assert!(ack.matches([-0.5, 64., 16.25]));
        assert!(!ack.matches([9., 64., 16.25]));
        for end in 0..b.len() {
            assert!(confirmation(&mut &b[..end]).is_err());
        }
        b.push(0);
        assert!(confirmation(&mut b.as_slice()).is_err());
        b.pop();
        b[2..10].copy_from_slice(&f64::NAN.to_be_bytes());
        assert!(confirmation(&mut b.as_slice()).is_err());
    }

    #[test]
    fn negative_fractional_spawn_uses_chunk_minus_one() {
        let join = packets(12, -0.5, 16.25, 64., 16, false);
        assert_eq!(join[1].1, [255, 255, 255, 255, 15, 1]);
        let block = i64::from_be_bytes(join[2].1[20..28].try_into().unwrap());
        assert_eq!(block >> 38, -1);
        assert_eq!((block >> 12) & 0x03ff_ffff, 16);
        assert_eq!(block & 4095, 64);
        assert_eq!(join[4].1.len(), 61);
        assert_eq!(join.len(), 5);
    }
}
