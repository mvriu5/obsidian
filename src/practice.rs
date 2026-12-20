//! Adapter for the native Practice plugin. Match inventories never enter player saves.
use super::*;
use crate::settings::PRACTICE_WORLDS as WORLDS;
use obsidian_practice::{Action, Kit};

pub(super) const COMMANDS: [&str; 20] = [
    "practice",
    "kits",
    "queue",
    "duel",
    "accept",
    "deny",
    "leave",
    "menu",
    "editor",
    "challenge",
    "ranked",
    "unranked",
    "rematch",
    "vote",
    "party",
    "profile",
    "history",
    "top",
    "hide",
    "spectate",
];

impl Runtime {
    pub(super) fn commands(&self, admin: bool) -> Vec<String> {
        let mut names = self.plugins.commands(admin);
        if self.cfg.practice.enabled {
            names.extend(COMMANDS.map(str::to_owned));
            names.sort();
            names.dedup();
        }
        names
    }
    pub(super) fn plugin_names(&self) -> Vec<String> {
        let mut names = self.plugins.names();
        if self.cfg.practice.enabled {
            names.push("Practice".into())
        }
        names
    }
}

pub(super) fn setup(rt: &mut Runtime) -> Result<(), String> {
    if !rt.cfg.practice.enabled {
        return Ok(());
    }
    if rt.cfg.lobby() {
        let data = obsidian_practice::lobby::build()
            .into_iter()
            .map(|(pos, name)| {
                crate::blocks::state_id(name)
                    .map(|id| (pos, id))
                    .ok_or_else(|| format!("Unknown lobby block {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        rt.blocks.restore("lobby", &data)?;
        rt.spawns
            .insert("lobby".into(), obsidian_practice::lobby::SPAWN);
        println!("Astral Court | {} blocks", data.len());
    }
    rt.ratings = Some(ratings::Ratings::open()?);
    Ok(())
}
pub(super) struct Round {
    start: u64,
    people: Vec<(i32, String, String)>,
    hits: [u32; 2],
    damage: [f32; 2],
}
pub(super) fn hit(rt: &mut Runtime, id: i32, damage: f32) {
    if let Some(r) = rt.practice.arena(id).and_then(|n| rt.matches.get_mut(&n))
        && r.people.len() == 2
        && let Some(i) = r.people.iter().position(|p| p.0 == id)
    {
        r.hits[i] += 1;
        r.damage[i] += damage.max(0.);
    }
}
fn prepare(rt: &mut Runtime, world: &str, index: usize) -> Result<(), String> {
    let cells = obsidian_practice::maps::build(index)
        .into_iter()
        .map(|(pos, name)| {
            crate::blocks::state_id(name)
                .map(|id| (pos, id))
                .ok_or_else(|| format!("Unknown map block {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    rt.blocks.restore(world, &cells)?;
    rt.worlds.create(world);
    rt.worlds.set_border(world, 48.);
    rt.blocks.protect_arena(world, index);
    rt.spawns.insert(world.into(), [0.5, 65., 0.5]);
    Ok(())
}

pub(super) fn command(players: &mut [Player], rt: &mut Runtime, actor: i32, line: &str) {
    let Some(i) = players.iter().position(|a| a.id == actor) else {
        return;
    };
    let mut parts = line.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("");
    let a = &mut players[i];
    match cmd {
        "menu" | "challenge" | "editor" => return practice_ui::open(players, i, rt, line),
        "profile" | "history" | "top" => {
            let Some(db) = rt.ratings.as_ref() else {
                return;
            };
            let key = a.key();
            let (title, lines) = match cmd {
                "profile" => ("Profil", db.stats(&key)),
                "history" => ("Verlauf", db.history(&key)),
                _ => ("Rangliste", db.top(Kit::parse(arg).unwrap_or(Kit::Classic))),
            };
            a.chat(title);
            for line in lines {
                a.chat(&line)
            }
            return;
        }
        "hide" if a.world == "lobby" => {
            a.hidden = !a.hidden;
            let hidden = a.hidden;
            a.chat(if hidden {
                "Spieler ausgeblendet"
            } else {
                "Spieler sichtbar"
            });
            for j in 0..players.len() {
                let b = &players[j];
                if i != j && b.world == "lobby" && !b.closed && !b.spectating {
                    let packets = if hidden {
                        p::remove(b.id, b.uuid)
                    } else {
                        b.show()
                    };
                    players[i].batch(packets);
                }
            }
            practice_ui::refresh(&mut players[i], rt);
            return;
        }
        "leave" if a.spectating => {
            transfer(players, rt, actor, None);
            return;
        }
        _ => {}
    }
    if a.spectating {
        a.chat("/obsidian leave");
        return;
    }
    if !rt.cfg.pvp {
        a.chat("Practice erfordert aktiviertes PvP.");
        return;
    }
    if cmd == "spectate" && a.before_match.is_none() && rt.practice.arena(actor).is_none() {
        let target = players
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(arg) && !p.closed && !p.spectating)
            .map(|p| p.id);
        if let Some(id) = target
            && let Some(n) = rt.practice.arena(id)
        {
            let actions = rt.practice.disconnect(actor);
            apply(players, rt, actions);
            transfer(players, rt, actor, Some((WORLDS[n], None, 0)));
            rt.plugins.event(20, actor, id, n as i32);
            players[i].chat("Zuschauer | /obsidian leave");
        } else {
            players[i].chat("Kein aktives Match gefunden.");
        }
        return;
    }
    let names = players
        .iter()
        .filter(|a| !a.closed && a.ready && !a.dead && !a.spectating)
        .map(|a| (a.id, a.name.clone()))
        .collect::<Vec<_>>();
    let actions = rt.practice.command(actor, line, &names, rt.practice_time);
    apply(players, rt, actions);
    practice_ui::refresh(&mut players[i], rt);
}
pub(super) fn tick(players: &mut [Player], rt: &mut Runtime) {
    if !rt.cfg.practice.enabled {
        return;
    }
    rt.practice_time += 1;
    for i in 0..players.len() {
        if players[i].dead {
            let actions = rt.practice.death(players[i].id);
            apply(players, rt, actions);
        }
    }
    let actions = rt.practice.tick(rt.practice_time);
    apply(players, rt, actions)
}

pub(super) fn apply(players: &mut [Player], rt: &mut Runtime, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Message(id, text) => {
                if let Some(a) = players.iter_mut().find(|a| a.id == id && !a.closed) {
                    a.chat(&text);
                }
            }
            Action::Start {
                players: ids,
                arena,
                kit,
                map,
                ranked: _,
            } => {
                let world = WORLDS[arena];
                let people = ids
                    .iter()
                    .filter_map(|id| {
                        players
                            .iter()
                            .find(|p| {
                                p.id == *id && !p.closed && !p.dead && p.before_match.is_none()
                            })
                            .map(|p| (p.id, p.key(), p.name.clone()))
                    })
                    .collect::<Vec<_>>();
                if people.len() != ids.len() || prepare(rt, world, map).is_err() {
                    for id in ids {
                        let cancel = rt.practice.disconnect(id);
                        apply(players, rt, cancel);
                    }
                    continue;
                }
                rt.matches.insert(
                    arena,
                    Round {
                        start: rt.practice_time,
                        people,
                        hits: [0; 2],
                        damage: [0.; 2],
                    },
                );
                let (_, reach, base) = rt.rules(world);
                rt.overrides.insert(
                    world.into(),
                    (reach, obsidian_combat::profile(kit.name(), base)),
                );
                for (side, id) in ids.into_iter().enumerate() {
                    transfer(players, rt, id, Some((world, Some(kit), side)));
                    rt.plugins.event(18, id, arena as i32, kit as i32);
                }
            }
            Action::Eliminated(id) => {
                if let Some(i) = players
                    .iter()
                    .position(|a| a.id == id && a.before_match.is_some())
                {
                    players.swap(0, i);
                    let (a, rest) = players.split_first_mut().unwrap();
                    depart(a, rest);
                    a.dead = false;
                    a.hp = 20.;
                    a.clear_items();
                    a.spectating = true;
                    let prev = a.inventory.state_id();
                    a.inventory = Inventory::default();
                    a.inventory.after_swap(prev);
                    a.teleport_facing([0.5, 65., -12.5], 0., 0.);
                    a.emit(a.vitals());
                    a.batch(a.inventory.resume_packets());
                    arrive(a, rest);
                    players.swap(0, i);
                }
            }
            Action::End {
                players: ids,
                arena,
                winner,
                kit,
                ranked,
            } => {
                let world = WORLDS[arena];
                if let Some(r) = rt.matches.remove(&arena)
                    && let [a, b] = r.people.as_slice()
                    && let Some(db) = rt.ratings.as_mut()
                {
                    let win = winner.and_then(|id| r.people.iter().position(|p| p.0 == id));
                    match db.record(
                        kit,
                        ranked,
                        [(&a.1, &a.2), (&b.1, &b.2)],
                        win,
                        rt.practice_time.saturating_sub(r.start),
                        r.hits,
                        r.damage,
                    ) {
                        Ok(delta) => {
                            for (n, p) in r.people.iter().enumerate() {
                                if let Some(a) = players.iter_mut().find(|a| a.id == p.0) {
                                    a.chat(&format!(
                                        "{} Treffer | {:.1} Schaden | {:+} Elo",
                                        r.hits[n], r.damage[n], delta[n]
                                    ));
                                }
                            }
                        }
                        Err(e) => eprintln!("Practice result: {e}"),
                    }
                }
                for id in ids {
                    rt.plugins
                        .event(19, id, winner.unwrap_or(0), i32::from(ranked));
                }
                for i in 0..players.len() {
                    if players[i].world == world {
                        transfer(players, rt, players[i].id, None);
                    }
                }
                rt.projectiles.remove_world(world);
                rt.blocks.remove(world);
                rt.containers.remove(world);
                rt.spawns.remove(world);
                rt.overrides.remove(world);
                rt.worlds.remove(world);
            }
        }
    }
}

fn transfer(
    players: &mut [Player],
    rt: &mut Runtime,
    id: i32,
    entry: Option<(&str, Option<Kit>, usize)>,
) {
    let Some(i) = players.iter().position(|a| a.id == id) else {
        return;
    };
    if entry.is_none() && players[i].before_match.is_none() {
        return;
    }
    players.swap(i, 0);
    let (a, rest) = players.split_first_mut().unwrap();
    practice_ui::clear(a);
    hud::clear(a);
    a.chunks.invalidate();
    let previous = a.inventory.state_id();
    a.spectating = false;
    a.close_workbench(rt);
    a.cancel_use();
    rt.blocks.cancel(id);
    depart(a, rest);
    a.emit(rt.projectiles.hide(&a.world));
    rt.events.extend(rt.projectiles.remove_owner(id));
    a.clear_ui();
    let (pos, yaw, pitch) = if let Some((world, kit, side)) = entry {
        let mut old = Box::new(Player::new(
            id,
            a.uuid,
            a.name.clone(),
            a.out.clone(),
            a.home,
        ));
        old.world = std::mem::replace(&mut a.world, world.into());
        old.inventory = std::mem::replace(
            &mut a.inventory,
            kit.map(Inventory::practice_kit).unwrap_or_default(),
        );
        old.pos = a.pos;
        old.yaw = a.yaw;
        old.pitch = a.pitch;
        old.hp = std::mem::replace(&mut a.hp, 20.);
        old.xp = std::mem::take(&mut a.xp);
        old.items = std::mem::take(&mut a.items);
        a.before_match = Some(old);
        a.clear_items();
        if let Some(kit) = kit {
            if let Some(order) = rt
                .ratings
                .as_ref()
                .and_then(|db| db.load_layout(&a.key(), kit))
            {
                a.inventory.apply_layout(&order);
            }
            a.items.uhc = kit == Kit::BuildUhc;
            let left = side % 2 == 0;
            a.home = [
                if left { -9.5 } else { 10.5 },
                65.,
                0.5 + (side / 2) as f64 * 2.5,
            ];
            (a.home, if left { -90. } else { 90. }, 0.)
        } else {
            a.spectating = true;
            ([0.5, 65., -12.5], 0., 0.)
        }
    } else {
        let old = a.before_match.take().expect("paired Practice transfer");
        a.clear_items();
        a.world = old.world;
        a.home = old.home;
        a.inventory = old.inventory;
        a.hp = old.hp;
        a.xp = old.xp;
        a.items = old.items;
        (old.pos, old.yaw, old.pitch)
    };
    a.inventory.after_swap(previous);
    a.dead = false;
    a.sneak = false;
    a.immunity = HurtResistance::default();
    a.teleport_facing(pos, yaw, pitch);
    a.batch(a.inventory.resume_packets());
    practice_ui::refresh(a, rt);
    a.emit(a.vitals());
    a.sync_status(rt.practice_time.saturating_mul(50));
    a.gain(0);
    a.emit(visuals::speed(a.id, false, a.items.speed()));
    a.emit(ui::border(rt.worlds.radius(&a.world)));
    a.batch(rt.projectiles.visible(&a.world));
    arrive(a, rest);
    players.swap(i, 0);
}
