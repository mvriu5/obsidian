//! Adapter for the native Practice plugin. Match inventories never enter player saves.
use super::*;
use crate::settings::PRACTICE_WORLDS as WORLDS;
use obsidian_practice::{Action, Kit};

pub(super) const COMMANDS: [&str; 7] = [
    "practice", "kits", "queue", "duel", "accept", "deny", "leave",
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
    for (index, world) in WORLDS.into_iter().enumerate() {
        let cells = obsidian_practice::maps::build(index)
            .into_iter()
            .map(|(pos, name)| {
                crate::blocks::state_id(name)
                    .map(|id| (pos, id))
                    .ok_or_else(|| format!("Unknown map block {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        rt.blocks.restore(world, &cells)?;
        rt.blocks.protect_arena(world, index);
        rt.spawns.insert(world.into(), [0.5, 65., 0.5]);
    }
    println!("Practice | Citadel, Oasis, Glacier | /obsidian practice");
    Ok(())
}

pub(super) fn command(players: &mut [Player], rt: &mut Runtime, actor: i32, line: &str) {
    if !rt.cfg.pvp {
        if let Some(a) = players.iter_mut().find(|a| a.id == actor) {
            a.chat("Practice erfordert aktiviertes PvP.");
        }
        return;
    }
    let names = players
        .iter()
        .filter(|a| !a.closed && a.ready && !a.dead)
        .map(|a| (a.id, a.name.clone()))
        .collect::<Vec<_>>();
    let actions = rt.practice.command(actor, line, &names, rt.practice_time);
    apply(players, rt, actions);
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
            } => {
                if let Some(id) = ids.into_iter().find(|id| {
                    !players
                        .iter()
                        .any(|a| a.id == *id && !a.closed && !a.dead && a.before_match.is_none())
                }) {
                    let cancel = rt.practice.disconnect(id);
                    apply(players, rt, cancel);
                    continue;
                }
                let world = WORLDS[arena];
                if kit == Kit::Combo {
                    let (_, reach, mut rules) = rt.rules(world);
                    rules.hurt_resistance_ticks = 5;
                    rules.horizontal = 0.32;
                    rules.vertical = 0.30;
                    rules.vertical_limit = 0.30;
                    rt.overrides.insert(world.into(), (reach, rules));
                }
                for (side, id) in ids.into_iter().enumerate() {
                    transfer(players, rt, id, Some((world, kit, side)));
                    let opponent = players
                        .iter()
                        .find(|p| p.id == ids[1 - side])
                        .unwrap()
                        .name
                        .clone();
                    if let Some(a) = players.iter_mut().find(|a| a.id == id) {
                        a.batch(ui::scoreboard(
                            "Practice",
                            &[
                                format!("vs. {opponent}"),
                                obsidian_practice::MAPS[arena].into(),
                                kit.name().into(),
                            ],
                        ));
                    }
                }
            }
            Action::End {
                players: ids,
                arena,
            } => {
                for id in ids {
                    transfer(players, rt, id, None);
                }
                rt.projectiles.remove_world(WORLDS[arena]);
                rt.blocks.reset_arena(WORLDS[arena]);
                rt.overrides.remove(WORLDS[arena]);
            }
        }
    }
}

fn transfer(players: &mut [Player], rt: &mut Runtime, id: i32, entry: Option<(&str, Kit, usize)>) {
    let Some(i) = players.iter().position(|a| a.id == id) else {
        return;
    };
    if entry.is_none() && players[i].before_match.is_none() {
        return;
    }
    players.swap(i, 0);
    let (a, rest) = players.split_first_mut().unwrap();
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
        old.inventory = std::mem::replace(&mut a.inventory, Inventory::practice_kit(kit));
        old.pos = a.pos;
        old.yaw = a.yaw;
        old.pitch = a.pitch;
        old.hp = std::mem::replace(&mut a.hp, 20.);
        old.xp = std::mem::take(&mut a.xp);
        old.items = std::mem::take(&mut a.items);
        a.before_match = Some(old);
        a.clear_items();
        a.items.uhc = kit == Kit::BuildUhc;
        a.home = [if side == 0 { -9.5 } else { 10.5 }, 65., 0.5];
        (a.home, if side == 0 { -90. } else { 90. }, 0.)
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
    a.dead = false;
    a.sneak = false;
    a.immunity = HurtResistance::default();
    a.teleport_facing(pos, yaw, pitch);
    a.batch(a.inventory.resume_packets());
    a.emit(a.vitals());
    a.sync_status(rt.practice_time.saturating_mul(50));
    a.gain(0);
    a.emit(visuals::speed(a.id, false, a.items.speed()));
    a.emit(ui::border(rt.worlds.radius(&a.world)));
    a.batch(rt.projectiles.visible(&a.world));
    arrive(a, rest);
    players.swap(i, 0);
}
