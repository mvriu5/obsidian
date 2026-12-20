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

/// Match VecDeltaCodec and Java Math.round, including negative half steps.
fn fixed(coord: f64) -> i64 {
    let scaled = coord * 4096.;
    let nearest = scaled.round();
    if scaled - nearest == 0.5 {
        (nearest + 1.) as i64
    } else {
        nearest as i64
    }
}

fn angle(degrees: f32) -> u8 {
    (degrees * 256. / 360.).floor() as i32 as u8
}

/// The observer must already have received `old` as a spawn, sync, or move.
/// Subtract quantized endpoints so rounding errors never accumulate over ticks.
pub fn relative(
    id: i32,
    old: [f64; 3],
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    ground: bool,
) -> Vec<Packet> {
    let mut delta = [0i16; 3];
    for (axis, d) in delta.iter_mut().enumerate() {
        let diff = fixed(pos[axis]).saturating_sub(fixed(old[axis]));
        let Ok(short) = i16::try_from(diff) else {
            // Absolute sync also includes head rotation.
            return movement(id, pos, yaw, pitch, ground);
        };
        *d = short;
    }

    let mut body = Vec::with_capacity(14);
    let mut head = Vec::with_capacity(6);
    var(&mut body, id);
    var(&mut head, id);
    // Rotation-only uses a boolean. For a linear move this same byte is a
    // VarInt containing (step count << 1) | on-ground, with zero steps.
    body.push(u8::from(ground));
    let packet = if delta == [0; 3] {
        58
    } else {
        body.extend(delta.into_iter().flat_map(i16::to_be_bytes));
        56
    };
    let yaw = angle(yaw);
    body.extend([yaw, angle(pitch)]);
    head.push(yaw);
    vec![(packet, body), (86, head)]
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
    hurt_angle(id, 0.)
}

/// The client tilts relative to the victim's current facing. Projectiles
/// should pass a point behind their impact along the incoming trajectory.
pub fn hurt_from(id: i32, target: [f64; 3], yaw: f32, source: [f64; 3]) -> Packet {
    let dx = source[0] - target[0];
    let dz = source[2] - target[2];
    if !yaw.is_finite() || !dx.is_finite() || !dz.is_finite() || (dx == 0. && dz == 0.) {
        return hurt(id);
    }
    hurt_angle(id, dz.atan2(dx).to_degrees() as f32 - yaw)
}

fn hurt_angle(id: i32, angle: f32) -> Packet {
    let mut data = entity(id);
    data.extend(angle.to_be_bytes());
    (44, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_wire_order_and_rotation_only() {
        let packets = relative(128, [0.; 3], [0.25, -0.5, 1.], -90., 45., true);
        assert_eq!(
            packets[0],
            (56, vec![128, 1, 1, 4, 0, 248, 0, 16, 0, 192, 32])
        );
        assert_eq!(packets[1], (86, vec![128, 1, 192]));
        let still = relative(1, [0.; 3], [0.00001; 3], -0.1, -90., false);
        assert_eq!(still, [(58, vec![1, 0, 255, 192]), (86, vec![1, 255])]);
    }

    #[test]
    fn relative_limits_and_java_rounding() {
        assert_eq!(fixed(-0.5 / 4096.), 0);
        assert_eq!(fixed(-1.5 / 4096.), -1);
        assert_eq!(fixed(0.5 / 4096.), 1);
        let origin = [0.; 3];
        for offset in [-32768., 32767.] {
            assert_eq!(
                relative(1, origin, [offset / 4096.; 3], 0., 0., true)[0].0,
                56
            );
        }
        for offset in [-32769., 32768.] {
            let end = [0., 0., offset / 4096.];
            assert_eq!(
                relative(5, origin, end, 70., 20., false),
                movement(5, end, 70., 20., false)
            );
        }
    }

    #[test]
    fn sub_grid_steps_preserve_total_displacement() {
        let mut old = [-0.5, 64., 0.];
        let mut x = fixed(old[0]);
        for step in 1..=10000 {
            let next = [-0.5 + f64::from(step) / 10000., 64., 0.];
            let packets = relative(1, old, next, 0., 0., true);
            let (id, body) = &packets[0];
            if *id == 56 {
                x += i64::from(i16::from_be_bytes([body[2], body[3]]));
            } else {
                assert_eq!(*id, 58);
            }
            assert_eq!(x, fixed(next[0]));
            old = next;
        }
        assert_eq!(x, 2048);
    }

    #[test]
    fn hurt_angle_is_relative_to_victim_not_attacker() {
        let target = [12., 64., 3.];
        for (source, yaw, expected) in [
            ([12., 60., 4.], 0., 90f32),
            ([12., 67., 2.], 45., -135.),
            ([11., 64., 3.], 90., 90.),
            ([13., 64., 3.], 45., -45.),
        ] {
            let (id, payload) = hurt_from(128, target, yaw, source);
            assert_eq!(id, 44);
            assert_eq!(&payload[..2], &[128, 1]);
            assert_eq!(&payload[2..], &expected.to_be_bytes());
        }
        assert_eq!(hurt_from(1, target, 42., target), hurt(1));
        assert_eq!(hurt_from(1, target, 42., [f64::NAN; 3]), hurt(1));
    }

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
