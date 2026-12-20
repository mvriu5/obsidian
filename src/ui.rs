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
    nbt_string(out, text);
}

fn nbt_string(out: &mut Vec<u8>, text: &str) {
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

/// Player text is always literal. Never feed player messages to the renderer
/// for server notices or derive click actions from the displayed message.
fn literal(value: &str) -> std::borrow::Cow<'_, str> {
    let unsafe_char =
        |c: char| c.is_control() || matches!(c,'§'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}');
    if value.contains(unsafe_char) {
        value.replace(unsafe_char, " ").into()
    } else {
        value.into()
    }
}
pub fn player_chat(badge: &'static str, name: &str, text: &str) -> Packet {
    chat(&format!(
        "{badge}§b{} §8› §f{}",
        literal(name),
        literal(text)
    ))
}
pub fn private_chat(name: &str, outgoing: bool, text: &str) -> Packet {
    let name = literal(name);
    let pair = if outgoing {
        format!("§7Du §8→ §b{name}")
    } else {
        format!("§b{name} §8→ §7Du")
    };
    chat(&format!("§dPrivat §8┃ {pair} §8› §f{}", literal(text)))
}
pub fn party_chat(name: &str, text: &str) -> Packet {
    chat(&format!(
        "§6Party §8┃ §e{} §8› §f{}",
        literal(name),
        literal(text)
    ))
}

const PREFIX: &str = "§d§l◆ §8┃ ";

fn notice_color(text: &str) -> &'static str {
    let begins = |prefixes: &[&str]| prefixes.iter().any(|&p| text.starts_with(p));
    if begins(&["Du hast gewonnen", "Los!"]) {
        "§a§l"
    } else if begins(&[
        "Du hast verloren",
        "Kein",
        "Du wartest bereits",
        "Fehler",
        "Ungültig",
        "Gesperrt",
        "Stummgeschaltet",
        "Verlasse zuerst",
        "Niederlage",
        "Spieler nicht online",
        "Du bist in keiner",
        "[Report",
    ]) || text.ends_with("nicht verfügbar.")
        || text.starts_with('-') && text.ends_with(" Elo")
    {
        "§c"
    } else if begins(&[
        "Warteschlange",
        "Start in",
        "Unentschieden",
        "Noch kein",
        "Anfragen",
        "Replay wird",
        "#1 ",
    ]) {
        "§e"
    } else if begins(&[
        "Gespeichert",
        "Anfrage gesendet",
        "Freundschaft bestätigt",
        "Sieg",
    ]) || text.starts_with('+') && text.ends_with(" Elo")
    {
        "§a"
    } else if begins(&[
        "/",
        "Freunde",
        "Profil",
        "Replay",
        "Einstellungen",
        "Entwicklung",
        "Statistik",
        "Party",
        "Duell",
    ]) {
        "§b"
    } else if begins(&["Ankündigung", "Practice", "Titel"]) {
        "§d§l"
    } else if text.contains(" Treffer") || text.ends_with(" Elo") || text.starts_with('#') {
        "§f"
    } else {
        "§7"
    }
}

/// Keep one stable server marker. Only style spans delimited by spaced
/// separators so that syntax such as /friend add|accept remains intact.
pub fn notice(text: &str) -> Packet {
    let mut out = String::with_capacity(text.len() + 48);
    out.push_str(PREFIX);
    for (i, line) in text.lines().enumerate() {
        if i != 0 {
            out.push_str("\n§8  └ §r");
        }
        let line = line.replace(" • ", " · ");
        for (j, group) in line.split(" | ").enumerate() {
            if j != 0 {
                out.push_str(" §8┃ ");
            }
            for (k, part) in group.split(" · ").enumerate() {
                if k != 0 {
                    out.push_str(" §8• ");
                }
                let color = notice_color(part);
                out.push_str(if color == "§7" && (j != 0 || k != 0) {
                    "§f"
                } else {
                    color
                });
                out.push_str(part);
            }
        }
    }
    chat(&out)
}

fn field(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(8);
    nbt_string(out, name);
    nbt_string(out, value);
}

