//! Practice presentation. Virtual guides are private to each lobby viewer.
use super::{Player, Runtime, practice};
use crate::{
    physics, players as p,
    stack::{Item, Stack},
    ui,
    wire::{Packet, bytes, int, invalid, var},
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
        command: "profile",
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
    next_click: u64,
    board: Vec<String>,
    header: String,
    rows: HashMap<i32, Row>,
}

#[derive(Clone, PartialEq, Eq)]
struct Row {
    uuid: [u8; 16],
    ping: i32,
    label: String,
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
        let frames = ui::scoreboard("OBSIDIAN   •   PRACTICE", &lines);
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

fn status(a: &Player, rt: &Runtime) -> &'static str {
    if a.spectating {
        "Zuschauer"
    } else if rt.practice.fighting(a.id) {
        "Im Duell"
    } else if rt.practice.arena(a.id).is_some() {
        "Countdown"
    } else if rt.practice.queued(a.id) {
        "In Queue"
    } else if a.world == "lobby" {
        "Lobby"
    } else {
        "Online"
    }
}

pub(super) fn tick(players: &mut [Player], rt: &Runtime) {
    if !rt.cfg.practice.enabled || !rt.practice_time.is_multiple_of(20) || players.is_empty() {
        return;
    }
    // One rating lookup per player per refresh, never one per viewer.
    let rows: Vec<_> = players
        .iter()
        .map(|a| {
            let elo = rt
                .ratings
                .as_ref()
                .map_or(1000, |db| db.elo(&a.key(), Kit::Classic));
            let ping = a.latency.min(i32::MAX as u64) as i32;
            let label = format!(
                "{}  •  {}  •  {elo} Elo  •  {ping} ms",
                a.name,
                status(a, rt)
            );
            (
                elo,
                Row {
                    uuid: a.uuid,
                    ping,
                    label,
                },
            )
        })
        .collect();
    let (queue, _) = rt.practice.counts(Kit::Classic, true);
    for i in 0..players.len() {
        let viewer = &players[i];
        if viewer.closed || !viewer.ready || viewer.dead || viewer.pending {
            continue;
        }
        let lobby = viewer.world == "lobby" && rt.cfg.lobby();
        let private = lobby && viewer.hidden;
        let visible: Vec<_> = players
            .iter()
            .enumerate()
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
        let caption = if lobby {
            "Astral Court"
        } else if active {
            "Practice"
        } else {
            "Obsidian"
        };
        let header = format!("{caption}   •   {} sichtbar", visible.len());
        if header != a.hud.header {
            a.emit(ui::tab(&header, "Classic Elo   •   /obsidian profile"));
            a.hud.header = header;
        }
        if a.hud.rows.len() != visible.len()
            || visible.iter().any(|(id, _)| !a.hud.rows.contains_key(id))
        {
            let ids: std::collections::HashSet<_> = visible.iter().map(|(id, _)| *id).collect();
            a.hud.rows.retain(|id, _| ids.contains(id));
        }
        let mut changed = Vec::new();
        for (id, row) in visible {
            if a.hud.rows.get(&id) != Some(row) {
                changed.push(row);
                a.hud.rows.insert(id, row.clone());
            }
        }
        if !changed.is_empty() {
            a.emit(tab_update(&changed));
        }
        let elo = rows[i].0;
        let lines = if a.spectating {
            vec!["Zuschauermodus".into(), format!("Ping   {} ms", a.latency)]
        } else if lobby {
            vec![
                a.name.clone(),
                format!("Classic   {elo} Elo"),
                format!("Ping   {} ms", a.latency),
                String::new(),
                if a.hidden {
                    "Spieler ausgeblendet".into()
                } else {
                    format!("Classic Ranked   {queue} warten")
                },
                if rt.practice.queued(a.id) {
                    "In Queue   /obsidian leave".into()
                } else {
                    "Spielen   /obsidian menu".into()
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
                format!("Leben   {:.1} HP", a.hp),
                format!("Ping   {} ms", a.latency),
                format!("Classic   {elo} Elo"),
            ]
        } else {
            vec![]
        };
        update_board(a, lines);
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
