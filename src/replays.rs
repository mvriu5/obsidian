//! Practice clips store simulated world changes, match inventory and motion.
//! Authentication, account IDs, chat and lobby inventory stay off the timeline.
use super::*;
#[path = "replay_journal.rs"]
mod journal;
#[path = "replay_native.rs"]
mod native;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
#[cfg(test)]
pub(crate) use native::reset;
pub(crate) use native::{created, edit, impulse, observe};
use obsidian_practice::{Kit, MAPS};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const ROOT: &str = "worlds/replays";
const LIMIT: u64 = 64 * 1024 * 1024;
const MAX_VIEWERS: usize = 8;
const GHOST: i32 = 1_780_000_000;
type Body = (f64, f64, f64, f32, f32, f32, bool, u32);
#[derive(Serialize, Deserialize, Clone)]
struct Mark {
    tick: u64,
    kind: String,
    player: String,
    target: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Summary {
    id: String,
    created: u64,
    kit: String,
    map: String,
    map_index: usize,
    ranked: bool,
    players: Vec<String>,
    winner: Option<String>,
    ticks: u64,
    highlights: Vec<Mark>,
    #[serde(default)]
    version: u8,
    #[serde(default)]
    partial: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Frame {
    tick: u64,
    players: Vec<Option<Body>>,
}
#[derive(Serialize, Deserialize)]
struct Clip {
    #[serde(flatten)]
    summary: Summary,
    frames: Vec<Frame>,
    #[serde(default)]
    events: Vec<native::Event>,
    #[serde(default)]
    keyframes: Vec<native::Keyframe>,
}
struct Recording {
    native: native::Recorder,
    written: (usize, usize),
    start: u64,
    world: &'static str,
    ids: Vec<i32>,
    hits: Vec<u32>,
    clip: Clip,
}
impl Recording {
    fn capture(&mut self, now: u64, players: &[Player], shots: &projectiles::Projectiles) {
        let tick = now.saturating_sub(self.start);
        self.native.collect(
            self.world,
            &self.ids,
            tick,
            players,
            shots,
            &mut self.clip.events,
        );
        if self.clip.frames.last().is_some_and(|f| f.tick == tick) {
            self.clip.frames.pop();
        }
        let bodies = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let p = players
                    .iter()
                    .find(|p| p.id == *id && p.world == self.world && !p.spectating && !p.closed)?;
                let [x, y, z] = p.pos.map(|v| (v * 1000.).round() / 1000.);
                Some((x, y, z, p.yaw, p.pitch, p.hp, p.sneak, self.hits[i]))
            })
            .collect();
        self.clip.frames.push(Frame {
            tick,
            players: bodies,
        });
        self.clip.summary.ticks = tick;
    }
    fn mark(&mut self, now: u64, id: i32, target: i32, kind: &str, total: Option<u32>) {
        let Some(i) = self.ids.iter().position(|v| *v == id) else {
            return;
        };
        let Some(j) = self.ids.iter().position(|v| *v == target) else {
            return;
        };
        if let Some(hits) = total {
            self.hits[i] = hits;
        }
        let summary = &mut self.clip.summary;
        if summary.highlights.len() >= 48 {
            // Keep early hits, preferentially making room for kills and combos.
            if kind == "hit" {
                return;
            }
            let at = summary
                .highlights
                .iter()
                .position(|m| m.kind == "hit")
                .unwrap_or(0);
            summary.highlights.remove(at);
        }
        summary.highlights.push(Mark {
            tick: now.saturating_sub(self.start),
            kind: kind.into(),
            player: summary.players[i].clone(),
            target: summary.players[j].clone(),
        });
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}
pub(crate) fn read_clip(id: &str) -> Option<Vec<u8>> {
    if !valid_id(id) {
        return None;
    }
    let path = Path::new(ROOT).join(format!("{id}.json.gz"));
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    GzDecoder::new(file)
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= LIMIT).then_some(bytes)
}
fn load(id: &str) -> Option<Clip> {
    let clip: Clip = serde_json::from_slice(&read_clip(id)?).ok()?;
    let s = &clip.summary;
    if s.id != id
        || s.version > 2
        || !clip.events.is_sorted_by_key(|e| e.tick)
        || s.map_index >= MAPS.len()
        || Kit::parse(&s.kit).is_none()
        || !(2..=32).contains(&s.players.len())
        || s.players
            .iter()
            .any(|name| name.is_empty() || name.len() > 16)
        || clip.frames.is_empty()
        || clip.frames.last()?.tick != s.ticks
        || clip
            .frames
            .iter()
            .enumerate()
            .any(|(i, f)| i as u64 != f.tick || f.players.len() != s.players.len())
    {
        return None;
    }
    Some(clip)
}
fn save(root: &Path, clip: &mut Clip) -> io::Result<()> {
    native::index(clip);
    let id = &clip.summary.id;
    fs::create_dir_all(root)?;
    let tmp = root.join(format!("{id}.tmp"));
    let mut out = GzEncoder::new(
        io::BufWriter::new(fs::File::create(&tmp)?),
        Compression::fast(),
    );
    // Batch the serializer's small writes before entering the compressor.
    let mut buffer = io::BufWriter::with_capacity(64 * 1024, &mut out);
    serde_json::to_writer(&mut buffer, clip)?;
    buffer.flush()?;
    drop(buffer);
    let mut file = out.finish()?;
    file.flush()?;
    file.get_ref().sync_data()?;
    drop(file);
    fs::rename(&tmp, root.join(format!("{id}.json.gz")))?;
    fs::write(&tmp, serde_json::to_vec(&clip.summary)?)?;
    fs::rename(tmp, root.join(format!("{id}.meta")))?;
    let _ = fs::remove_file(root.join(format!("{id}.partial")));
    Ok(())
}
type Catalog = Arc<Mutex<Vec<Summary>>>;
enum Job {
    Save(Box<Clip>),
    Journal(Box<journal::Part>),
    Load(String, SyncSender<Option<Clip>>),
}
fn archive(rx: Receiver<Job>, list: Catalog) {
    let root = Path::new(ROOT);
    journal::recover(root);
    let mut existing = Vec::new();
    if let Ok(files) = fs::read_dir(root) {
        for f in files.flatten() {
            let path = f.path();
            if path.extension().and_then(|e| e.to_str()) != Some("meta") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|x| x.to_str())
                .filter(|x| valid_id(x))
            else {
                continue;
            };
            if let Ok(data) = fs::read(&path)
                && let Ok(summary) = serde_json::from_slice::<Summary>(&data)
                && summary.id == id
                && root.join(format!("{id}.json.gz")).is_file()
            {
                existing.push(summary);
                if existing.len() > 80 {
                    existing.sort_unstable_by_key(|s| std::cmp::Reverse(s.created));
                    existing.truncate(80)
                }
            }
        }
    }
    existing.sort_by_key(|s| std::cmp::Reverse(s.created));
    *list.lock().unwrap() = existing;
    for job in rx {
        match job {
            Job::Journal(part) => {
                if let Err(err) = journal::append(root, &part) {
                    eprintln!("Replay checkpoint: {err}")
                }
            }
            Job::Save(mut clip) => match save(root, &mut clip) {
                Ok(()) => {
                    let mut items = list.lock().unwrap();
                    items.insert(0, clip.summary);
                    items.truncate(80);
                }
                Err(e) => eprintln!("Replay {}: {e}", clip.summary.id),
            },
            Job::Load(id, reply) => {
                let _ = reply.try_send(load(&id));
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Replays {
    recording: BTreeMap<usize, Recording>,
    watching: BTreeMap<i32, Playback>,
    pending: BTreeMap<i32, Receiver<Option<Clip>>>,
    catalog: Catalog,
    tx: Option<SyncSender<Job>>,
    writer: Option<thread::JoinHandle<()>>,
}
impl Drop for Replays {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(handle) = self.writer.take() {
            let _ = handle.join();
        }
    }
}
impl Replays {
    pub(super) fn start(&mut self) {
        if self.tx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(40);
        let list = Arc::clone(&self.catalog);
        match thread::Builder::new()
            .name("replay-archive".into())
            .spawn(move || archive(rx, list))
        {
            Ok(handle) => {
                self.tx = Some(tx);
                self.writer = Some(handle)
            }
            Err(e) => eprintln!("Replay archive: {e}"),
        }
    }
    pub(super) fn catalog(&self) -> serde_json::Value {
        // Highlights belong to the clip. The list only needs its headline data.
        let entries = self.catalog.lock().unwrap();
        entries
            .iter()
            .map(|s| {
                serde_json::json!({"id":s.id,"created":s.created,"kit":s.kit,"map":s.map,
                "mapIndex":s.map_index,"ranked":s.ranked,"players":s.players,"winner":s.winner,
                "ticks":s.ticks,"version":s.version,"partial":s.partial})
            })
            .collect()
    }
    pub(super) fn tick_for(&self, id: i32) -> Option<u64> {
        self.recording
            .values()
            .find(|r| r.ids.contains(&id))?
            .clip
            .frames
            .last()
            .map(|f| f.tick)
    }
    pub(super) fn id_for(&self, id: i32) -> Option<String> {
        self.recording
            .values()
            .find(|r| r.ids.contains(&id))
            .map(|r| r.clip.summary.id.clone())
    }
    pub(super) fn begin(
        &mut self,
        arena: usize,
        start: u64,
        kit: Kit,
        map: usize,
        ranked: bool,
        people: &[(i32, String, String)],
    ) {
        if self.tx.is_none() {
            return;
        }
        let summary = Summary {
            id: format!("{:016x}", rand::random::<u64>()),
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            kit: kit.name().into(),
            map: MAPS[map].into(),
            map_index: map,
            ranked,
            players: people.iter().map(|p| p.2.clone()).collect(),
            winner: None,
            ticks: 0,
            highlights: vec![],
            version: 2,
            partial: false,
        };
        native::begin(
            crate::settings::PRACTICE_WORLDS[arena],
            people.iter().map(|p| p.0).collect(),
        );
        self.recording.insert(
            arena,
            Recording {
                native: Default::default(),
                written: (0, 0),
                start,
                world: crate::settings::PRACTICE_WORLDS[arena],
                ids: people.iter().map(|p| p.0).collect(),
                hits: vec![0; people.len()],
                clip: Clip {
                    summary,
                    frames: Vec::new(),
                    events: vec![],
                    keyframes: vec![],
                },
            },
        );
    }
    pub(super) fn capture(
        &mut self,
        arena: usize,
        now: u64,
        players: &[Player],
        shots: &projectiles::Projectiles,
    ) {
        if let Some(r) = self.recording.get_mut(&arena) {
            r.capture(now, players, shots)
        }
    }
    pub(super) fn hit(
        &mut self,
        now: u64,
        id: i32,
        target: i32,
        hits: u32,
        combo: u32,
        damage: f32,
    ) {
        if let Some(r) = self.recording.values_mut().find(|r| r.ids.contains(&id)) {
            if let (Some(a), Some(b)) = (
                r.ids.iter().position(|v| *v == id),
                r.ids.iter().position(|v| *v == target),
            ) {
                r.clip.events.push(native::Event {
                    tick: now.saturating_sub(r.start),
                    change: native::Change::Damage(a, b, damage),
                });
            }
            r.mark(
                now,
                id,
                target,
                if combo >= 3 && combo.is_multiple_of(3) {
                    "combo"
                } else {
                    "hit"
                },
                Some(hits),
            )
        }
    }
    pub(super) fn kill(&mut self, now: u64, id: i32, target: i32) {
        if let Some(r) = self.recording.values_mut().find(|r| r.ids.contains(&id)) {
            r.mark(now, id, target, "kill", None)
        }
    }
    pub(super) fn finish(
        &mut self,
        arena: usize,
        now: u64,
        winner: Option<i32>,
        players: &[Player],
        shots: &projectiles::Projectiles,
    ) -> Option<String> {
        let mut r = self.recording.remove(&arena)?;
        r.capture(now, players, shots);
        native::end(r.world);
        r.clip.summary.winner = r
            .ids
            .iter()
            .position(|id| Some(*id) == winner)
            .map(|i| r.clip.summary.players[i].clone());
        let id = r.clip.summary.id.clone();
        if self
            .tx
            .as_ref()?
            .try_send(Job::Save(Box::new(r.clip)))
            .is_err()
        {
            eprintln!("Replay {id}: archive unavailable or full");
            return None;
        }
        Some(id)
    }
}

struct Playback {
    stage: native::Stage,
    jumped: bool,
    clip: Clip,
    frame: usize,
    rate: u8,
    carry: u8,
    paused: bool,
    camera: Option<usize>,
    shown: Vec<bool>,
    last: Option<usize>,
    kit: Inventory,
    dirty: bool,
}
fn ghost(i: usize) -> (i32, [u8; 16]) {
    let id = GHOST + i as i32;
    (id, (id as u128).to_be_bytes())
}
impl Playback {
    fn seek(&mut self, frame: usize) {
        self.jumped = true;
        self.frame = frame.min(self.clip.frames.len() - 1);
        self.carry = 0;
        self.dirty = true;
    }
    fn advance(&mut self) {
        if self.paused {
            return;
        }
        self.carry += self.rate;
        self.frame = (self.frame + usize::from(self.carry / 4)).min(self.clip.frames.len() - 1);
        self.carry %= 4;
        if self.frame + 1 == self.clip.frames.len() {
            self.paused = true
        }
    }
    fn render(&mut self, a: &mut Player, now: u64, blocks: &mut Blocks) {
        if a.pending && self.last.is_none() {
            return;
        }
        let frame = &self.clip.frames[self.frame];
        let s = &self.clip.summary;
        let body = self.camera.and_then(|i| frame.players[i]);
        // Keep the overview suspended too. Spectator movement is ignored by the
        // server, but the client still applies gravity between corrections.
        if !a.pending && (self.dirty || now.is_multiple_of(3)) {
            if let Some((x, y, z, yaw, pitch, ..)) = body {
                a.teleport_facing([x, y, z], yaw, pitch);
            } else {
                a.teleport_facing(
                    [0.5, if s.map_index == 6 { 81. } else { 76. }, -13.5],
                    0.,
                    38.,
                );
            }
            self.dirty = false;
        }
        if self.last != Some(self.frame)
            || self.camera.is_some()
            || self
                .shown
                .iter()
                .zip(&frame.players)
                .any(|(on, p)| *on != p.is_some())
        {
            for (i, body) in frame.players.iter().enumerate() {
                let (id, uuid) = ghost(i);
                let Some((x, y, z, yaw, pitch, _, sneak, hits)) =
                    body.filter(|_| self.camera != Some(i))
                else {
                    if self.shown[i] {
                        a.batch(p::remove(id, uuid));
                        self.shown[i] = false
                    }
                    continue;
                };
                let prev = self.last.and_then(|n| self.clip.frames[n].players[i]);
                let spawned = !self.shown[i];
                if spawned {
                    a.batch(p::spawn_with(id, uuid, &s.players[i], [x, y, z], &[]));
                    if s.version < 2 {
                        a.emit(self.kit.full_equipment(id));
                    }
                }
                if s.version < 2 && (!self.shown[i] || prev.is_none_or(|b| b.6 != sneak)) {
                    a.emit(visuals::pose(id, sneak, false))
                }
                self.shown[i] = true;
                if spawned || self.last != Some(self.frame) {
                    if s.version < 2 {
                        a.batch(p::movement(id, [x, y, z], yaw, pitch, true));
                    }
                    if s.version < 2 && prev.is_some_and(|b| hits > b.7) {
                        a.emit(p::animation(id, 0))
                    }
                }
            }
        }
        if s.version >= 2 {
            self.stage.render(
                a,
                blocks,
                &self.clip,
                frame,
                self.camera,
                std::mem::take(&mut self.jumped),
            );
        }
        if self.last.is_none() || now.is_multiple_of(10) {
            let perspective = self
                .camera
                .map(|i| s.players[i].as_str())
                .unwrap_or("Übersicht");
            let state = if self.paused { "Pause" } else { "Replay" };
            a.emit(ui::actionbar(&format!(
                "§d§l{state} §8┃ §f{perspective} §8• §b{:.2} §7/ {:.2} s §8• §e{}×",
                self.frame as f64 / 20.,
                s.ticks as f64 / 20.,
                self.rate as f32 / 4.
            )));
        }
        self.last = Some(self.frame);
        self.advance();
    }
    fn control(&mut self, cmd: &str, arg: &str) -> &'static str {
        match cmd {
            "play" | "resume" => {
                if self.frame + 1 == self.clip.frames.len() {
                    self.seek(0)
                }
                self.paused = false
            }
            "pause" => {
                self.paused = true;
                self.seek(self.last.unwrap_or(0))
            }
            "step" => {
                let Ok(n) = (if arg.is_empty() {
                    Ok(1)
                } else {
                    arg.parse::<isize>()
                }) else {
                    return "/replay step <Ticks>";
                };
                self.paused = true;
                self.seek(self.last.unwrap_or(0).saturating_add_signed(n))
            }
            "seek" => {
                let Ok(n) = arg.parse::<f64>() else {
                    return "/replay seek <Sekunden>";
                };
                self.seek((n * 20.).round() as usize)
            }
            "speed" => {
                self.rate = match arg {
                    "0.25" => 1,
                    "0.5" => 2,
                    "1" => 4,
                    "2" => 8,
                    "4" => 16,
                    _ => return "/replay speed 0.25 | 0.5 | 1 | 2 | 4",
                }
            }
            "camera" | "pov" => {
                self.camera = if matches!(arg, "overview" | "frei" | "") {
                    None
                } else if let Some(i) = self
                    .clip
                    .summary
                    .players
                    .iter()
                    .position(|v| v.eq_ignore_ascii_case(arg))
                {
                    Some(i)
                } else {
                    return "/replay camera <Name|overview>";
                };
                self.dirty = true;
            }
            "next" | "prev" => {
                let marks = &self.clip.summary.highlights;
                let pos = self.last.unwrap_or(0) as u64;
                let Some(mark) = (if cmd == "next" {
                    marks.iter().find(|m| m.tick > pos)
                } else {
                    marks.iter().rev().find(|m| m.tick < pos)
                }) else {
                    return "Kein weiteres Highlight";
                };
                self.seek(mark.tick as usize);
                self.paused = true;
            }
            _ => {
                return "Replay · /replay pause · /replay play · /replay stop\nZeit · /replay step <Ticks> · /replay seek <Sekunden>\nTempo · /replay speed <Faktor>\nKamera · /replay camera <Name|overview>\nHighlights · /replay prev · /replay next\nTeilen · /replay share";
            }
        }
        ""
    }
}

fn available(a: &Player, rt: &Runtime) -> bool {
    a.ready
        && !practice_ui::editing(a)
        && !a.closed
        && !a.dead
        && !a.spectating
        && !a.celebrating
        && a.before_match.is_none()
        && !rt.practice.queued(a.id)
        && rt.practice.arena(a.id).is_none()
}
fn world_name(id: i32) -> String {
    format!("@replay{id}")
}
pub(super) fn disconnect(rt: &mut Runtime, id: i32) {
    rt.replays.pending.remove(&id);
    if rt.replays.watching.remove(&id).is_some() {
        let w = world_name(id);
        rt.blocks.remove(&w);
        rt.chunk_cache.release(&w);
    }
}
pub(super) fn tick(players: &mut [Player], rt: &mut Runtime) {
    for r in rt.replays.recording.values_mut() {
        r.capture(rt.practice_time, players, &rt.projectiles);
        if let Some(tx) = rt.replays.tx.as_ref() {
            journal::checkpoint(r, tx)
        }
    }
    for i in 0..players.len() {
        let id = players[i].id;
        if let Some(view) = rt.replays.watching.get_mut(&id) {
            if !players[i].closed {
                view.render(&mut players[i], rt.practice_time, &mut rt.blocks)
            }
            continue;
        }
        let Some(rx) = rt.replays.pending.get(&id) else {
            continue;
        };
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            continue;
        }
        rt.replays.pending.remove(&id);
        let Ok(Some(clip)) = result else {
            players[i].chat("Replay nicht gefunden oder unvollständig.");
            continue;
        };
        if !available(&players[i], rt) {
            players[i].chat("Verlasse zuerst Match oder Queue.");
            continue;
        }
        let kit = Kit::parse(&clip.summary.kit).unwrap();
        let world = world_name(id);
        if rt
            .blocks
            .prepare_arena(&world, clip.summary.map_index, kit)
            .is_err()
        {
            players[i].chat("Replay-Karte fehlt.");
            continue;
        }
        // Cancel outstanding challenges without losing party, rating search
        // preferences, map votes or rematch history when entering playback.
        let online = players
            .iter()
            .filter(|p| p.ready && !p.dead && !p.closed && !p.spectating && !p.celebrating)
            .map(|p| (p.id, p.name.clone()))
            .collect::<Vec<_>>();
        let mut actions = rt.practice.command(id, "leave", &online, rt.practice_time);
        actions
            .retain(|a| !matches!(a,obsidian_practice::Action::Message(target,_) if *target==id));
        practice::apply(players, rt, actions);
        practice::transfer(players, rt, id, Some((&world, None, 0)));
        players[i].chat("Replay · /replay help · /leave");
        rt.replays.watching.insert(
            id,
            Playback {
                stage: Default::default(),
                jumped: false,
                shown: vec![false; clip.summary.players.len()],
                clip,
                frame: 0,
                rate: 4,
                carry: 0,
                paused: false,
                camera: None,
                last: None,
                kit: Inventory::practice_kit(kit),
                dirty: true,
            },
        );
    }
}
pub(super) fn command(players: &mut [Player], rt: &mut Runtime, i: usize, line: &str) -> bool {
    let a = &mut players[i];
    let id = a.id;
    let mut words = line.split_whitespace();
    let root = words.next().unwrap_or("");
    let cmd = words.next().unwrap_or("");
    let arg = words.next().unwrap_or("");
    if let Some(view) = rt.replays.watching.get_mut(&id) {
        if root == "leave" || (root == "replay" && cmd == "stop") {
            view.stage.clear(a);
            for (n, on) in view.shown.iter().enumerate() {
                if *on {
                    let (entity, uuid) = ghost(n);
                    a.batch(p::remove(entity, uuid))
                }
            }
            disconnect(rt, id);
            practice::transfer(players, rt, id, None);
        } else if root != "replay" {
            a.chat("Replay · /replay help · /leave")
        } else if cmd == "share" {
            a.chat(&format!("Replay teilen · /replay {}", view.clip.summary.id))
        } else {
            let msg = view.control(cmd, arg);
            if !msg.is_empty() {
                a.chat(msg)
            }
        }
        return true;
    }
    if root != "replay" {
        return false;
    }
    if cmd == "stop" {
        rt.replays.pending.remove(&id);
        return true;
    }
    if matches!(cmd, "" | "list" | "last" | "share") {
        let entries = rt.replays.catalog.lock().unwrap();
        let owner = a.name.clone();
        let mut mine = entries
            .iter()
            .filter(|s| s.players.contains(&owner))
            .peekable();
        if cmd != "last" {
            a.chat("Replays · /replay <ID> · /replay last · /replay share");
            if mine.peek().is_none() {
                a.chat("Noch kein eigenes Replay gespeichert.");
                return true;
            }
            for s in mine.take(if cmd == "share" { 1 } else { 5 }) {
                a.chat(&format!(
                    "/replay {} · {} · {}",
                    s.id,
                    s.map,
                    s.players.join(" / ")
                ))
            }
            return true;
        }
        let Some(s) = mine.next() else {
            a.chat("Noch kein eigenes Replay gespeichert.");
            return true;
        };
        let code = s.id.clone();
        drop(entries);
        request(a, rt, &code)
    } else if valid_id(cmd) {
        request(a, rt, cmd)
    } else {
        a.chat("/replay <ID> · /replay last · /replay list · /replay share")
    }
    true
}
fn request(a: &mut Player, rt: &mut Runtime, code: &str) {
    if !available(a, rt) {
        a.chat("Verlasse zuerst Match oder Queue.");
        return;
    }
    let r = &mut rt.replays;
    if r.pending.contains_key(&a.id) || r.pending.len() + r.watching.len() >= MAX_VIEWERS {
        a.chat("Alle Replay-Plätze sind belegt. Bitte warte kurz.");
        return;
    }
    let (tx, rx) = mpsc::sync_channel(1);
    if r.tx
        .as_ref()
        .is_some_and(|queue| queue.try_send(Job::Load(code.to_owned(), tx)).is_ok())
    {
        r.pending.insert(a.id, rx);
        a.chat("Replay wird geladen …");
    } else {
        a.chat("Archiv derzeit ausgelastet.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn clip() -> Clip {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut r = Replays::default();
        r.tx.replace(tx);
        r.begin(
            0,
            100,
            Kit::Classic,
            0,
            false,
            &[
                (1, "private1".into(), "One".into()),
                (2, "private2".into(), "Two".into()),
            ],
        );
        let code = r.id_for(1).unwrap();
        assert!(valid_id(&code));
        for n in 100..=120 {
            r.capture(0, n, &[], &Default::default());
        }
        r.hit(110, 1, 2, 3, 3, 4.);
        r.kill(120, 1, 2);
        assert_eq!(
            r.finish(0, 120, Some(1), &[], &Default::default()),
            Some(code)
        );
        assert!(r.id_for(1).is_none());
        let Job::Save(clip) = rx.recv().unwrap() else {
            panic!()
        };
        *clip
    }

    #[test]
    fn archive_contract_and_path_filter() {
        for invalid in [
            "",
            "0123456789abcde/",
            "0123456789abcdef0",
            "..",
            "0123456789abcdef.gz",
        ] {
            assert!(!valid_id(invalid));
        }
        let raw = serde_json::to_string(&clip()).unwrap();
        assert!(!raw.contains("private1"));
        let c: Clip = serde_json::from_str(&raw).unwrap();
        assert_eq!(c.frames.len(), 21);
        assert_eq!(c.summary.winner.as_deref(), Some("One"));
        assert_eq!(c.summary.highlights[0].kind, "combo");
        assert_eq!(c.summary.highlights[1].kind, "kill");
    }

    #[test]
    fn legacy_motion_clips_load_without_the_native_track() {
        let mut doc = serde_json::to_value(clip()).unwrap();
        let obj = doc.as_object_mut().unwrap();
        for field in ["version", "partial", "events", "keyframes"] {
            obj.remove(field);
        }
        let legacy: Clip = serde_json::from_value(doc).unwrap();
        assert_eq!(legacy.summary.version, 0);
        assert!(!legacy.summary.partial);
        assert!(legacy.events.is_empty() && legacy.keyframes.is_empty());
        assert_eq!(legacy.frames.len(), 21);
    }

    #[test]
    fn playback_speed_steps_highlights_and_viewpoint() {
        let mut view = Playback {
            stage: Default::default(),
            jumped: false,
            clip: clip(),
            frame: 0,
            rate: 4,
            carry: 0,
            paused: false,
            camera: None,
            shown: vec![false; 2],
            last: None,
            kit: Inventory::default(),
            dirty: true,
        };
        view.control("speed", "0.25");
        for _ in 0..4 {
            view.advance()
        }
        assert_eq!(view.frame, 1);
        view.control("camera", "two");
        assert_eq!(view.camera, Some(1));
        view.control("next", "");
        assert_eq!(view.frame, 10);
        assert!(view.paused);
        view.last = Some(10);
        view.control("step", "-1");
        assert_eq!(view.frame, 9);
        view.control("seek", "999");
        assert_eq!(view.frame, 20);
        view.control("play", "");
        assert_eq!(view.frame, 0);
    }
}
