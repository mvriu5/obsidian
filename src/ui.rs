//! Clientbound UI and feedback for Java protocol 779.
use crate::{
    registry::DIMENSION,
    stack::Stack,
    wire::{Packet, string, var},
};

/// Anonymous TAG_String, with Java modified UTF-8 rather than wire UTF-8.
/// Truncate at a scalar boundary to keep each component within its u16 length.
fn component(out: &mut Vec<u8>, text: &str) {
    out.push(8);
    let at = out.len();
    out.extend([0, 0]);
    for ch in text.chars() {
        let before = out.len();
        for &unit in ch.encode_utf16(&mut [0; 2]).iter() {
            match unit {
                1..=127 => out.push(unit as u8),
                0..=2047 => out.extend([0xc0 | (unit >> 6) as u8, 0x80 | (unit & 63) as u8]),
                _ => out.extend([
                    0xe0 | (unit >> 12) as u8,
                    0x80 | ((unit >> 6) & 63) as u8,
                    0x80 | (unit & 63) as u8,
                ]),
            }
        }
        if out.len() - at - 2 > u16::MAX as usize {
            out.truncate(before);
            break;
        }
    }
    let len = (out.len() - at - 2) as u16;
    out[at..at + 2].copy_from_slice(&len.to_be_bytes());
}

fn label(id: i32, text: &str) -> Packet {
    let mut data = Vec::new();
    component(&mut data, text);
    (id, data)
}

pub fn death(id: i32, reason: &str) -> Packet {
    let mut data = Vec::new();
    var(&mut data, id);
    component(&mut data, reason);
    (70, data)
}

pub fn respawn() -> Packet {
    let mut data = Vec::new();
    var(&mut data, DIMENSION);
    string(&mut data, "minecraft:overworld");
    // Survival, previous mode absent, flat, no death marker, no portal
    // cooldown, sea level 63. Reset attribute modifiers and metadata.
    data.extend([0, 0, 1, 0, 0, 63, 0]);
    (85, data)
}

fn fraction(n: f32) -> f32 {
    if n.is_finite() { n.clamp(0., 1.) } else { 0. }
}

pub fn xp(progress: f32, level: i32, total: i32) -> Packet {
    let mut data = fraction(progress).to_be_bytes().to_vec();
    var(&mut data, level.max(0));
    var(&mut data, total.max(0));
    (106, data)
}

pub fn chat(text: &str) -> Packet {
    let mut packet = label(125, text);
    packet.1.push(0); // System message in chat, no action bar override.
    packet
}

pub fn actionbar(text: &str) -> Packet {
    label(90, text)
}

pub fn tab(header: &str, footer: &str) -> Packet {
    let mut packet = label(126, header);
    component(&mut packet.1, footer);
    packet
}

pub fn title(title: &str, subtitle: &str) -> Vec<Packet> {
    let ticks = [5i32, 40, 10]
        .into_iter()
        .flat_map(i32::to_be_bytes)
        .collect();
    vec![(118, ticks), label(115, subtitle), label(117, title)]
}

/// A single replaceable bar per viewer. Empty text hides the previous bar.
pub fn bossbar(text: &str, progress: f32) -> Vec<Packet> {
    const BAR: [u8; 16] = *b"Obsidian-PvP-Bar";
    let mut remove = BAR.to_vec();
    remove.push(1);
    let mut frames = vec![(10, remove)];
    if !text.is_empty() {
        let mut add = BAR.to_vec();
        add.push(0);
        component(&mut add, text);
        add.extend(fraction(progress).to_be_bytes());
        add.extend([5, 0, 0]); // Purple, continuous, no world effects.
        frames.push((10, add));
    }
    frames
}

/// Stable synthetic owners permit repeated text on distinct lines.
pub fn scoreboard(title: &str, lines: &[String]) -> Vec<Packet> {
    const OBJECTIVE: &str = "obsidian";
    let mut remove = Vec::new();
    string(&mut remove, OBJECTIVE);
    remove.push(1);
    let mut frames = vec![(109, remove)];
    if title.is_empty() {
        return frames;
    }

    let mut create = Vec::new();
    string(&mut create, OBJECTIVE);
    create.push(0);
    component(&mut create, title);
    create.extend([0, 1, 0]); // Integer render type, blank number format.
    frames.push((109, create));
    for (index, line) in lines.iter().take(15).enumerate() {
        let mut data = Vec::new();
        string(&mut data, &format!("obsidian-{index}"));
        string(&mut data, OBJECTIVE);
        data.extend([15 - index as u8, 1]);
        component(&mut data, line);
        data.push(0);
        frames.push((113, data));
    }
    let mut display = vec![1]; // Sidebar.
    string(&mut display, OBJECTIVE);
    frames.push((101, display));
    frames
}

