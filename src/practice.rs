//! Adapter for the native Practice plugin. Match inventories never enter player saves.
use super::*;
use crate::settings::PRACTICE_WORLDS as WORLDS;
use obsidian_practice::{Action, Kit};

pub(crate) const COMMANDS: [&str; 32] = [
    "msg",
    "reply",
    "tag",
    "trend",
    "replay",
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
    "result",
    "friend",
    "friends",
    "settings",
    "effect",
    "season",
    "rewards",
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
    rt.replays.start();
    Ok(())
}
pub(super) struct Round {
    pub(super) info: Option<obsidian_practice::MatchInfo>,
    start: u64,
    people: Vec<(i32, String, String)>,
    hits: [u32; 2],
    damage: [f32; 2],
    scores: std::collections::BTreeMap<i32, Stats>,
    departed: Option<(i32, Inventory, f32)>,
    map: usize,
}

#[derive(Default, Clone)]
struct Stats {
    damage: f32,
    swings: u32,
    attempts: u32,
    hits: u32,
    combo: u32,
    longest: u32,
    last: u64,
    kills: u32,
    attacker: Option<(i32, u64)>,
}
impl Round {
    fn side(&self, players: &[Player], i: usize, elo: i32) -> practice_ui::Side {
        let (id, _, name) = &self.people[i];
        let data = self.scores.get(id).cloned().unwrap_or_default();
        let (inventory, hp) = players
            .iter()
            .find(|p| p.id == *id)
            .map(|p| (p.inventory.clone(), p.hp))
            .or_else(|| {
                self.departed
                    .as_ref()
                    .filter(|v| v.0 == *id)
                    .map(|v| (v.1.clone(), v.2))
            })
            .unwrap_or_default();
        let pots = inventory
            .player_slots()
            .iter()
            .filter(|s| s.item == crate::stack::Item::SplashHealing)
            .map(|s| u32::from(s.count))
            .sum();
        practice_ui::Side {
            name: name.clone(),
            inventory,
            kills: data.kills,
            hits: data.hits,
            misses: data.swings.max(data.attempts).saturating_sub(data.hits),
            damage: self.damage[i],
            longest_combo: data.longest,
            pots,
            hearts: hp.max(0.) / 2.,
            elo,
        }
    }
}
fn round(rt: &mut Runtime, id: i32) -> Option<&mut Round> {
    let n = rt.practice.arena(id)?;
    rt.matches.get_mut(&n)
}
pub(super) fn departing(a: &Player, rt: &mut Runtime) {
    replays::disconnect(rt, a.id);
    if let Some(r) = round(rt, a.id) {
        r.departed = Some((a.id, a.inventory.clone(), a.hp));
    }
}
pub(super) fn attempt(rt: &mut Runtime, id: i32, swing: bool) {
    if rt.practice.fighting(id)
        && let Some(r) = round(rt, id)
    {
        let stats = r.scores.entry(id).or_default();
        if swing {
            stats.swings += 1
        } else {
            stats.attempts += 1
        }
    }
}
pub(super) fn points_only(kit: Option<Kit>) -> bool {
    matches!(kit, Some(Kit::Boxing | Kit::Sumo | Kit::StickFight))
}
pub(super) fn hit(rt: &mut Runtime, id: i32, target: i32, damage: f32) -> u32 {
    let now = rt.practice_time;
    let Some(r) = round(rt, id) else { return 0 };
    let total = score_hit(r, id, target, damage, now);
    let combo = r.scores[&id].combo;
    rt.replays.hit(now, id, target, total, combo);
    total
}
pub(super) fn objective_line(rt: &Runtime, id: i32, kit: Kit) -> Option<String> {
    if kit == Kit::Bridge {
        let [west, east] = rt.practice.goals(id)?;
        return Some(format!("West {west} : {east} Ost"));
    }
    if kit.beds() {
        return Some(
            if rt.practice.bed_alive(id) {
                "Bett intakt"
            } else {
                "Letztes Leben"
            }
            .into(),
        );
    }
    if kit == Kit::Boxing {
        let r = rt.matches.get(&rt.practice.arena(id)?)?;
        let hits = r.scores.get(&id).map_or(0, |s| s.hits);
        return Some(format!("Treffer   {hits}/100"));
    }
    None
}
fn score_hit(r: &mut Round, id: i32, target: i32, damage: f32, now: u64) -> u32 {
    let victim = r.scores.entry(target).or_default();
    victim.combo = 0;
    victim.attacker = Some((id, now));
    let stats = r.scores.entry(id).or_default();
    stats.hits += 1;
    stats.damage += damage.max(0.);
    stats.combo = if now.saturating_sub(stats.last) <= 40 {
        stats.combo + 1
    } else {
        1
    };
    stats.longest = stats.longest.max(stats.combo);
    stats.last = now;
    if r.people.len() == 2
        && let Some(i) = r.people.iter().position(|p| p.0 == id)
    {
        r.hits[i] = stats.hits;
        r.damage[i] += damage.max(0.);
    }
    stats.hits
}
pub(super) fn bed_hit(a: &Player, rt: &mut Runtime, clicked: [i32; 3]) -> bool {
    if !rt.practice.break_bed(a.id, clicked) {
        return false;
    }
    for packet in rt
        .blocks
        .remove_bed(&a.world, clicked[0])
        .into_iter()
        .chain([ui::notice(&format!(
            "{} hat das gegnerische Bett zerstört!",
            a.name
        ))])
    {
        rt.events
            .push(projectiles::Event::Packet(a.world.clone(), packet))
    }
    true
}
fn prepare(rt: &mut Runtime, world: &str, index: usize, kit: Kit) -> Result<(), String> {
    rt.blocks.prepare_arena(world, index, kit)?;
    rt.worlds.create(world);
    rt.worlds.set_border(world, 48.);

    rt.spawns.insert(world.into(), [0.5, 65., 0.5]);
    Ok(())
}

