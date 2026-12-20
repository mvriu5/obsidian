//! Practice presentation. Virtual guides are private to each lobby viewer.
use super::{Player, Runtime, practice, practice_ui};
use crate::{
    physics, players as p,
    stack::{Item, Stack},
    ui,
    wire::{Packet, bytes, int, invalid, string, var},
};
use obsidian_practice::{Kit, MAPS};
use std::{collections::HashMap, io};

struct Guide {
    id: i32,
    name: &'static str,
    pos: [f64; 3],
    yaw: f32,
    held: Item,
    command: &'static str,
}

static GUIDES: [Guide; 3] = [
    Guide {
        id: 1_940_000_001,
        name: "Practice",
        pos: [0.5, 92., -14.5],
        yaw: 180.,
        held: Item::DiamondSword,
        command: "menu",
    },
    Guide {
        id: 1_940_000_002,
        name: "Rangliste",
        pos: [-2.5, 92., -15.5],
        yaw: -124.,
        held: Item::GoldIngot,
        command: "top classic",
    },
    Guide {
        id: 1_940_000_003,
        name: "Profil",
        pos: [3.5, 92., -15.5],
        yaw: 124.,
        held: Item::Book,
        command: "menu profile",
    },
];

impl Guide {
    fn uuid(&self) -> [u8; 16] {
        let mut uuid = *b"Obsidian-Guides!";
        uuid[6] = 0x43;
        uuid[8] = 0x87;
        uuid[12..].copy_from_slice(&self.id.to_be_bytes());
        uuid
    }

    fn show(&self) -> Vec<Packet> {
        let mut packets = p::spawn_with(self.id, self.uuid(), self.name, self.pos, &[]);
        // ADD_PLAYER + UPDATE_GAME_MODE + UPDATE_LISTED. Keep the profile
        // available for the skin while excluding it from the real roster.
        *packets[0].1.last_mut().expect("listed flag") = 0;
        packets.extend(p::movement(self.id, self.pos, self.yaw, 0., true));
        let mut gear = Vec::new();
        var(&mut gear, self.id);
        gear.push(0);
        Stack::new(self.held, 1).encode(&mut gear);
        packets.push((105, gear));
        packets
    }
}

#[derive(Default)]
pub(super) struct Hud {
    guides: bool,
    pub(super) stats: Option<(Kit, u64, i32, u32)>,
    labels: [String; 6],
    portal: Option<usize>,
    next_click: u64,
    board: Vec<String>,
    header: String,
    rows: HashMap<i32, Row>,
}

const DISPLAY_BASE: i32 = 1_940_000_100;
const PORTALS: [([f64; 3], &str, &str); 3] = [
    ([-3.5, 92., -9.5], "Freunde", "menu friends"),
    ([4.5, 92., -9.5], "Einstellungen", "menu settings"),
    ([0.5, 92., 12.5], "Practice", "menu"),
];

fn display(pos: [f64; 3], id: i32) -> Packet {
    let mut data = Vec::new();
    var(&mut data, id);
    let mut uuid = *b"Obsidian-Labels!";
    uuid[6] = 0x42;
    uuid[8] = 0x8a;
    uuid[12..].copy_from_slice(&id.to_be_bytes());
    data.extend(uuid);
    var(&mut data, 137); // minecraft:text_display
    data.extend(pos.into_iter().flat_map(f64::to_be_bytes));
    data.extend([0; 5]);
    (1, data)
}

fn caption(id: i32, text: &str) -> Packet {
    let mut data = Vec::new();
    var(&mut data, id);
    // Billboard center and a trusted text component. Shadow with a
    // translucent background keeps the label legible in bright sunlight.
    data.extend([15, 0, 3, 23, 5]);
    data.extend(ui::actionbar(text).1);
    data.extend([27, 0, 1, 255]);
    (102, data)
}

fn label(a: &mut Player, index: usize, pos: [f64; 3], text: String) {
    let id = DISPLAY_BASE + index as i32;
    if a.hud.labels[index].is_empty() {
        a.emit(display(pos, id));
    }
    if a.hud.labels[index] != text {
        a.emit(caption(id, &text));
        a.hud.labels[index] = text;
    }
}

