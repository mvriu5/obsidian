//! Snapshot extraction on the simulation thread. The process probe runs independently.
use super::*;
use crate::settings::PRACTICE_WORLDS;
use obsidian_practice::{Kit, MAPS};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SAMPLES: usize = 120;
#[derive(Clone, Copy, Default)]
struct Usage {
    cpu: Option<f32>,
    ram: Option<f64>,
}

// Bounded channels separate potentially slow OS queries from game simulation.
// Closing the stop sender wakes the probe even if no more samples are requested.
struct Probe {
    _stop: SyncSender<()>,
    readings: Receiver<Usage>,
    latest: Usage,
}
impl Default for Probe {
    fn default() -> Self {
        let (stop, exit) = mpsc::sync_channel::<()>(0);
        let (send, readings) = mpsc::sync_channel(2);
        let launch = std::thread::Builder::new()
            .name("dashboard-metrics".into())
            .spawn(move || {
                use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
                let Ok(mut system) = System::new() else {
                    return;
                };
                let pid = Pid::from_u32(std::process::id());
                let cores = std::thread::available_parallelism().map_or(1, usize::from) as f32;
                let mut warmed = false;
                loop {
                    system.refresh_processes_specifics(
                        ProcessesToUpdate::Some(&[pid]),
                        true,
                        ProcessRefreshKind::nothing()
                            .with_cpu()
                            .with_memory()
                            .without_tasks(),
                    );
                    let usage = system.process(pid).map(|p| {
                        let cpu = p.cpu_usage() / cores;
                        Usage {
                            cpu: (warmed && cpu.is_finite())
                                .then_some((cpu.clamp(0., 100.) * 100.).round() / 100.),
                            ram: Some((p.memory() as f64 / 1048576. * 10.).round() / 10.),
                        }
                    });
                    warmed = usage.is_some();
                    if let Err(mpsc::TrySendError::Disconnected(_)) =
                        send.try_send(usage.unwrap_or_default())
                    {
                        break;
                    }
                    if !matches!(
                        exit.recv_timeout(Duration::from_secs(1)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            });
        if let Err(e) = launch {
            eprintln!("Dashboard metrics unavailable: {e}");
        }
        Self {
            _stop: stop,
            readings,
            latest: Usage::default(),
        }
    }
}
impl Probe {
    fn read(&mut self) -> Usage {
        while let Ok(usage) = self.readings.try_recv() {
            self.latest = usage;
        }
        self.latest
    }
}
#[derive(Serialize)]
struct Point {
    t: u64,
    tps: f64,
    mspt: f64,
    cpu: Option<f32>,
    ram: Option<f64>,
    players: usize,
    packets: usize,
}
pub(super) struct History {
    surfaces: HashMap<String, (u64, [i32; 2], Value)>,
    start: Instant,
    last: Instant,
    packets: usize,
    probe: Probe,
    points: VecDeque<Point>,
    season: Option<(u64, String)>,
}
impl Default for History {
    fn default() -> Self {
        let start = Instant::now();
        Self {
            surfaces: HashMap::new(),
            start,
            last: start,
            packets: PACKETS.load(Relaxed),
            probe: Probe::default(),
            points: VecDeque::with_capacity(MAX_SAMPLES),
            season: None,
        }
    }
}
fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}
impl History {
    pub(super) fn sample(&mut self, players: &[Player], rt: &Runtime, m: &Metrics) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f64();
        let packets = PACKETS.load(Relaxed);
        let usage = self.probe.read();
        if self.points.len() >= MAX_SAMPLES {
            self.points.pop_front();
        }
        self.points.push_back(Point {
            t: unix_time(),
            tps: round(m.tps),
            mspt: round(m.mspt),
            cpu: usage.cpu,
            ram: usage.ram,
            players: players.iter().filter(|a| !a.closed).count(),
            packets: (packets.saturating_sub(self.packets) as f64 / elapsed.max(0.001)).round()
                as usize,
        });
        profiler::sample(players, rt, m, usage.cpu, usage.ram);
        self.last = now;
        self.packets = packets;
        if let Some(db) = rt.ratings.as_ref()
            && self
                .season
                .as_ref()
                .is_none_or(|(rev, _)| *rev != db.revision())
        {
            self.season = Some((db.revision(), db.season()));
        }
    }

    pub(super) fn snapshot(&mut self, players: &[Player], rt: &Runtime, m: &Metrics) -> Value {
        let mut matches = vec![];
        let mut active = HashMap::new();
        let mut occupancy: HashMap<&str, usize> = HashMap::new();
        let mut watchers: HashMap<&str, Vec<i32>> = HashMap::new();
        for p in players.iter().filter(|p| !p.closed) {
            *occupancy.entry(&p.world).or_default() += 1;
            if p.spectating {
                watchers.entry(&p.world).or_default().push(p.id);
            }
        }
        let rounds = rt.matches.iter().map(|(&slot, r)| (slot, r, None)).chain(
            rt.finishes
                .iter()
                .filter_map(|(&slot, end)| Some((slot, end.finished.as_ref()?, Some(end.start)))),
        );
        for (slot, r, end) in rounds {
            let Some(info) = r.info.as_ref() else {
                continue;
            };
            let world = PRACTICE_WORLDS[slot];
            let tick = end.unwrap_or(rt.practice_time);
            let phase = if end.is_some() {
                "end"
            } else if tick < info.start {
                "countdown"
            } else {
                "fight"
            };
            let spectators: Vec<_> = watchers
                .get(world)
                .into_iter()
                .flatten()
                .filter(|id| !info.players.contains(id))
                .collect();
            active.insert(world, (slot + 1, r, info, phase, tick));
            matches.push(json!({
                "id":slot+1,"world":world,"kit":info.kit.name(),"map":MAPS[info.map],"mapIndex":info.map,
                "ranked":info.ranked,"phase":phase,"startTick":info.start,
                "seconds":tick.saturating_sub(info.start)/20,"countdown":info.start.saturating_sub(tick).div_ceil(20),
                "players":info.players,"spectators":spectators,"teams":info.teams,
            }));
        }
        let queued: HashMap<_, _> = rt
            .practice
            .queued_players()
            .map(|(id, k, ranked)| (id, (k, ranked)))
            .collect();
        let mut roster = Vec::with_capacity(players.len());
        for p in players.iter().filter(|p| !p.closed) {
            let game = active.get(p.world.as_str());
            let waiting = queued.get(&p.id);
            let status = if p.celebrating {
                "end"
            } else if p.spectating {
                "spectator"
            } else if let Some(g) = game {
                g.3
            } else if waiting.is_some() {
                "queue"
            } else if p.world == "lobby" {
                "lobby"
            } else {
                "online"
            };
            let kit = game.map(|g| g.2.kit).or_else(|| waiting.map(|w| w.0));
            let (hits, combo, damage) = game.map(|g| g.1.live_score(p.id, g.4)).unwrap_or_default();
            let elo = p
                .hud
                .stats
                .filter(|(k, rev, _, _)| {
                    *k == kit.unwrap_or(Kit::Classic)
                        && rt.ratings.as_ref().is_some_and(|db| db.revision() == *rev)
                })
                .map(|(_, _, elo, _)| elo);
            let [x, y, z] = p.pos.map(round);
            let mut row = json!({"id":p.id,"name":p.name,"world":p.world,"hp":round(f64::from(p.hp)),"ping":p.latency,"admin":p.admin,"verified":p.verified,"signedSkin":p.properties.iter().any(|(key,_,sig)|key=="textures"&&sig.as_ref().is_some_and(|s|!s.is_empty())),
                "kit":kit.map(Kit::name),"status":status,"matchId":game.map(|g|g.0),"ranked":game.map(|g|g.2.ranked).or_else(||waiting.map(|w|w.1)),
                "x":x,"y":y,"z":z,"yaw":p.yaw,"pitch":p.pitch,"hits":hits,"combo":combo,"damage":round(f64::from(damage)),
                "selected":p.inventory.selected_slot(),"elo":elo});
            row["inventory"] = Value::Array(inventory(&p.inventory));
            row["editable"] = json!(dashboard_actions::editable(p, rt));
            roster.push(row);
        }
        let queues: Vec<_> = Kit::ALL
            .into_iter()
            .flat_map(|kit| {
                [true, false].map(|ranked| {
                    let (waiting, playing) = rt.practice.counts(kit, ranked);
                    json!({"kit":kit.name(),"ranked":ranked,"waiting":waiting,"playing":playing})
                })
            })
            .collect();
        let mut available = 2;
        self.surfaces.retain(|name, _| rt.worlds.contains(name));
        let worlds:Vec<_>=rt.worlds.names().map(|world|{
            let spawn=rt.spawn_point(world,if world=="lobby"{obsidian_practice::lobby::SPAWN}else{[0.5,64.,0.5]});
            let mut row=json!({
            "name":world,"radius":rt.worlds.radius(world),"players":occupancy.get(world).copied().unwrap_or_default(),
            "void":rt.worlds.is_void(world),"arena":PRACTICE_WORLDS.contains(&world),"spawn":spawn,"step":2,"map":[]
            });
            if available>0 && world!="lobby" && (world=="world" || occupancy.contains_key(world)) {
                let center=[spawn[0].floor() as i32,spawn[2].floor() as i32];
                let revision=rt.blocks.block_revision(world);
                let entry=self.surfaces.entry(world.to_owned()).or_insert((0,center,Value::Null));
                if entry.0!=revision || entry.1!=center || entry.2.is_null(){
                    *entry=(revision,center,surface(rt,world,center));
                }
                row["map"]=entry.2.clone();
                available-=1;
            }
            row
        }).collect();
        let access = serde_json::to_value(&rt.access).unwrap_or(Value::Null);
        let (_, reach, combat) = rt.rules("world");
        let mut data = json!({
            "version":env!("CARGO_PKG_VERSION"),"uptime":self.start.elapsed().as_secs(),"port":rt.cfg.port,
            "maxPlayers":rt.cfg.network.max_players,"onlineMode":rt.cfg.network.online_mode,"practiceEnabled":rt.cfg.practice.enabled,
            "history":self.points,"plugins":rt.plugin_names(),
            "access":{"whitelist":access["enabled"],"allowed":access["whitelist"],"banned":access["banned"]},
            "season":self.season.as_ref().map_or("",|(_,s)|s.as_str()),
            "combat":{"horizontal":combat.horizontal,"vertical":combat.vertical,"sprint":combat.sprint_horizontal,"reach":reach,"verticalLimit":combat.vertical_limit,"sprintVertical":combat.sprint_vertical,"friction":combat.friction_horizontal.unwrap_or(combat.friction),"frictionY":combat.friction_vertical.unwrap_or(combat.friction),"airHorizontal":combat.air_horizontal,"airVertical":combat.air_vertical},
            "pvp":rt.cfg.pvp,"viewDistance":rt.cfg.view_distance,"peakMspt":round(m.peak),"queueMs":round(m.queue_ms),"lateMs":round(m.tick_late_ms)
        });
        data["network"] = crate::network::snapshot();
        data["management"] = dashboard_actions::management(rt);
        data["profiler"] = profiler::snapshot();
        data["moderation"] = rt.moderation.snapshot();
        data["replays"] = rt.replays.catalog();
        data["strikes"] = diagnostics::snapshot();
        data["players"] = Value::Array(roster);
        data["matches"] = Value::Array(matches);
        data["queues"] = Value::Array(queues);
        data["worlds"] = Value::Array(worlds);
        data
    }
}
/// Live view of one match for the 3D camera: bodies, projectiles and, if the
/// arena changed since `known`, every block that differs from the empty map.
pub(super) fn scene(
    players: &[Player],
    rt: &Runtime,
    id: usize,
    known: u64,
) -> Option<(u64, Value, Option<Value>)> {
    let slot = id.checked_sub(1)?;
    let world = *PRACTICE_WORLDS.get(slot)?;
    let info = rt
        .matches
        .get(&slot)
        .or_else(|| rt.finishes.get(&slot)?.finished.as_ref())?
        .info
        .as_ref()?;
    let bodies: Vec<_> = info
        .players
        .iter()
        .enumerate()
        .filter_map(|(source, id)| {
            let p = players
                .iter()
                .find(|p| p.id == *id && p.world == world && !p.spectating && !p.closed)?;
            let armor: Vec<_> = p
                .inventory
                .armor_slots()
                .iter()
                .map(|s| (!s.is_empty()).then(|| s.item.name()))
                .collect();
            Some(json!({"id":p.id,"source":source,"pos":p.pos.map(precise),"yaw":p.yaw,"pitch":p.pitch,
                "hp":round(f64::from(p.hp)),"sneak":p.sneak,"sprint":p.sprint,"using":p.using_item(),"blocking":p.blocking(),
                "held":p.inventory.weapon(),"off":p.inventory.held(1).item.name(),"armor":armor}))
        })
        .collect();
    let shots: Vec<_> = rt
        .projectiles
        .replay(world, &info.players)
        .into_iter()
        .take(512)
        .map(|(id, item, [x, y, z], owner, [yaw, pitch], _)| {
            let owner = info.players.iter().position(|p| *p == owner);
            json!([
                id,
                item,
                precise(x),
                precise(y),
                precise(z),
                owner,
                yaw,
                pitch
            ])
        })
        .collect();
    let revision = rt.blocks.block_revision(world);
    let tiles = (revision != known).then(|| {
        rt.blocks
            .arena_changes(world)
            .into_iter()
            .map(|([x, y, z], state)| {
                let name = crate::blocks::state_name(state).unwrap_or("unknown");
                json!([x, y, z, state, name])
            })
            .collect()
    });
    let body = json!({"ready":true,"start":info.start,"tick":rt.practice_time,"rev":revision,"players":bodies,"shots":shots});
    Some((revision, body, tiles))
}
fn precise(n: f64) -> f64 {
    (n * 1000.).round() / 1000.
}
fn surface(rt: &Runtime, world: &str, [cx, cz]: [i32; 2]) -> Value {
    let mut top = [[(63, "minecraft:grass_block"); 33]; 33];
    for x in (cx - 32) >> 4..=(cx + 32) >> 4 {
        for z in (cz - 32) >> 4..=(cz + 32) >> 4 {
            if let Some(column) = rt.blocks.snapshot_column(world, [x, z]) {
                for (&[x, y, z], &state) in column.iter() {
                    let u = x - cx + 32;
                    let v = z - cz + 32;
                    if (0..=64).contains(&u)
                        && (0..=64).contains(&v)
                        && (u | v) & 1 == 0
                        && state != 0
                    {
                        let cell = &mut top[u as usize / 2][v as usize / 2];
                        if y > cell.0 {
                            *cell = (
                                y,
                                crate::blocks::state_name(state).unwrap_or("minecraft:stone"),
                            )
                        }
                    }
                }
            }
        }
    }
    let mut cells = Vec::new();
    for (i, column) in top.into_iter().enumerate() {
        for (j, (y, block)) in column.into_iter().enumerate() {
            let x = cx - 32 + i as i32 * 2;
            let z = cz - 32 + j as i32 * 2;
            if y > 63 || rt.blocks.solid(world, [x, y, z]) {
                cells.push(json!([x, y, z, block]));
            }
        }
    }
    Value::Array(cells)
}

fn inventory(inv: &Inventory) -> Vec<Value> {
    inv.armor_slots()
        .iter()
        .chain(inv.player_slots())
        .copied()
        .chain([inv.held(1)])
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| json!({"slot":i+5,"item":s.item.name(),"count":s.count}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inventory_has_protocol_slot_numbers_and_no_empty_cells() {
        assert!(inventory(&Inventory::default()).is_empty());
        let cells = inventory(&Inventory::practice_kit(Kit::Classic));
        assert!(
            cells
                .iter()
                .any(|v| v["slot"] == 36 && v["item"] == "iron_sword")
        );
        assert!(
            cells
                .iter()
                .any(|v| v["slot"] == 9 && v["item"] == "arrow" && v["count"] == 16)
        );
        assert!(cells.iter().all(|v| v["count"].as_u64().unwrap() > 0));
    }
}
