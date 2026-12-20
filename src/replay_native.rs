//! Native replay stream. Only confirmed placement and gameplay packets enter
//! the timeline. This never stores authentication, chat or lobby inventory.
use super::*;
use crate::{inventory::SavedInventory, stack::Stack};
use std::cell::RefCell;

pub(super) const PERIOD: u64 = 100;
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Event {
    pub tick: u64,
    #[serde(flatten)]
    pub change: Change,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "lowercase")]
pub(super) enum Change {
    Block(i32, i32, i32, i32, String),
    Reset([u8; 0]),
    Gear(usize, String, String, u8, u8, SavedInventory),
    Flags(usize, bool, bool, bool, bool, u8),
    Shot(i32, String, f64, f64, f64, i32, f32, f32, Vec<Packet>),
    Remove([i32; 1]),
    Effect(usize, i32, i32, u64),
    Swing(usize, i32, Vec<u8>),
    Hurt(usize, i32, Vec<u8>),
    Damage(usize, usize, f32),
    Knockback(usize, f64, f64, f64, Vec<u8>),
    Sound(String, f64, f64, f64, Vec<u8>),
    Particle(f64, f64, f64, i32, Vec<u8>),
    Metadata(usize, Vec<u8>),
    Impact(i32, Vec<u8>),
}
use Change::*;
#[derive(Default)]
struct Channel {
    ids: Vec<i32>,
    changes: Vec<Change>,
    // Suppress copies of broadcasts while preserving a second identical event
    // delivered to the same recipient during one tick.
    seen: std::collections::HashMap<Packet, i32>,
}
thread_local! {static ACTIVE:RefCell<BTreeMap<&'static str,Channel>>=const{RefCell::new(BTreeMap::new())};}
pub(super) fn begin(world: &'static str, ids: Vec<i32>) {
    ACTIVE.with_borrow_mut(|m| {
        m.insert(
            world,
            Channel {
                ids,
                ..Channel::default()
            },
        );
    })
}
pub(super) fn end(world: &str) {
    ACTIVE.with_borrow_mut(|m| {
        m.remove(world);
    })
}
fn with_world(world: &str, f: impl FnOnce(&mut Channel)) {
    ACTIVE.with_borrow_mut(|m| {
        if let Some(c) = m.get_mut(world) {
            f(c)
        }
    })
}
pub(crate) fn edit(world: &str, [x, y, z]: [i32; 3], state: i32) {
    with_world(world, |c| {
        c.changes.push(Block(
            x,
            y,
            z,
            state,
            crate::blocks::state_name(state)
                .unwrap_or("unknown")
                .to_owned(),
        ))
    })
}
#[cfg(test)]
pub(crate) fn reset(world: &str) {
    with_world(world, |c| c.changes.push(Reset([])))
}
pub(crate) fn created(
    world: &str,
    owner: i32,
    id: i32,
    name: &str,
    [x, y, z]: [f64; 3],
    [yaw, pitch]: [f32; 2],
    spawn: impl FnOnce(i32) -> Vec<Packet>,
) {
    with_world(world, |c| {
        let n = c.ids.iter().position(|v| *v == owner);
        c.changes.push(Shot(
            id,
            name.into(),
            x,
            y,
            z,
            n.map_or(-1, |i| i as i32),
            yaw,
            pitch,
            spawn(n.map_or(0, |i| ghost(i).0)),
        ));
    });
}
pub(crate) fn impulse(world: &str, id: i32, [x, y, z]: [f64; 3]) {
    with_world(world, |c| {
        if let Some(n) = c.ids.iter().position(|v| *v == id) {
            let packet = p::velocity(ghost(n).0, [x, y, z]);
            c.changes.push(Knockback(n, x, y, z, packet.1))
        }
    })
}
fn cue(id: i32) -> String {
    match id {
        48 => "equip",
        65 => "arrow_hit",
        67 => "bow",
        404 => "egg",
        431 => "teleport",
        436 => "pearl",
        471 => "reel",
        472 => "splash",
        473 => "cast",
        499 => "drink",
        500 => "eat",
        502 => "extinguish",
        653 => "break",
        654 => "pickup",
        927 => "crit",
        928 => "knockback",
        930 => "hit",
        935 => "burp",
        936 => "death",
        937 => "hurt",
        942 => "level_up",
        1006 => "block",
        1007 => "shield_break",
        1081 => "snowball",
        1092 => "potion_throw",
        1432 => "stone_break",
        1434 => "stone_place",
        1418 | 1423 | 1428 | 1433 | 1438 | 1443 | 1448 | 1453 | 1458 => "step",
        _ => return id.to_string(),
    }
    .into()
}
fn decode(ids: &[i32], (kind, body): &Packet) -> Option<Change> {
    if (*kind == 48 && body.len() == 17) || (*kind == 35 && body.len() == 5) {
        return Some(Impact(*kind, body.clone()));
    }
    let mut r = body.as_slice();
    let first = int(&mut r).ok()?;
    if *kind == 120 {
        int(&mut r).ok()?;
        let mut coord = || {
            bytes(&mut r)
                .ok()
                .map(|b| i32::from_be_bytes(b) as f64 / 8.)
        };
        return Some(Sound(
            cue(first - 1),
            coord()?,
            coord()?,
            coord()?,
            body.clone(),
        ));
    }
    if *kind == 49 {
        if first == 27 {
            return None;
        } // debug hitbox
        let _ = bytes::<2>(&mut r).ok()?;
        let mut coord = || bytes(&mut r).ok().map(f64::from_be_bytes);
        return Some(Particle(coord()?, coord()?, coord()?, first, body.clone()));
    }
    let n = ids.iter().position(|id| *id == first)?;
    match *kind {
        136 => Some(Effect(
            n,
            int(&mut r).ok()?,
            int(&mut r).ok()?,
            int(&mut r).ok()?.max(0) as u64,
        )),
        80 => Some(Effect(n, int(&mut r).ok()?, 0, 0)),
        124 | 3 => Some(Swing(n, *kind, r.to_vec())),
        44 => Some(Hurt(n, *kind, r.to_vec())),
        102 if matches!(r.first(), Some(0 | 1 | 17)) => Some(Metadata(n, r.to_vec())),
        _ => None,
    }
}
pub(crate) fn observe(actor: i32, world: &str, packet: &Packet) {
    if !matches!(packet.0, 120 | 49 | 136 | 80 | 124 | 3 | 44 | 102 | 48 | 35) {
        return;
    }
    with_world(world, |c| {
        if !c.ids.contains(&actor) {
            return;
        }
        if c.seen.get(packet).is_some_and(|id| *id != actor) {
            return;
        }
        if let Some(change) = decode(&c.ids, packet) {
            c.seen.insert(packet.clone(), actor);
            c.changes.push(change);
        }
    })
}

#[derive(Default)]
pub(super) struct Recorder {
    gear: BTreeMap<usize, (u8, Vec<Stack>)>,
    flags: BTreeMap<usize, (bool, bool, bool, bool, u8)>,
    shots: BTreeMap<i32, Vec<Packet>>,
}
impl Recorder {
    pub fn collect(
        &mut self,
        world: &str,
        roster: &[i32],
        tick: u64,
        players: &[Player],
        projectiles: &projectiles::Projectiles,
        events: &mut Vec<Event>,
    ) {
        let mut emit = |change| events.push(Event { tick, change });
        with_world(world, |c| {
            c.seen.clear();
            for change in c.changes.drain(..) {
                if let Shot(id, .., packets) = &change {
                    self.shots.insert(*id, packets.clone());
                }
                emit(change)
            }
        });
        for (n, id) in roster.iter().enumerate() {
            let Some(a) = players
                .iter()
                .find(|p| p.id == *id && p.world == world && !p.spectating && !p.closed)
            else {
                continue;
            };
            let inv = &a.inventory;
            let selected = inv.selected_slot();
            let stacks = || {
                inv.player_slots()
                    .iter()
                    .chain(inv.armor_slots())
                    .copied()
                    .chain([inv.held(1), inv.cursor()])
            };
            if self
                .gear
                .get(&n)
                .is_none_or(|(slot, prev)| *slot != selected || prev.iter().copied().ne(stacks()))
                && let Ok(saved) = inv.snapshot()
            {
                self.gear.insert(n, (selected, stacks().collect()));
                emit(Gear(
                    n,
                    inv.weapon().into(),
                    inv.held(1).item.name().into(),
                    inv.armor(),
                    selected,
                    saved,
                ))
            }
            let packet = a.use_flags().1;
            let hand = packet[packet.len() - 2];
            let flags = (a.sprint, a.using_item(), a.blocking(), a.ground, hand);
            if self.flags.insert(n, flags) != Some(flags) {
                emit(Flags(n, flags.0, flags.1, flags.2, flags.3, hand))
            }
        }
        let mut alive = BTreeMap::new();
        for (id, item, [x, y, z], owner, [yaw, pitch], packets) in projectiles.replay(world, roster)
        {
            let owner_index = roster
                .iter()
                .position(|a| *a == owner)
                .map_or(-1, |i| i as i32);
            let changed = self
                .shots
                .get(&id)
                .is_none_or(|p| p.get(1..) != packets.get(1..));
            let spawn = if changed || tick.is_multiple_of(PERIOD) {
                packets.clone()
            } else {
                vec![]
            };
            alive.insert(id, packets);
            emit(Shot(id, item, x, y, z, owner_index, yaw, pitch, spawn));
        }
        for id in self.shots.keys().filter(|id| !alive.contains_key(*id)) {
            emit(Remove([*id]))
        }
        self.shots = alive;
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Keyframe {
    pub tick: u64,
    pub state: Vec<Event>,
}
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Key {
    Block([i32; 3]),
    Gear(usize),
    Flags(usize),
    Metadata(usize, u8),
    Effect(usize, i32),
    Shot(i32),
}
type State = BTreeMap<Key, Event>;
fn terrain(state: &State) -> BTreeMap<[i32; 3], i32> {
    state
        .values()
        .filter_map(|e| match &e.change {
            Block(x, y, z, id, _) => Some(([*x, *y, *z], *id)),
            _ => None,
        })
        .collect()
}
fn fold(state: &mut State, event: &Event) {
    let key = match &event.change {
        Block(x, y, z, ..) => Key::Block([*x, *y, *z]),
        Reset(_) => {
            state.retain(|k, _| !matches!(k, Key::Block(_)));
            return;
        }
        Gear(i, ..) => Key::Gear(*i),
        Flags(i, ..) => Key::Flags(*i),
        Metadata(i, body) => Key::Metadata(*i, body.first().copied().unwrap_or_default()),
        Effect(i, id, _, 0) => {
            state.remove(&Key::Effect(*i, *id));
            return;
        }
        Effect(i, id, ..) => Key::Effect(*i, *id),
        Shot(id, _, x, y, z, _, yaw, pitch, packets) => {
            let key = Key::Shot(*id);
            if packets.is_empty()
                && let Some(prev) = state.get_mut(&key)
                && let Shot(_, _, a, b, c, _, d, e, _) = &mut prev.change
            {
                (*a, *b, *c, *d, *e) = (*x, *y, *z, *yaw, *pitch);
                prev.tick = event.tick;
                return;
            }
            key
        }
        Remove([id]) => {
            state.remove(&Key::Shot(*id));
            return;
        }
        _ => return,
    };
    state.insert(key, event.clone());
}
pub(super) fn index(clip: &mut Clip) {
    let mut state = State::new();
    let mut it = clip.events.iter().peekable();
    clip.keyframes.clear();
    for tick in (0..=clip.summary.ticks).step_by(PERIOD as usize) {
        while let Some(e) = it.next_if(|e| e.tick <= tick) {
            fold(&mut state, e)
        }
        state.retain(|_,event| !matches!(&event.change,Effect(_,_,_,duration) if event.tick.saturating_add(*duration)<=tick));
        let key = Keyframe {
            tick,
            state: state.values().cloned().collect(),
        };
        clip.keyframes.push(key);
    }
}

#[derive(Default)]
pub(super) struct Stage {
    state: State,
    tick: Option<u64>,
    camera: Option<usize>,
}
fn target(a: &Player, index: usize, camera: Option<usize>) -> i32 {
    if camera == Some(index) {
        a.id
    } else {
        ghost(index).0
    }
}
fn entity_packet(kind: i32, id: i32, payload: &[u8]) -> Packet {
    let mut b = vec![];
    var(&mut b, id);
    b.extend(payload);
    (kind, b)
}
// A first-person viewer replaces one ghost. Both the rod owner and the
// hooked target may refer to that ghost. Spawn ends with the owner VarInt.
fn shot_packet(packet: &Packet, viewer: i32, camera: Option<usize>) -> Packet {
    let Some(index) = camera else {
        return packet.clone();
    };
    let ghost = ghost(index).0;
    let (kind, body) = packet;
    if *kind == 1 {
        let mut suffix = vec![];
        var(&mut suffix, ghost);
        if let Some(prefix) = body.strip_suffix(suffix.as_slice()) {
            let mut out = prefix.to_vec();
            var(&mut out, viewer);
            return (1, out);
        }
    } else if *kind == 102 {
        let mut r = body.as_slice();
        if let Ok(id) = int(&mut r)
            && r.starts_with(&[8, 1])
        {
            r = &r[2..];
            if int(&mut r).ok() == Some(ghost + 1) {
                let mut out = vec![8, 1];
                var(&mut out, viewer + 1);
                out.push(255);
                return entity_packet(102, id, &out);
            }
        }
    }
    packet.clone()
}
fn despawn(a: &mut Player, id: i32) {
    let mut b = vec![1];
    var(&mut b, id);
    a.emit((79, b))
}
fn effect(a: &mut Player, id: i32, kind: i32, amp: i32, duration: u64) {
    let mut b = vec![];
    var(&mut b, id);
    var(&mut b, kind);
    if duration > 0 {
        var(&mut b, amp);
        var(&mut b, duration.min(i32::MAX as u64) as i32);
        b.push(6);
        a.emit((136, b))
    } else {
        a.emit((80, b))
    }
}
impl Stage {
    pub fn ground(&self, n: usize) -> bool {
        !matches!(
            self.state.get(&Key::Flags(n)).map(|e| &e.change),
            Some(Flags(_, _, _, _, false, _))
        )
    }
    pub fn clear(&mut self, a: &mut Player) {
        for key in self.state.keys() {
            match *key {
                Key::Shot(id) => despawn(a, id),
                Key::Effect(n, k) => effect(a, target(a, n, self.camera), k, 0, 0),
                _ => (),
            }
        }
        if self.camera.is_some() {
            a.batch(a.inventory.resume_packets());
            a.emit(a.vitals());
            a.emit(entity_packet(102, a.id, &[8, 0, 0, 255]));
        }
        self.state.clear();
        self.tick = None;
    }
    fn present(
        &mut self,
        a: &mut Player,
        blocks: &mut Blocks,
        e: &Event,
        tick: u64,
        rebuilding: bool,
    ) {
        let cam = self.camera;
        match &e.change {
            Block(x, y, z, state, _) => {
                if let Some(packet) = blocks.replay_edit(&a.world, [*x, *y, *z], *state)
                    && !rebuilding
                {
                    a.emit(packet)
                }
            }
            Gear(i, _, _, _, _, saved) => {
                if let Ok(inv) = Inventory::restore(saved.clone()) {
                    if cam == Some(*i) {
                        a.batch(inv.resume_packets())
                    }
                    a.emit(inv.full_equipment(target(a, *i, cam)));
                }
            }
            Flags(i, _, _, _, _, usebyte) => a.emit(entity_packet(
                102,
                target(a, *i, cam),
                &[8, 0, *usebyte, 255],
            )),
            Effect(i, k, amp, duration) => effect(
                a,
                target(a, *i, cam),
                *k,
                *amp,
                e.tick.saturating_add(*duration).saturating_sub(tick),
            ),
            Shot(id, _, x, y, z, _, yaw, pitch, packets) => {
                if !packets.is_empty() {
                    if !self.state.contains_key(&Key::Shot(*id)) {
                        for packet in packets.iter().filter(|p| matches!(p.0, 1 | 102)) {
                            a.emit(shot_packet(packet, a.id, cam))
                        }
                    } else {
                        for packet in packets.iter().filter(|p| p.0 == 102) {
                            a.emit(shot_packet(packet, a.id, cam))
                        }
                    }
                }
                a.batch(p::movement(*id, [*x, *y, *z], *yaw, *pitch, false));
            }
            Remove([id]) => despawn(a, *id),
            Metadata(i, data) => a.emit(entity_packet(102, target(a, *i, cam), data)),
            Swing(i, k, data) | Hurt(i, k, data) if !rebuilding && matches!(*k, 3 | 44 | 124) => {
                a.emit(entity_packet(*k, target(a, *i, cam), data))
            }
            Knockback(i, _, _, _, data) if !rebuilding && cam != Some(*i) => {
                a.emit((104, data.clone()))
            }
            Sound(_, _, _, _, data) if !rebuilding => a.emit((120, data.clone())),
            Particle(_, _, _, _, data) if !rebuilding => a.emit((49, data.clone())),
            Impact(k, data) if !rebuilding && matches!(*k, 35 | 48) => a.emit((*k, data.clone())),
            _ => (),
        }
        fold(&mut self.state, e);
    }
    pub fn render(
        &mut self,
        a: &mut Player,
        blocks: &mut Blocks,
        clip: &Clip,
        frame: &Frame,
        cam: Option<usize>,
        jumped: bool,
    ) {
        let tick = frame.tick;
        let seeking = jumped || self.camera != cam || self.tick.is_some_and(|t| tick < t);
        let mut start = self.tick.map_or(0, |t| t + 1);
        if seeking {
            let before = terrain(&self.state);
            self.clear(a);
            self.camera = cam;
            let mut rebuilt = State::new();
            start = 0;
            if let Some(k) = clip.keyframes.iter().rev().find(|k| k.tick <= tick) {
                for event in &k.state {
                    fold(&mut rebuilt, event)
                }
                start = k.tick + 1;
            }
            let idx = clip.events.partition_point(|e| e.tick < start);
            for event in clip.events[idx..].iter().take_while(|e| e.tick <= tick) {
                fold(&mut rebuilt, event)
            }
            // Avoid re-streaming identical terrain on pause, camera switches
            // and single-tick steps. Rebase when seeking over a block edit.
            let rebuild = before != terrain(&rebuilt);
            if rebuild {
                let _ = blocks.prepare_arena(
                    &a.world,
                    clip.summary.map_index,
                    Kit::parse(&clip.summary.kit).unwrap_or(Kit::Classic),
                );
                a.chunks.invalidate();
            }
            for event in rebuilt.values() {
                if !rebuild && matches!(&event.change, Block(..)) {
                    fold(&mut self.state, event)
                } else {
                    self.present(a, blocks, event, tick, true)
                }
            }
            start = tick + 1;
        }
        if start <= tick {
            let idx = clip.events.partition_point(|e| e.tick < start);
            let slice = &clip.events[idx..];
            let events = &slice[..slice.partition_point(|e| e.tick <= tick)];
            let bulk = events
                .iter()
                .filter(|e| matches!(&e.change, Block(..)))
                .count()
                > 64;
            if bulk {
                a.chunks.invalidate()
            }
            for e in events {
                if matches!(&e.change, Reset(_)) {
                    let _ = blocks.prepare_arena(
                        &a.world,
                        clip.summary.map_index,
                        Kit::parse(&clip.summary.kit).unwrap_or(Kit::Classic),
                    );
                    a.chunks.invalidate();
                }
                self.present(
                    a,
                    blocks,
                    e,
                    tick,
                    seeking || (bulk && matches!(&e.change, Block(..))),
                );
            }
        }
        if self.tick != Some(tick) {
            for (i, body) in frame.players.iter().enumerate() {
                let Some(body) = body else { continue };
                let prev = self.tick.and_then(|t| clip.frames[t as usize].players[i]);
                if cam == Some(i) {
                    if prev.is_none_or(|b| b.5 != body.5) {
                        let mut data = body.5.max(0.1).to_be_bytes().to_vec();
                        data.push(20);
                        data.extend(5f32.to_be_bytes());
                        a.emit((107, data));
                    }
                    continue;
                }
                a.batch(p::movement(
                    ghost(i).0,
                    [body.0, body.1, body.2],
                    body.3,
                    body.4,
                    self.ground(i),
                ));
                let sprint = matches!(
                    self.state.get(&Key::Flags(i)).map(|v| &v.change),
                    Some(Flags(_, true, ..))
                );
                if prev.is_none_or(|b| b.6 != body.6)
                    || self
                        .state
                        .get(&Key::Flags(i))
                        .is_some_and(|v| v.tick >= start)
                {
                    a.emit(visuals::pose(ghost(i).0, body.6, sprint));
                }
            }
        }
        self.tick = Some(tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_isolated_world_broadcast_duplicates_and_effects() {
        let world = "test-native";
        begin(world, vec![4, 7]);
        let swing = p::animation(4, 0);
        observe(4, world, &swing);
        observe(7, world, &swing);
        observe(4, world, &swing);
        observe(4, "other", &swing);
        observe(99, world, &swing);
        observe(4, world, &ui::chat("No player chat"));
        observe(4, world, &ui::sound([1., 2., 3.], ui::Sound::Cast));
        observe(7, world, &ui::particles([3., 2., 1.], ui::Effect::Heal));
        edit(world, [1, 65, 2], 90);
        impulse(world, 7, [0.25, 0.2, 0.]);
        created(world, 4, 50, "egg", [0.; 3], [0.; 2], |owner| {
            assert_eq!(owner, ghost(0).0);
            vec![]
        });
        let mut events = vec![];
        Recorder::default().collect(world, &[4, 7], 2, &[], &Default::default(), &mut events);
        end(world);
        assert_eq!(events.len(), 8);
        assert!(matches!(events[6].change, Shot(50, ..)));
        assert!(matches!(events[7].change, Remove([50])));
        assert!(matches!(events[0].change, Swing(0, 124, _)));
        assert!(matches!(&events[2].change,Sound(s,1.,2.,3.,_) if s=="cast"));
        assert!(matches!(events[3].change, Particle(3., 2., 1., 56, _)));
        assert!(matches!(&events[4].change,Block(1,65,2,90,name) if name=="minecraft:water"));
        assert!(matches!(events[5].change, Knockback(1, ..)));
    }
    #[test]
    fn native_keyframes_seek_keeps_last_update_and_drops_expired_state() {
        let mut clip = super::super::tests::clip();
        clip.summary.ticks = 200;
        clip.events = vec![
            Event {
                tick: 0,
                change: Block(1, 65, 1, 1, "stone".into()),
            },
            Event {
                tick: 1,
                change: Effect(0, 18, 0, 50),
            },
            Event {
                tick: 3,
                change: Gear(
                    0,
                    "air".into(),
                    "air".into(),
                    0,
                    0,
                    Inventory::default().snapshot().unwrap(),
                ),
            },
            Event {
                tick: 40,
                change: Shot(90, "bow".into(), 1., 2., 3., 0, 0., 0., vec![(1, vec![1])]),
            },
            Event {
                tick: 100,
                change: Block(1, 65, 1, 0, "air".into()),
            },
            Event {
                tick: 100,
                change: Shot(90, "bow".into(), 4., 5., 6., 0, 0., 0., vec![]),
            },
            Event {
                tick: 120,
                change: Remove([90]),
            },
            Event {
                tick: 140,
                change: Reset([]),
            },
        ];
        index(&mut clip);
        let bytes = serde_json::to_vec(&clip).unwrap();
        let clip: Clip = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(clip.keyframes.len(), 3);
        assert_eq!(clip.keyframes[1].state.len(), 3);
        assert!(
            matches!(&clip.keyframes[1].state[2].change,Shot(90,_,4.,5.,6.,_,_,_,packets) if packets.len()==1)
        );
        assert_eq!(clip.keyframes[2].state.len(), 1);
        assert!(matches!(clip.keyframes[2].state[0].change, Gear(0, ..)));
    }
    #[test]
    fn first_person_hook_remaps_owner_and_target() {
        let mut packet = (1, vec![23, 26]);
        var(&mut packet.1, ghost(0).0);
        assert_eq!(shot_packet(&packet, 2, Some(0)).1, vec![23, 26, 2]);
        assert_eq!(shot_packet(&packet, 2, Some(1)), packet);
        let mut hook = (102, vec![12, 8, 1]);
        var(&mut hook.1, ghost(0).0 + 1);
        hook.1.push(255);
        assert_eq!(shot_packet(&hook, 2, Some(0)).1, vec![12, 8, 1, 3, 255]);
    }
}