/// Read-only menu. Update the chest slots individually so the client's
/// shared player inventory isn't replaced with empty stacks.
pub fn gui(window: i32, title: &str, items: &[Stack]) -> Vec<Packet> {
    let rows = items.len().div_ceil(9).clamp(1, 6);
    let mut open = Vec::new();
    var(&mut open, window);
    open.push((rows - 1) as u8);
    component(&mut open, title);
    let mut frames = vec![(61, open)];
    for (index, item) in items.iter().take(54).enumerate() {
        if item.is_empty() {
            continue;
        }
        let mut data = Vec::new();
        var(&mut data, window);
        data.push(0);
        data.extend((index as i16).to_be_bytes());
        item.encode(&mut data);
        frames.push((21, data));
    }
    frames
}

pub fn border(radius: f64) -> Packet {
    let mut data = Vec::new();
    for n in [0., 0., radius * 2., radius * 2.] {
        data.extend(n.to_be_bytes());
    }
    data.push(0); // zero interpolation time
    var(&mut data, 29_999_984);
    var(&mut data, 5);
    var(&mut data, 15);
    (45, data)
}

pub fn close(window: i32) -> Packet {
    let mut data = Vec::new();
    var(&mut data, window);
    (18, data)
}

pub fn hit_sound(pos: [f64; 3], crit: bool) -> Packet {
    let mut data = Vec::new();
    // SoundEvent holder uses raw ID + 1; zero denotes an inline definition.
    var(&mut data, if crit { 927 + 1 } else { 930 + 1 });
    data.push(7); // Players
    for coord in pos {
        data.extend(((coord * 8.) as i32).to_be_bytes());
    }
    data.extend(0.9f32.to_be_bytes());
    data.extend(1f32.to_be_bytes());
    data.extend(0i64.to_be_bytes());
    (120, data)
}

pub fn crit_particles([x, y, z]: [f64; 3]) -> Packet {
    let mut data = vec![13, 0, 0];
    data.extend([x, y + 1., z].into_iter().flat_map(f64::to_be_bytes));
    data.extend(
        [0.3f32, 0.45, 0.3, 0.12, 0.12, 0.12]
            .into_iter()
            .flat_map(f32::to_be_bytes),
    );
    data.extend([12, 0]);
    (49, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Item;
    #[test]
    fn text_is_modified_utf8_and_never_cut_mid_character() {
        assert_eq!(
            chat("\0😀").1,
            [8, 0, 8, 192, 128, 237, 160, 189, 237, 184, 128, 0]
        );
        assert_eq!(actionbar(&("a".repeat(65534) + "😀")).1.len(), 65537);
        assert_eq!(tab("A", "B").1, [8, 0, 1, 65, 8, 0, 1, 66]);
    }
    #[test]
    fn sidebar_and_gui_are_bounded() {
        let frames = scoreboard("Arena", &vec!["player".into(); 21]);
        assert_eq!(frames.len(), 18);
        assert_ne!(frames[2], frames[3]);
        assert_eq!(scoreboard("", &[]).len(), 1);
        assert_eq!(bossbar("", 0.).len(), 1);
        let menu = gui(2, "Menu", &[Stack::new(Item::Stone, 1); 70]);
        assert_eq!(menu.len(), 55);
        assert_eq!(&menu[0].1[..2], &[2, 5]);
        assert_eq!(&menu[54].1[..4], &[2, 0, 0, 53]);
        assert_eq!(close(2), (18, vec![2]));
    }
    #[test]
    fn xp_and_combat_payloads() {
        assert_eq!(xp(f32::NAN, -1, 300).1, [0, 0, 0, 0, 0, 172, 2]);
        assert_eq!(death(5, "L").1, [5, 8, 0, 1, 76]);
        assert_eq!(respawn().1.len(), 28);
        assert_eq!(crit_particles([0.; 3]).1.len(), 53);
        assert_eq!(hit_sound([0.; 3], true).1.len(), 31);
        assert_eq!(title("A", "B")[2].0, 117);
    }
}