fn inside(pos: [f64; 3], center: [f64; 3]) -> bool {
    (pos[1] - center[1]).abs() < 1.8 && (pos[0] - center[0]).hypot(pos[2] - center[2]) < 1.25
}

fn portals(players: &mut [Player], rt: &mut Runtime) {
    if !rt.cfg.lobby() {
        return;
    }
    for i in 0..players.len() {
        let a = &mut players[i];
        if a.world != "lobby"
            || !a.ready
            || a.closed
            || a.pending
            || a.spectating
            || a.dead
            || !a.social.portals
        {
            continue;
        }
        let zone = PORTALS
            .iter()
            .position(|(center, ..)| inside(a.pos, *center));
        if zone == a.hud.portal {
            continue;
        }
        a.hud.portal = zone;
        if let Some(index) = zone
            && !rt.practice.queued(a.id)
            && !practice_ui::opened(a)
            && a.menu == 0
            && a.container.is_none()
            && !a.inventory.is_open()
        {
            let actor = a.id;
            a.emit(ui::sound(a.pos, ui::Sound::Pickup));
            practice::command(players, rt, actor, PORTALS[index].2);
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Row {
    uuid: [u8; 16],
    ping: i32,
    label: String,
    badge: Option<(&'static str, String)>,
}

// Protocol 779 uses three text components, visibility, collision,
// optional colour and friendly-fire flags. Only create carries members.
fn team(id: i32, old: bool, badge: Option<&(&str, String)>) -> Packet {
    let mut data = Vec::new();
    string(&mut data, &format!("obs{id}"));
    if let Some((prefix, name)) = badge {
        data.push(if old { 2 } else { 0 });
        for text in ["Obsidian", *prefix, ""] {
            data.extend(ui::actionbar(text).1);
        }
        data.extend([0, 0, 0, 1]);
        if !old {
            data.push(1);
            string(&mut data, name);
        }
    } else {
        data.push(1);
    }
    (112, data)
}

/// One player-info packet updates the latency meter and name together.
fn tab_update(rows: &[&Row]) -> Packet {
    let mut data = vec![0x30];
    var(&mut data, rows.len() as i32);
    for row in rows {
        data.extend(row.uuid);
        var(&mut data, row.ping);
        data.push(1);
        data.extend(ui::actionbar(&row.label).1); // Anonymous component
    }
    (72, data)
}

fn update_board(a: &mut Player, lines: Vec<String>) {
    if lines == a.hud.board {
        return;
    }
    if lines.is_empty() {
        a.batch(ui::scoreboard("", &[]));
    } else {
        let frames = ui::scoreboard("§d§lOBSIDIAN §8┃ §fPractice", &lines);
        if lines.len() == a.hud.board.len() {
            // Same objective and owners. Send only score entries that changed.
            for (index, packet) in frames.into_iter().filter(|p| p.0 == 113).enumerate() {
                if lines[index] != a.hud.board[index] {
                    a.emit(packet);
                }
            }
        } else {
            a.batch(frames);
        }
    }
    a.hud.board = lines;
}

pub(super) fn clear(a: &mut Player) {
    let old = std::mem::take(&mut a.hud);
    for (id, row) in old.rows {
        if row.badge.is_some() {
            a.emit(team(id, true, None));
        }
    }
    if !old.labels[0].is_empty() {
        let mut ids = Vec::new();
        var(
            &mut ids,
            old.labels.iter().filter(|s| !s.is_empty()).count() as i32,
        );
        for (index, text) in old.labels.iter().enumerate() {
            if !text.is_empty() {
                var(&mut ids, DISPLAY_BASE + index as i32);
            }
        }
        a.emit((79, ids));
    }
    if old.guides {
        for guide in &GUIDES {
            a.batch(p::remove(guide.id, guide.uuid()));
        }
    }
    if !old.board.is_empty() {
        a.batch(ui::scoreboard("", &[]));
    }
    if !old.header.is_empty() {
        a.emit(ui::tab("", ""));
    }
}

fn kit_title(kit: Kit) -> &'static str {
    match kit {
        Kit::Classic => "Classic",
        Kit::NoDebuff => "NoDebuff",
        Kit::Combo => "Combo",
        Kit::BuildUhc => "BuildUHC",
        Kit::Boxing => "Boxing",
        Kit::Sumo => "Sumo",
        Kit::Soup => "Soup",
        Kit::Gapple => "Gapple",
        Kit::BedFight => "BedFight",
        Kit::FireballFight => "FireballFight",
        Kit::PearlFight => "PearlFight",
        Kit::Archer => "Archer",
        Kit::Bridge => "Bridge",
        Kit::StickFight => "StickFight",
    }
}

fn status(a: &Player, rt: &Runtime) -> &'static str {
    if a.spectating {
        "Zuschauer"
    } else if rt.practice.fighting(a.id) {
        "Im Duell"
    } else if rt.practice.arena(a.id).is_some() {
        "Countdown"
    } else if rt.practice.queued(a.id) {
        "Warteschlange"
    } else if a.world == "lobby" {
        "Lobby"
    } else {
        "Online"
    }
}

pub(super) fn tick(players: &mut [Player], rt: &mut Runtime) {
    if rt.practice_time.is_multiple_of(4) {
        let waiting: std::collections::HashSet<_> =
            rt.practice.queued_players().map(|(id, _, _)| id).collect();
        for p in players
            .iter_mut()
            .filter(|p| p.ready && !p.closed && p.world == "lobby")
        {
            practice_ui::update_queue(p, rt, waiting.contains(&p.id));
        }
        portals(players, rt);
    }
    if !rt.cfg.practice.enabled || !rt.practice_time.is_multiple_of(20) || players.is_empty() {
        return;
    }
    // The local ratings store invalidates snapshots only after a committed change.
    let rows: Vec<_> = players
        .iter_mut()
        .map(|a| {
            let kit = rt.practice.kit(a.id).unwrap_or(Kit::Classic);
            if let Some(db) = rt.ratings.as_ref()
                && a.hud
                    .stats
                    .is_none_or(|(k, rev, _, _)| k != kit || rev != db.revision())
            {
                a.hud.stats = db
                    .hud_stats(&a.key(), kit)
                    .map(|(elo, games)| (kit, db.revision(), elo, games));
            }
            let elo = a.hud.stats.map_or(1000, |v| v.2);
            let ping = a.latency.min(i32::MAX as u64) as i32;
            let tag = super::social::tag(a.social);
            let label = format!(
                "{tag}§f{}  §8┃  §d{}  §8•  §7{} §6{elo} Elo  §8•  {}{ping} ms",
                a.name,
                status(a, rt),
                kit_title(kit),
                if ping < 65 {
                    "§a"
                } else if ping < 125 {
                    "§e"
                } else {
                    "§c"
                }
            );
            (
                elo,
                Row {
                    badge: (!tag.is_empty()).then(|| (tag, a.name.clone())),
                    uuid: a.uuid,
                    ping,
                    label,
                },
            )
        })
        .collect();
    let (queue, playing) = rt.practice.totals();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, p) in players.iter().enumerate() {
        if let Some(indices) = groups.get_mut(&p.world) {
            indices.push(i)
        } else {
            groups.insert(p.world.clone(), vec![i]);
        }
    }
    let ranking = if players
        .iter()
        .any(|a| a.world == "lobby" && a.ready && !a.closed)
    {
        rt.ratings
            .as_ref()
            .map(|db| db.leaderboard())
            .unwrap_or_default()
    } else {
        ""
    };
    for i in 0..players.len() {
        let viewer = &players[i];
        if viewer.closed || !viewer.ready || viewer.dead || viewer.pending {
            continue;
        }
        let lobby = viewer.world == "lobby" && rt.cfg.lobby();
        let private = lobby && viewer.hidden || viewer.spectating;
        let candidates = if private {
            std::slice::from_ref(&i)
        } else {
            groups[&viewer.world].as_slice()
        };
        let visible: Vec<_> = candidates
            .iter()
            .map(|&j| (j, &players[j]))
            .filter(|(j, b)| {
                i == *j
                    || (!private
                        && !b.spectating
                        && b.ready
                        && !b.closed
                        && viewer.world == b.world
                        && viewer.sees(b))
            })
            .map(|(j, b)| (b.id, &rows[j].1))
            .collect();
        let a = &mut players[i];
        if lobby && !a.spectating && !a.hud.guides {
            for guide in &GUIDES {
                a.batch(guide.show());
            }
            a.hud.guides = true;
        }
        let active = rt.practice.arena(a.id).is_some();
        let kit = rt.practice.kit(a.id).unwrap_or(Kit::Classic);
        let elo = rows[i].0;
        if lobby && !a.spectating {
            let games = a.hud.stats.map_or(0, |v| v.3);
            for (index, text) in [
                format!("§e{queue} §7warten  §8•  §b{playing} §7spielen"),
                format!("§6§lClassic Top 3\n§f{ranking}"),
                format!(
                    "§f{}  §8•  §6{elo} Elo\n§b{games} §7Ranglistenspiele",
                    kit_title(kit)
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let [x, y, z] = GUIDES[index].pos;
                label(a, index, [x, y + 2.55, z], text);
            }
            for (index, ([x, y, z], name, _)) in PORTALS.iter().copied().enumerate() {
                if a.social.portals {
                    label(
                        a,
                        index + 3,
                        [x, y + 1.85, z],
                        format!("§d◇  §f{name}  §d◇"),
                    );
                    if a.social.particles && (a.pos[0] - x).hypot(a.pos[2] - z) < 24. {
                        a.emit(ui::particles([x, y + 0.65, z], ui::Effect::Portal));
                    }
                } else if !a.hud.labels[index + 3].is_empty() {
                    let mut remove = vec![1];
                    var(&mut remove, DISPLAY_BASE + index as i32 + 3);
                    a.emit((79, remove));
                    a.hud.labels[index + 3].clear();
                }
            }
        }
        let caption = if lobby {
            "Astral Court"
        } else if active {
            "Practice"
        } else {
            "Obsidian"
        };
        let header = format!(
            "\n§d§lO B S I D I A N  §8┃  §f{caption}\n§b{} §7sichtbar\n",
            visible.len()
        );
        if header != a.hud.header {
            a.emit(ui::tab(
                &header,
                "\n§dProfil §f/profile  §8•  §bFreunde §f/friends  §8•  §eParty §f/party\n",
            ));
            a.hud.header = header;
        }
        if a.hud.rows.len() != visible.len()
            || visible.iter().any(|(id, _)| !a.hud.rows.contains_key(id))
        {
            let ids: std::collections::HashSet<_> = visible.iter().map(|(id, _)| *id).collect();
            let mut removed = Vec::new();
            a.hud.rows.retain(|id, row| {
                let keep = ids.contains(id);
                if !keep && row.badge.is_some() {
                    removed.push(*id);
                }
                keep
            });
            for id in removed {
                a.emit(team(id, true, None));
            }
        }
        let mut changed = Vec::new();
        for (id, row) in visible {
            if a.hud.rows.get(&id) != Some(row) {
                let badge = a.hud.rows.get(&id).and_then(|r| r.badge.as_ref());
                if badge != row.badge.as_ref() {
                    a.emit(team(id, badge.is_some(), row.badge.as_ref()));
                }
                changed.push(row);
                a.hud.rows.insert(id, row.clone());
            }
        }
        if !changed.is_empty() {
            a.emit(tab_update(&changed));
        }
        let lines = if !a.social.scoreboard {
            vec![]
        } else if a.celebrating {
            vec!["Rundenende".into(), "Zurück zur Lobby …".into()]
        } else if a.spectating {
            vec!["Zuschauermodus".into(), format!("Ping   {} ms", a.latency)]
        } else if lobby {
            vec![
                a.name.clone(),
                format!("{}   {elo} Elo", kit_title(kit)),
                format!("Ping   {} ms", a.latency),
                String::new(),
                if a.hidden {
                    "Spieler ausgeblendet".into()
                } else {
                    format!("{queue} warten  •  {playing} spielen")
                },
                if let Some(eta) = rt.practice.eta(a.id, rt.practice_time) {
                    format!("Wartezeit   ca. {eta} s")
                } else {
                    "Spielen   /menu".into()
                },
            ]
        } else if active {
            let map = rt
                .practice
                .map(a.id)
                .and_then(|n| MAPS.get(n))
                .copied()
                .unwrap_or("Arena");
            vec![
                map.into(),
                status(a, rt).into(),
                practice::objective_line(rt, a.id, kit)
                    .unwrap_or_else(|| format!("Leben   {:.1} HP", a.hp)),
                format!("Ping   {} ms", a.latency),
                format!("{}   {elo} Elo", kit_title(kit)),
            ]
        } else {
            vec![]
        };
        let colored = lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                if line.is_empty() {
                    return line;
                }
                if let Some((key, value)) = line.split_once("   ") {
                    let color = match key {
                        "Ping" if a.latency > 120 => "§c",
                        "Ping" => "§a",
                        "Leben" => "§c",
                        "Wartezeit" => "§e",
                        _ => "§b",
                    };
                    format!("§7{key}  {color}{value}")
                } else if i == 0 {
                    format!("§d◆ §f§l{line}")
                } else {
                    format!("§b{line}")
                }
            })
            .collect();
        update_board(a, colored);
    }
}

