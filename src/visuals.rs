//! Java 779 player presentation and local debug overlays.
use crate::wire::{Packet, string, var};

/// Java 779 simple particles have no extra options after the registry ID.
/// Spread and initial velocity have separate XYZ components.
pub(crate) fn simple_particles(
    id: i32,
    pos: [f64; 3],
    spread: [f32; 3],
    speed: [f32; 3],
    count: u8,
) -> Packet {
    let mut data = Vec::with_capacity(53);
    var(&mut data, id);
    data.extend([0, 0]); // Respect the client's limiter and visibility settings.
    data.extend(pos.into_iter().flat_map(f64::to_be_bytes));
    data.extend(spread.into_iter().chain(speed).flat_map(f32::to_be_bytes));
    var(&mut data, i32::from(count));
    data.push(0); // Default randomization
    (49, data)
}

/// One marker at each corner. Only send to the observer requesting debug mode.
pub fn hitbox([x, y, z]: [f64; 3], sneak: bool) -> Vec<Packet> {
    let mut packets = Vec::with_capacity(8);
    for cy in [y, y + if sneak { 1.5 } else { 1.8 }] {
        for cx in [x - 0.3, x + 0.3] {
            for cz in [z - 0.3, z + 0.3] {
                packets.push(simple_particles(27, [cx, cy, cz], [0.; 3], [0.; 3], 1));
            }
        }
    }
    packets
}

/// Preserve the vanilla sprint modifier identity so client prediction can
/// remove or replace it when the sprint key changes.
pub fn speed(id: i32, sprinting: bool, fast: bool) -> Packet {
    let mut data = Vec::with_capacity(48);
    var(&mut data, id);
    data.extend([2, 26]); // Two attributes, movement speed first.
    let base: f64 = if fast { 0.12 } else { 0.1 };
    data.extend(base.to_be_bytes());
    data.push(u8::from(sprinting));
    if sprinting {
        string(&mut data, "minecraft:sprinting");
        data.extend(f64::from(0.3f32).to_be_bytes());
        data.push(2); // Multiply total.
    }
    data.push(5); // Attack speed. Server-side hurt resistance still applies.
    data.extend(1024f64.to_be_bytes());
    data.push(0);
    (135, data)
}

pub fn pose(id: i32, sneak: bool, sprint: bool) -> Packet {
    let mut data = Vec::with_capacity(12);
    var(&mut data, id);
    let flags = (u8::from(sneak) << 1) | (u8::from(sprint) << 3);
    data.extend([0, 0, flags]); // Entity shared flags, byte.
    data.extend([6, 20, if sneak { 5 } else { 0 }, 255]); // 779: serializer 20 is Pose. 21 is the cat variant registry.
    (102, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_use_the_actual_box_height() {
        for (sneak, top) in [(true, 65.5f64), (false, 65.8)] {
            let packets = hitbox([0., 64., 0.], sneak);
            assert_eq!(packets.len(), 8);
            assert!(
                packets
                    .iter()
                    .all(|(id, data)| *id == 49 && data.len() == 53)
            );
            assert_eq!(&packets[4].1[11..19], &top.to_be_bytes());
        }
    }

    #[test]
    fn transitions_clear_old_modifiers_and_flags() {
        assert_eq!(pose(1, true, true).1, [1, 0, 0, 10, 6, 20, 5, 255]);
        assert_eq!(pose(1, false, false).1, [1, 0, 0, 0, 6, 20, 0, 255]);
        let reset = speed(1, false, false).1;
        assert_eq!(reset.len(), 22);
        assert_eq!(&reset[3..11], &0.1f64.to_be_bytes());
        assert_eq!(reset[11], 0);
        assert_eq!(&reset[13..21], &1024f64.to_be_bytes());
    }
}