/// Protocol 779 uses a network NBT compound. Only the two child components
/// are clickable. The sender must be a single valid Java username.
pub fn invitation(text: &str, name: &str) -> Packet {
    if !(1..=16).contains(&name.len())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return notice(&literal(text));
    }
    let mut out = vec![10];
    field(&mut out, "text", &format!("{PREFIX}§f{}", literal(text)));
    out.push(9);
    nbt_string(&mut out, "extra");
    out.push(10);
    out.extend(2_i32.to_be_bytes());
    for (caption, color, command) in [
        ("  [Annehmen]", "green", "accept"),
        ("  [Ablehnen]", "red", "deny"),
    ] {
        field(&mut out, "text", caption);
        field(&mut out, "color", color);
        out.push(10);
        nbt_string(&mut out, "click_event");
        field(&mut out, "action", "run_command");
        field(&mut out, "command", &format!("/duel {command} {name}"));
        out.extend([0, 0]); // click_event, then child
    }
    out.extend([0, 0]); // root, then overlay=false
    (125, out)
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
    timed_title(title, subtitle, [5, 40, 10])
}
pub fn countdown(left: u8, kit: &str) -> Vec<Packet> {
    let (title, dots) = match left {
        3 => ("§c§l3", "§c◆ §8◇ ◇"),
        2 => ("§6§l2", "§6◆ ◆ §8◇"),
        1 => ("§e§l1", "§e◆ ◆ ◆"),
        _ => return timed_title("§a§lLOS!", "", [0, 6, 6]),
    };
    timed_title(
        title,
        &format!("§f{}    {dots}", kit.to_uppercase()),
        [2, 12, 5],
    )
}
fn timed_title(title: &str, subtitle: &str, timing: [i32; 3]) -> Vec<Packet> {
    let ticks = timing.into_iter().flat_map(i32::to_be_bytes).collect();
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

/// Raw minecraft:sound_event registry IDs in Java Edition 26.4.1.
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum Sound {
    Equip = 48,
    ArrowHit = 65,
    Bow = 67,
    Egg = 404,
    Teleport = 431,
    Pearl = 436,
    Reel = 471,
    Splash = 472,
    Cast = 473,
    Drink = 499,
    Eat = 500,
    Extinguish = 502,
    Break = 653,
    Pickup = 654,
    Crit = 927,
    Knockback = 928,
    Hit = 930,
    Burp = 935,
    Death = 936,
    Hurt = 937,
    LevelUp = 942,
    Block = 1006,
    ShieldBreak = 1007,
    Snowball = 1081,
    PotionThrow = 1092,
    StoneBreak = 1432,
    WoodStep = 1418,
    GravelStep = 1423,
    GrassStep = 1428,
    Step = 1433,
    MetalStep = 1438,
    GlassStep = 1443,
    WoolStep = 1448,
    SandStep = 1453,
    SnowStep = 1458,
    StonePlace = 1434,
}

pub fn step(material: Option<crate::stack::Item>) -> Sound {
    use Sound::*;
    let Some(item) = material else { return Step };
    match item.name() {
        "grass_block" | "oak_leaves" | "hay_block" | "slime_block" => GrassStep,
        "dirt" | "gravel" | "coarse_dirt" => GravelStep,
        "sand" | "soul_sand" => SandStep,
        "snow" | "snow_block" => SnowStep,
        "glass" | "ice" | "blue_ice" | "packed_ice" => GlassStep,
        "iron_block" | "gold_block" | "copper_block" | "iron_bars" | "anvil" => MetalStep,
        "crafting_table" | "chest" | "ladder" => WoodStep,
        s if s.ends_with("_wool") => WoolStep,
        s if s.starts_with("oak_") || s.ends_with("_log") || s.ends_with("_planks") => WoodStep,
        _ => Step,
    }
}

pub fn sound(pos: [f64; 3], cue: Sound) -> Packet {
    use Sound::*;
    // Keep frequent effects softer than the combat and death cues.
    let (volume, pitch): (f32, f32) = match cue {
        WoodStep | GravelStep | GrassStep | MetalStep | GlassStep | WoolStep | SandStep
        | SnowStep | Step => (0.15, 1.0),
        StoneBreak | StonePlace => (0.8, 0.9),
        Equip | Eat | Drink | Burp => (0.5, 1.0),
        Pickup => (0.2, 1.8),
        LevelUp => (0.5, 1.0),
        Bow | ArrowHit => (0.85, 1.0),
        Cast | Egg | Pearl | Snowball | PotionThrow => (0.55, 0.65),
        Reel | Splash => (0.5, 1.1),
        Block | Break | ShieldBreak => (0.75, 0.95),
        Extinguish | Teleport => (0.8, 1.0),
        Hurt => (0.7, 1.0),
        Death => (1., 1.),
        Crit | Hit | Knockback => (0.9, 1.),
    };
    let mut data = Vec::with_capacity(31);
    // A reference uses ID + 1. A zero holder would require an inline sound.
    var(&mut data, cue as i32 + 1);
    data.push(match cue {
        StoneBreak | StonePlace => 4, // Blocks
        _ => 7,                       // Players
    });
    for coord in pos {
        data.extend(((coord * 8.) as i32).to_be_bytes());
    }
    data.extend(volume.to_be_bytes());
    data.extend(pitch.to_be_bytes());
    // All recipients of this event get the same client-side sample choice.
    data.extend(rand::random::<i64>().to_be_bytes());
    (120, data)
}

pub fn hit_sound(pos: [f64; 3], crit: bool) -> Packet {
    sound(pos, if crit { Sound::Crit } else { Sound::Hit })
}

#[derive(Clone, Copy, Debug)]
pub enum Effect {
    Damage,
    Death,
    Heal,
    Portal,
    Splash,
    Smoke,
    Poison,
    Spark,
    Cloud,
    Critical,
}

/// One bounded burst centered on the caller's exact world coordinates.
pub fn particles(pos: [f64; 3], effect: Effect) -> Packet {
    use Effect::*;
    let (id, count, radius, height, speed) = match effect {
        Damage => (14, 3, 0.2, 0.2, 0.04),
        Death => (69, 16, 0.35, 0.55, 0.05),
        Heal => (56, 4, 0.25, 0.2, 0.02),
        Portal => (70, 18, 0.4, 0.65, 0.35),
        Splash => (80, 14, 0.45, 0.15, 0.1),
        Smoke => (72, 6, 0.16, 0.25, 0.04),
        Poison => (81, 8, 0.28, 0.45, 0.04),
        Spark => (25, 6, 0.22, 0.22, 0.09),
        Cloud => (11, 5, 0.25, 0.07, 0.03),
        Critical => (13, 12, 0.3, 0.45, 0.12),
    };
    crate::visuals::simple_particles(id, pos, [radius, height, radius], [speed; 3], count)
}

pub fn crit_particles([x, y, z]: [f64; 3]) -> Packet {
    particles([x, y + 1., z], Effect::Critical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Item;

    #[test]
    fn sound_holders_coordinates_and_categories() {
        use crate::wire::{bytes, int};
        use Sound::*;
        for cue in [
            Equip,
            Break,
            Step,
            Drink,
            Eat,
            Burp,
            Bow,
            ArrowHit,
            Cast,
            Reel,
            Death,
            Hurt,
            Block,
            ShieldBreak,
            Pearl,
            Snowball,
            Egg,
            PotionThrow,
            Pickup,
            LevelUp,
            Extinguish,
            Knockback,
            Teleport,
            Splash,
            StonePlace,
            StoneBreak,
            Crit,
            Hit,
        ] {
            let (id, payload) = sound([-0.25, 64.125, 3.99], cue);
            assert_eq!(id, 120);
            let mut reader = payload.as_slice();
            assert_eq!(int(&mut reader).unwrap(), cue as i32 + 1);
            let category = if matches!(cue, StonePlace | StoneBreak) {
                4
            } else {
                7
            };
            assert_eq!(int(&mut reader).unwrap(), category);
            for expected in [-2, 513, 31] {
                assert_eq!(i32::from_be_bytes(bytes(&mut reader).unwrap()), expected);
            }
            for _ in 0..2 {
                let value = f32::from_be_bytes(bytes(&mut reader).unwrap());
                assert!(value > 0. && value <= 2.);
            }
            assert_eq!(reader.len(), 8); // Sample seed
        }
    }

    #[test]
    fn bursts_match_simple_particle_layout_and_respect_limits() {
        use Effect::*;
        for (effect, raw) in [
            (Damage, 14),
            (Death, 69),
            (Heal, 56),
            (Portal, 70),
            (Splash, 80),
            (Smoke, 72),
            (Poison, 81),
            (Spark, 25),
            (Cloud, 11),
            (Critical, 13),
        ] {
            let (id, data) = particles([-3., 63.5, 1.], effect);
            assert_eq!(id, 49);
            assert_eq!(data.len(), 53);
            assert_eq!(&data[0..3], &[raw, 0, 0]);
            assert_eq!(&data[11..19], &63.5f64.to_be_bytes());
            assert!((1..=20).contains(&data[51]));
            assert_eq!(data[52], 0);
        }
    }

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
    fn chat_keeps_user_commands_and_markup_literal() {
        let payload = "§c\n/duel accept Steve · click_event";
        for (_, data) in [
            player_chat("", "Alex", payload),
            private_chat("Alex", true, payload),
            party_chat("Alex", payload),
            invitation("Anfrage", "Alex\n/stop"),
        ] {
            assert_eq!(data[0], 8);
            let body = std::str::from_utf8(&data[3..data.len() - 1]).unwrap();
            assert!(!body.contains("§c"));
            assert!(!body.contains('\n'));
            assert!(!body.contains("run_command"));
        }
    }

    #[test]
    fn duel_buttons_only_target_the_validated_player() {
        let (id, data) = invitation("Alex fordert dich heraus (Classic) · 30 s", "Alex_3");
        assert_eq!(id, 125);
        assert!(data.starts_with(b"\x0a\x08\x00\x04text"));
        assert!(data.ends_with(&[0, 0, 0, 0]));
        let bytes = String::from_utf8_lossy(&data);
        assert_eq!(bytes.matches("click_event").count(), 2);
        assert_eq!(bytes.matches("run_command").count(), 2);
        assert!(bytes.contains("/duel accept Alex_3"));
        assert!(bytes.contains("/duel deny Alex_3"));
    }

    #[test]
    fn formatted_notice_keeps_overlay_off() {
        let (id, data) = notice("Du hast gewonnen!");
        assert_eq!(id, 125);
        assert_eq!(data.last(), Some(&0));
        assert_eq!(
            std::str::from_utf8(&data[3..data.len() - 1]).unwrap(),
            "§d§l◆ §8┃ §a§lDu hast gewonnen!"
        );
    }
    #[test]
    fn countdown_fades_before_the_next_title() {
        for left in 0..=3 {
            let frames = countdown(left, "classic");
            assert_eq!(
                frames.iter().map(|p| p.0).collect::<Vec<_>>(),
                [118, 115, 117]
            );
            let total: i32 = frames[0]
                .1
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(i32::from_be_bytes)
                .sum();
            assert!(total > 0 && total < 20);
        }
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
