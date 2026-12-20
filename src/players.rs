//! Multiplayer play-state payloads for Java protocol 779. Framing belongs to wire.
use crate::wire::{string, var};

use crate::wire::Packet;
pub type Property = (String, String, Option<String>);
const PLAYER: i32 = 161;

fn entity(id: i32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(48);
    var(&mut bytes, id);
    bytes
}

#[cfg(test)]
pub fn info(uuid: [u8; 16], name: &str) -> Packet {
    info_with(uuid, name, &[])
}

pub fn info_with(uuid: [u8; 16], name: &str, properties: &[Property]) -> Packet {
    // Forward authenticated skin properties unchanged, including signatures.
    let mut data = vec![0x0d, 1];
    data.extend(uuid);
    string(&mut data, name);
    var(&mut data, properties.len() as i32);
    for (key, value, signature) in properties {
        string(&mut data, key);
        string(&mut data, value);
        data.push(u8::from(signature.is_some()));
        if let Some(signature) = signature {
            string(&mut data, signature);
        }
    }
    data.extend([0, 1]);
    (72, data)
}

#[cfg(test)]
pub fn spawn(id: i32, uuid: [u8; 16], name: &str, pos: [f64; 3]) -> Vec<Packet> {
    spawn_with(id, uuid, name, pos, &[])
}

pub fn spawn_with(
    id: i32,
    uuid: [u8; 16],
    name: &str,
    pos: [f64; 3],
    properties: &[Property],
) -> Vec<Packet> {
    let mut add = entity(id);
    add.extend(uuid);
    var(&mut add, PLAYER);
    add.extend(pos.into_iter().flat_map(f64::to_be_bytes));
    add.extend([0; 5]); // Stationary, three packed angles, no extra data.

    vec![info_with(uuid, name, properties), (1, add)]
}

pub fn remove(id: i32, uuid: [u8; 16]) -> Vec<Packet> {
    let mut destroy = vec![1];
    var(&mut destroy, id);
    let mut unlist = vec![1];
    unlist.extend(uuid);
    vec![(79, destroy), (71, unlist)]
}

pub fn movement(id: i32, pos: [f64; 3], yaw: f32, pitch: f32, ground: bool) -> Vec<Packet> {
    let mut data = entity(id);
    data.push(0); // Linear path, absolute endpoint.
    data.extend(pos.into_iter().flat_map(f64::to_be_bytes));
    data.extend([yaw, pitch, yaw].into_iter().flat_map(f32::to_be_bytes));
    data.push(u8::from(ground));
    vec![(36, data)]
}

pub fn velocity(id: i32, v: [f64; 3]) -> Packet {
    let mut data = entity(id);
    let peak = v.iter().copied().map(f64::abs).fold(0.0, f64::max);
    if peak < 1.0 / 32766.0 || !v.iter().all(|n| n.is_finite()) {
        data.push(0);
        return (104, data);
    }

    // Three 15-bit samples follow a 3-bit scale prefix. The wire orders
    // the first two bytes little-endian and the other four big-endian.
    let scale = peak.ceil() as i32;
    let prefix = (scale & 3) | if scale >= 4 { 4 } else { 0 };
    let bits = v.into_iter().rev().fold(0u64, |bits, n| {
        let sample = ((1.0 + n / f64::from(scale)) * 16383.0).round();
        (bits << 15) | sample.clamp(0.0, 32766.0) as u64
    });
    let [a, b, c, d, e, f, ..] = ((bits << 3) | prefix as u64).to_le_bytes();
    data.extend([a, b, f, e, d, c]);
    if scale >= 4 {
        var(&mut data, scale >> 2);
    }
    (104, data)
}

/// Legacy animation IDs. Swings moved to their own packet in Java 26.3.
pub fn animation(id: i32, kind: u8) -> Packet {
    let mut data = entity(id);
    match kind {
        0 | 3 => {
            data.extend([u8::from(kind == 3), 1, 6]);
            (124, data)
        }
        _ => {
            data.push(kind.saturating_sub(3));
            (3, data)
        }
    }
}

pub fn hurt(id: i32) -> Packet {
    let mut data = entity(id);
    data.extend(0f32.to_be_bytes());
    (44, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_textures_in_profile() {
        let (_, data) = info_with(
            [0; 16],
            "P",
            &[("textures".into(), "x".into(), Some("s".into()))],
        );
        assert_eq!(&data[18..], b"\x01P\x01\x08textures\x01x\x01\x01s\x00\x01");
    }

    #[test]
    fn profile_precedes_entity() {
        let packets = spawn(128, [7; 16], "P", [0.0, 64.0, 0.0]);
        assert_eq!(packets[0], info([7; 16], "P"));
        assert_eq!(packets[1].1.len(), 2 + 16 + 2 + 24 + 5);
        assert_eq!(packets.len(), 2);
        assert_eq!(remove(128, [7; 16])[0], (79, vec![1, 128, 1]));
    }

    #[test]
    fn velocity_handles_zero_and_signed_axes() {
        assert_eq!(velocity(1, [0.0; 3]), (104, vec![1, 0]));
        let (_, data) = velocity(1, [-1.0, 0.0, 1.0]);
        assert_eq!(data, [1, 1, 0, 255, 252, 255, 252]);
        assert_eq!(velocity(1, [4.0, 0.0, 0.0]).1.len(), 8);
    }
}