/// Interact has a hand, a low-precision vector and a secondary-action flag.
/// Never trust that client-provided hit point for reach or line of sight.
fn guide_click(kind: i32, mut body: &[u8]) -> io::Result<Option<(&'static Guide, bool)>> {
    if !matches!(kind, 1 | 26) {
        return Ok(None);
    }
    let id = int(&mut body)?;
    let Some(guide) = GUIDES.iter().find(|npc| npc.id == id) else {
        return Ok(None);
    };
    let mut primary = true;
    if kind == 26 {
        primary = match int(&mut body)? {
            0 => true,
            1 => false,
            _ => return Err(invalid()),
        };
        let [first] = bytes(&mut body)?;
        if first != 0 {
            let _ = bytes::<5>(&mut body)?;
            if first & 4 != 0 {
                let _ = int(&mut body)?;
            }
        }
        if bytes::<1>(&mut body)?[0] > 1 {
            return Err(invalid());
        }
    }
    if !body.is_empty() {
        return Err(invalid());
    }
    Ok(Some((guide, primary)))
}

pub(super) fn interact(
    players: &mut [Player],
    i: usize,
    rt: &mut Runtime,
    kind: i32,
    body: &[u8],
) -> io::Result<bool> {
    let Some((guide, primary)) = guide_click(kind, body)? else {
        return Ok(false);
    };
    let a = &mut players[i];
    if !primary
        || !a.hud.guides
        || a.world != "lobby"
        || a.dead
        || !a.ready
        || a.closed
        || a.pending
        || a.spectating
        || a.menu != 0
        || a.container.is_some()
        || a.inventory.is_open()
        || rt.practice_time < a.hud.next_click
    {
        return Ok(true);
    }
    let stationary = physics::Motion::default();
    if stationary
        .hit(
            &rt.blocks, "lobby", guide.pos, false, a.pos, a.yaw, a.pitch, a.sneak, 3.0, 0, 0,
        )
        .is_ok()
    {
        a.hud.next_click = rt.practice_time + 6;
        let actor = a.id;
        practice::command(players, rt, actor, guide.command);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_team_changes_keep_members() {
        let member = ("★ ", String::from("Alex"));
        let (packet, create) = team(7, false, Some(&member));
        assert_eq!(packet, 112);
        assert!(create.starts_with(b"\x04obs7\x00"));
        assert!(create.ends_with(b"\x00\x00\x00\x01\x01\x04Alex"));
        let update = team(7, true, Some(&member)).1;
        assert!(update.starts_with(b"\x04obs7\x02"));
        assert_eq!(&update[6..], &create[6..create.len() - 6]);
        assert_eq!(team(7, true, None).1, b"\x04obs7\x01");
    }
    #[test]
    fn text_display_frames_cache_and_clear() {
        let (tx, rx) = std::sync::mpsc::sync_channel(10);
        let mut a = Player::new(1, [1; 16], "Alex".into(), tx, [0.; 3]);
        label(&mut a, 0, [1., 92., -1.], "Classic".into());
        let (packet, body) = rx.try_recv().unwrap();
        assert_eq!(packet, 1);
        let mut reader = body.as_slice();
        assert_eq!(int(&mut reader).unwrap(), DISPLAY_BASE);
        let _ = bytes::<16>(&mut reader).unwrap();
        assert_eq!(int(&mut reader).unwrap(), 137);
        let (packet, body) = rx.try_recv().unwrap();
        assert_eq!(packet, 102);
        let mut reader = body.as_slice();
        assert_eq!(int(&mut reader).unwrap(), DISPLAY_BASE);
        assert_eq!(&reader[..6], &[15, 0, 3, 23, 5, 8]);
        assert_eq!(reader.last(), Some(&255));
        label(&mut a, 0, [1., 92., -1.], "Classic".into());
        assert!(rx.try_recv().is_err());
        label(&mut a, 0, [1., 92., -1.], "Sumo".into());
        assert_eq!(rx.try_recv().unwrap().0, 102);
        clear(&mut a);
        assert_eq!(rx.try_recv().unwrap().0, 79);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn portal_areas_leave_the_spawn_clear_and_do_not_overlap() {
        for (center, _, _) in PORTALS {
            assert!(!inside(obsidian_practice::lobby::SPAWN, center));
            assert_eq!(
                PORTALS
                    .iter()
                    .filter(|(other, ..)| inside(center, *other))
                    .count(),
                1
            );
            assert!(!inside([center[0], center[1] + 2., center[2]], center));
        }
    }

    #[test]
    fn guides_do_not_appear_as_online_players() {
        let mut uuids = std::collections::BTreeSet::new();
        for guide in &GUIDES {
            assert!(uuids.insert(guide.uuid()));
            let frames = guide.show();
            assert_eq!(frames[0].0, 72);
            assert_eq!(frames[0].1.last(), Some(&0));
            assert_eq!(frames[1].0, 1);
            assert_eq!(int(&mut frames[1].1.as_slice()).unwrap(), guide.id);
        }
    }

    #[test]
    fn intercept_only_guides_and_validate_click_frames() {
        assert!(guide_click(1, &[7]).unwrap().is_none());
        assert!(guide_click(26, &[7]).unwrap().is_none());
        assert!(guide_click(30, &[]).unwrap().is_none());
        let mut body = Vec::new();
        var(&mut body, GUIDES[0].id);
        let (npc, primary) = guide_click(1, &body).unwrap().unwrap();
        assert!(primary);
        assert_eq!(npc.command, "menu");
        assert!(guide_click(26, &body).is_err());
        let start = body.len();
        body.extend([0, 1, 0, 0, 0, 0, 0, 0]);
        assert!(guide_click(26, &body).unwrap().unwrap().1);
        assert!(guide_click(1, &body).is_err());
        body[start] = 1;
        assert!(!guide_click(26, &body).unwrap().unwrap().1);
        body.pop();
        assert!(guide_click(26, &body).is_err());
    }

    #[test]
    fn latency_and_display_name_share_one_update() {
        let row = Row {
            uuid: [8; 16],
            ping: 130,
            badge: None,
            label: "Alex".into(),
        };
        let (id, body) = tab_update(&[&row]);
        assert_eq!(id, 72);
        assert_eq!(&body[..2], &[0x30, 1]);
        assert_eq!(&body[2..18], &row.uuid);
        assert_eq!(&body[18..], b"\x82\x01\x01\x08\x00\x04Alex");
    }

    #[test]
    fn unchanged_board_sends_nothing_and_one_change_sends_one_score() {
        let (tx, rx) = std::sync::mpsc::sync_channel(16);
        let mut a = Player::new(1, [1; 16], "Alex".into(), tx, [0.; 3]);
        let mut lines = vec!["Classic".into(), "20 HP".into()];
        update_board(&mut a, lines.clone());
        assert_eq!(rx.try_iter().count(), 5);
        update_board(&mut a, lines.clone());
        assert!(rx.try_recv().is_err());
        lines[1] = "17 HP".into();
        update_board(&mut a, lines);
        assert_eq!(rx.try_recv().unwrap().0, 113);
        assert!(rx.try_recv().is_err());
        clear(&mut a);
        assert_eq!(rx.try_recv().unwrap().0, 109);
        clear(&mut a);
        assert!(rx.try_recv().is_err());
    }
}