pub(super) fn command(players: &mut [Player], rt: &mut Runtime, actor: i32, line: &str) {
    let Some(i) = players.iter().position(|a| a.id == actor) else {
        return;
    };
    if practice_ui::editing(&players[i]) {
        players[i].chat("Bewege dich zuerst, um das Kit zu speichern.");
        return;
    }
    if players[i].celebrating {
        if line == "leave" {
            transfer(players, rt, actor, None);
        } else {
            players[i].chat("Rundenende · Gleich zurück in der Lobby | /leave");
        }
        return;
    }
    if replays::command(players, rt, i, line) {
        return;
    }
    let mut parts = line.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("");
    if social::command(players, actor, line, rt) {
        return;
    }
    let a = &mut players[i];
    if matches!(cmd, "queue" | "ranked" | "unranked")
        && let Some(db) = rt.ratings.as_ref()
    {
        let key = a.key();
        let kit = line
            .split_whitespace()
            .skip(1)
            .find_map(Kit::parse)
            .unwrap_or(Kit::Classic);
        rt.practice.update_profile(
            actor,
            kit,
            db.elo(&key, kit),
            a.latency,
            db.games(&key, kit),
        );
    }
    match cmd {
        "season" | "rewards" => {
            if let Some(db) = rt.ratings.as_ref() {
                a.chat(&db.season());
                for line in db.rewards(&a.key()) {
                    a.chat(&line)
                }
            }
            return;
        }
        "result" | "menu" | "challenge" | "editor" => {
            return practice_ui::open(players, i, rt, line);
        }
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
            a.chat(&format!(
                "{title} · {}",
                if cmd == "top" {
                    Kit::parse(arg).unwrap_or(Kit::Classic).name()
                } else {
                    &a.name
                }
            ));
            if cmd == "profile"
                && let Some(title) = db.title(&key)
            {
                a.chat(&title)
            }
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
        a.chat("Zuschauer | /leave");
        return;
    }
    if !rt.cfg.pvp {
        a.chat("Practice erfordert aktiviertes PvP.");
        return;
    }
    if cmd == "duel"
        && parts.next().is_none()
        && !arg.eq_ignore_ascii_case("accept")
        && !arg.eq_ignore_ascii_case("deny")
        && rt.cfg.lobby()
        && a.world == "lobby"
        && a.before_match.is_none()
        && !rt.practice.queued(actor)
    {
        return practice_ui::open(
            players,
            i,
            rt,
            if arg.is_empty() { "challenge" } else { line },
        );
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
            players[i].chat("Zuschauer | /leave");
        } else {
            players[i].chat("Kein aktives Match gefunden.");
        }
        return;
    }
    let names = players
        .iter()
        .filter(|a| {
            !a.closed
                && a.ready
                && !a.dead
                && !a.spectating
                && !a.celebrating
                && !practice_ui::editing(a)
        })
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
    replays::tick(players, rt);
    finish_tick(players, rt);
    for i in 0..players.len() {
        if players[i].celebrating {
            continue;
        }
        let id = players[i].id;
        if !players[i].dead
            && !players[i].pending
            && !players[i].spectating
            && rt.practice.fighting(id)
        {
            let pos = players[i].pos;
            match rt.practice.kit(id) {
                Some(Kit::Sumo | Kit::StickFight) if obsidian_practice::maps::sumo_out(pos) => {
                    players[i].die("Ring out")
                }
                Some(Kit::Bridge) if pos[1] < 64.95 => players[i].die("Bridge"),
                Some(Kit::Bridge) => {
                    let actions = rt.practice.goal(id, pos);
                    apply(players, rt, actions);
                }
                _ => {}
            }
        }
        if players[i].dead {
            let now = rt.practice_time;
            if let Some(r) = round(rt, id)
                && let Some((killer, t)) = r.scores.entry(id).or_default().attacker.take()
                && now.saturating_sub(t) <= 200
            {
                r.scores.entry(killer).or_default().kills += 1;
                rt.replays.kill(now, killer, id);
                social::kill(players, killer, id);
            }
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
            Action::Countdown(id, left) => {
                if let Some(a) = players
                    .iter_mut()
                    .find(|p| p.id == id && !p.closed && !p.spectating && p.before_match.is_some())
                {
                    let kit = rt.practice.kit(id).map(Kit::name).unwrap_or("Practice");
                    a.batch(ui::countdown(left, kit));
                    a.emit(ui::sound(
                        a.pos,
                        if left == 0 {
                            ui::Sound::LevelUp
                        } else {
                            ui::Sound::Pickup
                        },
                    ));
                }
            }
            Action::Message(id, text) => {
                if let Some(a) = players.iter_mut().find(|a| a.id == id && !a.closed) {
                    a.chat(&text);
                }
            }
            Action::Invitation { to, from, kit } => {
                if let Some(a) = players.iter_mut().find(|a| a.id == to && !a.closed) {
                    let text = format!("{from} fordert dich heraus ({}) · 30 s", kit.name());
                    a.emit(ui::invitation(&text, &from));
                }
            }
            Action::Start {
                players: ids,
                arena,
                kit,
                map,
                ranked,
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
                if people.len() != ids.len() || prepare(rt, world, map, kit).is_err() {
                    for id in ids {
                        let cancel = rt.practice.disconnect(id);
                        apply(players, rt, cancel);
                    }
                    continue;
                }
                rt.matches.insert(
                    arena,
                    Round {
                        info: rt.practice.match_info(arena),
                        start: rt.practice_time,
                        people,
                        hits: [0; 2],
                        damage: [0.; 2],
                        scores: Default::default(),
                        departed: None,
                        map,
                    },
                );
                rt.replays.begin(
                    arena,
                    rt.practice_time,
                    kit,
                    map,
                    ranked,
                    &rt.matches[&arena].people,
                );
                for (side, id) in ids.into_iter().enumerate() {
                    transfer(players, rt, id, Some((world, Some(kit), side)));
                    rt.plugins.event(18, id, arena as i32, kit as i32);
                }
                rt.replays.capture(arena, rt.practice_time, players);
            }
            Action::Respawn(id) => {
                if let Some(i) = players
                    .iter()
                    .position(|a| a.id == id && a.before_match.is_some())
                    && let Some(kit) = rt.practice.kit(id)
                {
                    if let Some(r) = round(rt, id) {
                        let stats = r.scores.entry(id).or_default();
                        stats.attacker = None;
                        stats.combo = 0;
                    }
                    players.swap(0, i);
                    let (a, rest) = players.split_first_mut().unwrap();
                    depart(a, rest);
                    rt.events.extend(rt.projectiles.remove_owner(id));
                    rt.blocks.cancel(id);
                    a.close_workbench(rt);
                    a.cancel_use();
                    a.clear_items();
                    let prev = a.inventory.state_id();
                    a.inventory = Inventory::practice_kit(kit);
                    if let Some(order) = rt
                        .ratings
                        .as_ref()
                        .and_then(|db| db.load_layout(&a.key(), kit))
                    {
                        a.inventory.apply_layout(&order);
                    }
                    a.inventory.after_swap(prev);
                    a.hp = 20.;
                    a.dead = false;
                    a.xp = 0;
                    a.sneak = false;
                    a.immunity = HurtResistance::default();
                    a.teleport_facing(a.home, if a.home[0] < 0. { -90. } else { 90. }, 0.);
                    a.emit(a.vitals());
                    a.sync_status(rt.practice_time.saturating_mul(50));
                    a.gain(0);
                    a.emit(visuals::speed(a.id, false, a.items.speed()));
                    a.batch(a.inventory.resume_packets());
                    arrive(a, rest);
                    players.swap(0, i);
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
                    a.teleport_facing(observer(rt, &a.world), 0., 0.);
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
                let celebrate = winner.filter(|_| {
                    rt.matches
                        .get(&arena)
                        .is_some_and(|r| rt.practice_time >= r.start + 60)
                });
                let finished = rt.matches.remove(&arena);
                let replay = rt.replays.finish(arena, rt.practice_time, winner, players);
                if let Some(code) = replay.as_deref() {
                    for a in players.iter_mut().filter(|a| a.world == world && !a.closed) {
                        a.chat(&format!("Replay · /replay {code}"));
                    }
                }
                if let Some(r) = finished.as_ref()
                    && let [a, b] = r.people.as_slice()
                    && let Some(db) = rt.ratings.as_mut()
                {
                    let win = winner.and_then(|id| r.people.iter().position(|p| p.0 == id));
                    match db.record_with_replay(
                        replay.as_deref(),
                        kit,
                        ranked,
                        [(&a.1, &a.2), (&b.1, &b.2)],
                        win,
                        rt.practice_time.saturating_sub(r.start + 60),
                        r.hits,
                        r.damage,
                    ) {
                        Ok(delta) => {
                            let mut report = practice_ui::Report {
                                kit,
                                ranked,
                                seconds: rt.practice_time.saturating_sub(r.start + 60) / 20,
                                sides: [r.side(players, 0, delta[0]), r.side(players, 1, delta[1])],
                            };
                            for (n, p) in r.people.iter().enumerate() {
                                if let Some(a) = players.iter_mut().find(|a| a.id == p.0) {
                                    if n == 1 {
                                        report.sides.swap(0, 1)
                                    }
                                    a.report = Some(report.clone());
                                    let title = match winner {
                                        Some(id) if id == a.id => "§a§lSIEG",
                                        Some(_) => "§c§lNIEDERLAGE",
                                        None => "§e§lUNENTSCHIEDEN",
                                    };
                                    a.batch(ui::title(
                                        title,
                                        &format!(
                                            "§f{} Treffer  §8•  §b{:+} Elo",
                                            r.hits[n], delta[n]
                                        ),
                                    ));
                                    a.chat("/result | Statistik & Inventare");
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
                rt.projectiles.remove_world(world);
                if let Some(champion) = celebrate.and_then(|id| {
                    players
                        .iter()
                        .find(|p| p.id == id && p.world == world && !p.closed)
                }) {
                    let center = champion.pos;
                    rt.practice.hold_podium(arena);
                    rt.finishes.insert(
                        arena,
                        Finale {
                            finished,
                            center,
                            start: rt.practice_time,
                        },
                    );
                    for a in players.iter_mut().filter(|a| a.world == world) {
                        a.celebrating = true;
                        a.cancel_use();
                        a.trade = None;
                        rt.blocks.cancel(a.id);
                        a.impulse([0.; 3], rt.practice_time * 50);
                        a.emit(ui::actionbar("§d◆ §fRundenende  §8┃  §7Zurück zur Lobby …"));
                    }
                } else {
                    release(players, rt, arena);
                }
            }
        }
    }
}

const FINALE_TICKS: u64 = 50;
pub(super) struct Finale {
    pub(super) finished: Option<Round>,
    center: [f64; 3],
    pub(super) start: u64,
}

impl Round {
    pub(super) fn live_score(&self, id: i32, tick: u64) -> (u32, u32, f32) {
        self.scores.get(&id).map_or((0, 0, 0.), |s| {
            let combo = if tick.saturating_sub(s.last) <= 40 {
                s.combo
            } else {
                0
            };
            (s.hits, combo, s.damage)
        })
    }
}
fn release(players: &mut [Player], rt: &mut Runtime, arena: usize) {
    let world = WORLDS[arena];
    for i in 0..players.len() {
        if players[i].world == world {
            transfer(players, rt, players[i].id, None);
        }
    }
    rt.chunk_cache.release(world);
    rt.blocks.remove(world);
    rt.containers.remove(world);
    rt.spawns.remove(world);
    rt.worlds.remove(world);
    rt.practice.release_podium(arena);
}
fn finish_tick(players: &mut [Player], rt: &mut Runtime) {
    if rt.finishes.is_empty() {
        return;
    }
    let mut done = Vec::new();
    for (&arena, show) in &rt.finishes {
        let age = rt.practice_time.saturating_sub(show.start);
        if age >= FINALE_TICKS
            || !players
                .iter()
                .any(|a| a.world == WORLDS[arena] && !a.closed)
        {
            done.push(arena);
            continue;
        }
        let frames = fireworks(show.center, age);
        if !frames.is_empty() {
            for a in players
                .iter_mut()
                .filter(|a| a.world == WORLDS[arena] && !a.closed && a.social.particles)
            {
                a.batch(frames.clone());
            }
        }
    }
    for arena in done {
        rt.finishes.remove(&arena);
        release(players, rt, arena);
    }
}
// Cosmetic rockets only. No damage, entities or block edits survive the bursts.
fn fireworks([x, y, z]: [f64; 3], age: u64) -> Vec<Packet> {
    let mut frames = vec![];
    for (i, start) in [1u64, 11, 21].into_iter().enumerate() {
        let Some(t) = age.checked_sub(start) else {
            continue;
        };
        if t > 14 || !t.is_multiple_of(2) {
            continue;
        }
        let angle = i as f64 * std::f64::consts::TAU / 3.;
        let radius = 1.6 + t as f64 * 0.06;
        let pos = [
            x + angle.cos() * radius,
            y + 0.6 + t as f64 * 0.28,
            z + angle.sin() * radius,
        ];
        if t < 14 {
            frames.push(crate::visuals::simple_particles(
                25, pos, [0.05; 3], [0.02; 3], 2,
            ));
        } else {
            frames.push(ui::sound(pos, ui::Sound::Pickup));
            for n in 0..8 {
                let theta = n as f64 * std::f64::consts::TAU / 8.;
                let [a, b, c] = pos;
                let point = [a + theta.cos(), b + theta.sin(), c + theta.cos() * 0.55];
                frames.push(crate::visuals::simple_particles(
                    if n % 2 == 0 { 25 } else { 70 },
                    point,
                    [0.09; 3],
                    [0.08; 3],
                    3,
                ));
            }
        }
    }
    frames
}
fn observer(rt: &Runtime, world: &str) -> [f64; 3] {
    let ring = rt
        .matches
        .iter()
        .any(|(i, r)| WORLDS[*i] == world && r.map == 6);
    [0.5, if ring { 73. } else { 65. }, -12.5]
}
pub(super) fn transfer(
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
    a.celebrating = false;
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
            a.home = match kit {
                Kit::Sumo | Kit::StickFight => [
                    if left { -3.5 } else { 4.5 },
                    71.,
                    0.5 + (side / 2) as f64 * 1.5,
                ],
                Kit::Bridge => [
                    if left { -9.5 } else { 10.5 },
                    65.,
                    0.5 + [0., 1., -1.][side / 2 % 3],
                ],
                _ => [
                    if left { -9.5 } else { 10.5 },
                    65.,
                    0.5 + (side / 2) as f64 * 2.5,
                ],
            };
            (a.home, if left { -90. } else { 90. }, 0.)
        } else {
            a.spectating = true;
            (observer(rt, &a.world), 0., 0.)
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

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Round {
        Round {
            info: None,
            start: 0,
            people: vec![
                (1, "a".into(), "Alice".into()),
                (2, "b".into(), "Bob".into()),
            ],
            hits: [0; 2],
            damage: [0.; 2],
            scores: Default::default(),
            departed: None,
            map: 0,
        }
    }
    #[test]
    fn live_score_expires_combo_without_erasing_damage() {
        let mut r = fixture();
        score_hit(&mut r, 1, 2, 1.5, 100);
        score_hit(&mut r, 1, 2, 2., 120);
        assert_eq!(r.live_score(1, 160), (2, 2, 3.5));
        assert_eq!(r.live_score(1, 161), (2, 0, 3.5));
        assert_eq!(r.live_score(2, 161), (0, 0, 0.));
    }
    #[test]
    fn report_retains_departed_gear_and_counts_one_swing_per_attack() {
        let mut r = fixture();
        r.departed = Some((1, Inventory::practice_kit(Kit::Classic), 9.));
        score_hit(&mut r, 1, 2, 2., 5);
        let s = r.scores.get_mut(&1).unwrap();
        s.swings = 3;
        s.attempts = 2;
        let side = r.side(&[], 0, -16);
        assert_eq!(
            (side.hits, side.misses, side.hearts, side.elo),
            (1, 2, 4.5, -16)
        );
        assert!(!side.inventory.player_slots()[27].is_empty());
    }
    #[test]
    fn fireworks_finish_before_transfer_and_bound_packets() {
        let frames: Vec<_> = (0..FINALE_TICKS)
            .flat_map(|t| fireworks([0., 65., 0.], t))
            .collect();
        assert_eq!(frames.iter().filter(|p| p.0 == 120).count(), 3);
        assert_eq!(frames.iter().filter(|p| p.0 == 49).count(), 45);
        assert!(fireworks([0.; 3], FINALE_TICKS).is_empty());
    }
    #[test]
    fn combo_breaks_on_counterhit_or_timeout_without_losing_points() {
        let mut r = fixture();
        for t in [10, 20, 61] {
            score_hit(&mut r, 1, 2, 0., t);
        }
        assert_eq!(r.scores[&1].combo, 1);
        score_hit(&mut r, 2, 1, 0., 62);
        assert_eq!(r.scores[&1].combo, 0);
        for i in 4..=100 {
            assert_eq!(score_hit(&mut r, 1, 2, 0., i as u64 + 62), i);
        }
        assert_eq!(r.hits, [100, 1]);
        assert_eq!(r.damage, [0.; 2]);
        assert_eq!(r.scores[&1].longest, 97);
    }
}
