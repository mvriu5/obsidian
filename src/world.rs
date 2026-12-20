//! Logical instances share immutable terrain. The simulation owns players and
//! scopes visibility and combat to the same instance.
use crate::{
    blocks::Blocks,
    chunk::{Coord, Request, ResultFrame},
};
use crate::{
    chunk,
    wire::{Packet, var},
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
        mpsc::Receiver,
    },
};

static VIEW: AtomicI32 = AtomicI32::new(3);
pub fn set_view(radius: i32) {
    VIEW.store(radius.clamp(2, 12), Ordering::Relaxed);
}
pub fn view() -> i32 {
    VIEW.load(Ordering::Relaxed)
}
const FLOOR: f64 = chunk::FLOOR as f64;
const LIMIT: f64 = 29_999_984.;
const DEFAULT_BORDER: f64 = 1024.;
const HALF_WIDTH: f64 = 0.3;

#[derive(Clone)]
pub struct Worlds {
    borders: BTreeMap<String, f64>,
    void: BTreeSet<String>,
}

/// The immutable starting platform fills the upper four layers of the
/// section immediately below spawn in chunk (0, 0).
pub fn island([x, y, z]: [i32; 3]) -> bool {
    (0..16).contains(&x) && (0..16).contains(&z) && (60..64).contains(&y)
}

impl Default for Worlds {
    fn default() -> Self {
        Self {
            borders: BTreeMap::from([("world".into(), DEFAULT_BORDER)]),
            void: BTreeSet::new(),
        }
    }
}
impl Worlds {
    pub fn set_void(&mut self, name: &str, enabled: bool) -> bool {
        if !self.contains(name) {
            return false;
        }
        if enabled {
            self.void.insert(name.to_owned());
        } else {
            self.void.remove(name);
        }
        true
    }

    pub fn is_void(&self, name: &str) -> bool {
        self.void.contains(name)
    }
    pub fn radius(&self, name: &str) -> f64 {
        self.borders.get(name).copied().unwrap_or(DEFAULT_BORDER)
    }
    pub fn create(&mut self, name: &str) -> bool {
        if !(1..=48).contains(&name.len())
            || self.borders.len() >= 512
            || self.contains(name)
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return false;
        }
        self.borders.insert(name.to_owned(), DEFAULT_BORDER);
        true
    }
    pub fn contains(&self, name: &str) -> bool {
        self.borders.contains_key(name)
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.borders.keys().map(String::as_str)
    }
    pub fn remove(&mut self, name: &str) -> bool {
        if name == "world" || self.borders.remove(name).is_none() {
            return false;
        }
        self.void.remove(name);
        true
    }
    pub fn set_border(&mut self, name: &str, radius: f64) -> bool {
        let Some(border) = self.borders.get_mut(name) else {
            return false;
        };
        if !(16.0..=LIMIT).contains(&radius) {
            return false;
        }
        *border = radius;
        true
    }
    pub fn inside(&self, name: &str, [x, y, z]: [f64; 3]) -> bool {
        let floor = if self.is_void(name) { -130. } else { FLOOR };
        self.borders.get(name).is_some_and(|&border| {
            x.abs() + HALF_WIDTH <= border
                && z.abs() + HALF_WIDTH <= border
                && (floor..=320.).contains(&y)
        })
    }
}

pub fn ground(pos: [f64; 3]) -> bool {
    (FLOOR..=FLOOR + 1e-6).contains(&pos[1])
}

/// Coarse per-packet collision and displacement checks. The flat map has
/// no solid surfaces above the floor. Teleports bypass this function.
#[cfg(test)]
pub fn valid_move(old: [f64; 3], next: [f64; 3]) -> bool {
    (FLOOR..=320.).contains(&next[1])
        && next[0].abs() <= LIMIT
        && next[2].abs() <= LIMIT
        && (next[0] - old[0]).hypot(next[2] - old[2]) <= 5.
        && (next[1] - old[1]).abs() <= 5.
}

/// Distance between the attacker's eye and the closest point on a standing
/// player's hitbox. Flat ground cannot occlude two players above the floor.
#[cfg(test)]
pub fn in_reach(src: [f64; 3], dst: [f64; 3], reach: f64) -> bool {
    if !src.into_iter().chain(dst).all(f64::is_finite) || !reach.is_finite() {
        return false;
    }
    let dx = ((src[0] - dst[0]).abs() - HALF_WIDTH).max(0.);
    let dz = ((src[2] - dst[2]).abs() - HALF_WIDTH).max(0.);
    let eyes = src[1] + 1.62;
    let dy = eyes - eyes.clamp(dst[1], dst[1] + 1.8);
    dx.hypot(dz).hypot(dy) <= reach
}

fn square([x, z]: Coord, r: i32) -> impl Iterator<Item = Coord> {
    (x - r..=x + r).flat_map(move |i| (z - r..=z + r).map(move |j| [i, j]))
}
fn visible([x, z]: Coord, [cx, cz]: Coord, r: i32) -> bool {
    x.abs_diff(cx) <= r as u32 && z.abs_diff(cz) <= r as u32
}

fn forget([x, z]: Coord) -> Packet {
    let mut body = z.to_be_bytes().to_vec();
    body.extend(x.to_be_bytes());
    (39, body)
}

fn center_packet(center: Coord) -> Packet {
    let mut body = Vec::new();
    for n in center {
        var(&mut body, n);
    }
    (97, body)
}

/// Instance names may be reused. A fresh restore always assigns new revisions.
#[derive(Default)]
pub struct ColumnCache {
    worlds: BTreeMap<String, CachedWorld>,
    // Weak entries deduplicate identical template columns across arena slots
    // without extending their life beyond the arena cache or active jobs.
    overlays: BTreeMap<usize, std::sync::Weak<chunk::Overlay>>,
}

#[derive(Default)]
struct CachedWorld {
    revision: u64,
    light_revision: u64,
    lights: BTreeMap<Coord, Arc<chunk::Lighting>>,
    updates: BTreeMap<Coord, Arc<chunk::Overlay>>,
}

impl ColumnCache {
    pub fn release(&mut self, world: &str) {
        self.worlds.remove(world);
    }
    fn shared(&mut self, blocks: &Blocks, world: &str, at: Coord) -> Option<&mut CachedWorld> {
        // Bound memory to the lobby and the managed arena slots, plus one
        // surrounding ring for light spill across the outer chunk edges.
        let radius = if world == "lobby" {
            6
        } else if blocks.is_arena(world) {
            4
        } else {
            return None;
        };
        if !visible(at, [0, 0], radius) {
            return None;
        }
        if !self.worlds.contains_key(world) {
            self.worlds.insert(world.to_owned(), CachedWorld::default());
        }
        let cached = self.worlds.get_mut(world)?;
        let revision = blocks.block_revision(world);
        if revision != cached.revision {
            cached.revision = revision;
            cached.updates.clear();
        }
        let light_revision = blocks.light_revision(world);
        if light_revision != cached.light_revision {
            cached.light_revision = light_revision;
            cached.lights.clear();
        }
        Some(cached)
    }

    fn lights(&mut self, blocks: &Blocks, world: &str, at: Coord) -> Arc<chunk::Lighting> {
        let make = || Arc::new(chunk::Lighting::new(at, blocks.lights(world, at)));
        if let Some(cached) = self.shared(blocks, world, at) {
            Arc::clone(cached.lights.entry(at).or_insert_with(make))
        } else {
            make()
        }
    }

    fn overlay(&mut self, blocks: &Blocks, world: &str, at: Coord) -> Option<Arc<chunk::Overlay>> {
        let cells = blocks.snapshot_column(world, at)?;
        let key = Arc::as_ptr(cells) as usize;
        if self.overlays.len() >= 4096 {
            self.overlays.retain(|_, v| v.strong_count() > 0);
        }
        let value = self
            .overlays
            .get(&key)
            .and_then(|v| v.upgrade())
            .filter(|v| v.matches(cells))
            .unwrap_or_else(|| {
                let result = Arc::new(chunk::Overlay::new(at, cells));
                if self.overlays.len() < 4096 {
                    self.overlays.insert(key, Arc::downgrade(&result));
                }
                result
            });
        if let Some(cache) = self.shared(blocks, world, at) {
            cache.updates.insert(at, Arc::clone(&value));
        }
        Some(value)
    }

    fn append_updates(
        &mut self,
        blocks: &Blocks,
        world: &str,
        at: Coord,
        prepared: Option<Arc<chunk::Overlay>>,
        out: &mut Vec<Packet>,
    ) {
        let Some(cells) = blocks.snapshot_column(world, at) else {
            return;
        };
        // A player can mine/build while terrain is being prepared. Never
        // deliver a stale overlay even on an already-recycled world name.
        if let Some(overlay) = prepared
            .filter(|v| v.matches(cells))
            .or_else(|| self.overlay(blocks, world, at))
        {
            out.extend_from_slice(overlay.packets());
        }
    }
    #[cfg(test)]
    fn updates(&mut self, blocks: &Blocks, world: &str, at: Coord) -> Vec<Packet> {
        let mut out = Vec::new();
        self.append_updates(blocks, world, at, None, &mut out);
        out
    }
}

/// One bounded outstanding job per client. The simulation never waits for a
/// terrain calculation. Moving to a different world drops old replies.
#[derive(Default)]
pub struct Stream {
    world: String,
    void: bool,
    radius: i32,
    center: Coord,
    loaded: BTreeSet<Coord>,
    unload: BTreeSet<Coord>,
    missing: VecDeque<Coord>,
    relight: BTreeSet<Coord>,
    lit: BTreeSet<Coord>,
    revision: u64,
    in_flight: Option<Receiver<Vec<ResultFrame>>>,
}

impl Stream {
    /// Also used when a player leaves and re-enters a recycled arena
    /// within one tick, before poll can observe the intermediate world.
    pub fn invalidate(&mut self) {
        self.unload.append(&mut self.loaded);
        self.world.clear();
        self.in_flight = None;
        self.missing.clear();
        self.lit.clear();
        self.relight.clear();
        self.revision = 0;
    }

    pub fn has_column(&self, at: Coord) -> bool {
        self.loaded.contains(&at)
    }
    fn focus(&mut self, world: &str, center: Coord, radius: i32, out: &mut Vec<Packet>) {
        if self.world == world && self.center == center && self.radius == radius {
            return;
        }
        let switched = self.world != world;
        if switched {
            self.invalidate();
            self.world = world.to_owned();
        }
        if self.radius != radius {
            out.push((98, vec![radius as u8]));
        }
        self.center = center;
        self.radius = radius;
        out.push(center_packet(center));
        self.loaded.retain(|at| {
            if !visible(*at, center, radius) {
                self.unload.insert(*at);
                self.lit.remove(at);
                self.relight.remove(at);
                false
            } else {
                true
            }
        });
        self.missing = square(center, radius)
            .filter(|at| !self.loaded.contains(at))
            .collect();
        self.missing
            .make_contiguous()
            .sort_unstable_by_key(|[x, z]| (x - center[0]).pow(2) + (z - center[1]).pow(2));
    }

    #[cfg(test)]
    pub fn poll(
        &mut self,
        blocks: &Blocks,
        world: &str,
        pos: [f64; 3],
        cache: &mut ColumnCache,
    ) -> Vec<Packet> {
        self.poll_budget(blocks, world, pos, cache, 12)
    }
    #[cfg(test)]
    pub fn poll_budget(
        &mut self,
        blocks: &Blocks,
        world: &str,
        pos: [f64; 3],
        cache: &mut ColumnCache,
        limit: usize,
    ) -> Vec<Packet> {
        self.poll_radius(blocks, world, pos, cache, limit, view())
    }
    pub fn poll_radius(
        &mut self,
        blocks: &Blocks,
        world: &str,
        pos: [f64; 3],
        cache: &mut ColumnCache,
        limit: usize,
        radius: i32,
    ) -> Vec<Packet> {
        let center = [pos[0], pos[2]].map(|v| (v.floor() as i32).div_euclid(16));
        let mut out = Vec::new();
        let void = blocks.is_void(world);
        if self.void != void {
            self.void = void;
            self.world.clear(); // Invalidate in-flight terrain even if only the generator changed.
        }
        self.focus(world, center, radius.clamp(2, 12), &mut out);
        for _ in 0..64 {
            let Some(at) = self.unload.pop_first() else {
                break;
            };
            out.push(forget(at));
        }
        let revision = blocks.light_revision(world);
        let changed = self.revision != revision;
        if let Some(rx) = &self.in_flight {
            if let Ok(frames) = rx.try_recv() {
                self.in_flight = None;
                for frame in frames {
                    let at = frame.at;
                    if !visible(at, center, self.radius) {
                        continue;
                    }
                    if let Some(packet) = frame.terrain {
                        self.loaded.insert(at);
                        self.unload.remove(&at);
                        out.push(packet);
                        cache.append_updates(blocks, world, at, frame.overlay, &mut out);
                    }
                    if !changed
                        && let Some(light) = frame.light
                        && self.loaded.contains(&at)
                    {
                        if frame.lit {
                            self.lit.insert(at);
                        } else {
                            self.lit.remove(&at);
                        }
                        out.push(light);
                    }
                }
            } else {
                return out;
            }
        }
        if changed {
            self.revision = revision;
            self.relight.extend(self.loaded.iter().copied());
        }
        // Generate the nearest columns first. Limit bandwidth and outbound
        // queue pressure even if a teleport invalidated the entire view.
        if self.missing.is_empty() && self.relight.is_empty() {
            return out;
        }
        // Lobby columns have dense decorative block overlays. Spread the
        // transfer over more ticks to reduce the peak of incoming client work.
        let budget = limit.clamp(1, if world == "lobby" { 4 } else { 12 });
        let mut requests = Vec::with_capacity(budget);
        let mut scanned = 0;
        while requests.len() < budget && scanned < 64 {
            scanned += 1;
            let (at, terrain) = if let Some(at) = self.missing.pop_front() {
                if self.loaded.contains(&at) {
                    continue;
                }
                (at, true)
            } else if let Some(at) = self.relight.pop_first() {
                (at, false)
            } else {
                break;
            };
            let lights = cache.lights(blocks, world, at);
            if lights.is_empty() && !terrain && !self.lit.contains(&at) {
                continue;
            }
            requests.push(Request {
                at,
                terrain,
                void,
                lights,
                overlay: if terrain {
                    cache.overlay(blocks, world, at)
                } else {
                    None
                },
            });
        }
        if !requests.is_empty() {
            match chunk::submit(requests) {
                Ok(rx) => self.in_flight = Some(rx),
                Err(jobs) => {
                    for job in jobs.into_iter().rev() {
                        if job.terrain {
                            self.missing.push_front(job.at);
                        } else {
                            self.relight.insert(job.at);
                        }
                    }
                }
            }
        }
        out
    }
}

/// Initial join already includes cache center. A teleport uses at most
/// two 7x7 windows regardless of the distance traversed.
#[cfg(test)]
pub fn stream(old: Option<[i32; 2]>, pos: [f64; 3]) -> ([i32; 2], Vec<Packet>) {
    let center = [pos[0], pos[2]].map(|n| (n.floor() as i32).div_euclid(16));
    let mut packets = Vec::new();
    if let Some(previous) = old {
        if center == previous {
            return (center, packets);
        }
        packets.extend(
            square(previous, 3)
                .filter(|&p| !visible(p, center, 3))
                .map(forget),
        );
        packets.push(center_packet(center));
    }
    for [x, z] in square(center, 3).filter(|&p| old.is_none_or(|o| !visible(p, o, 3))) {
        packets.push(chunk::chunk(x, z))
    }
    (center, packets)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streamed_overlay_follows_edits_between_submit_and_delivery() {
        let mut blocks = Blocks::default();
        let mut cache = ColumnCache::default();
        let at = [0, 0];
        blocks.restore("lobby", &[([2, 65, 2], 4926)]).unwrap();
        let old = cache.overlay(&blocks, "lobby", at).unwrap();
        assert!(Arc::ptr_eq(
            &old,
            &cache.overlay(&blocks, "lobby", at).unwrap()
        ));
        blocks.restore("lobby", &[([3, 65, 3], 1)]).unwrap();
        let mut frames = vec![];
        cache.append_updates(&blocks, "lobby", at, Some(old.clone()), &mut frames);
        assert_ne!(frames, old.packets());
        assert_eq!(frames, blocks.chunk_updates("lobby", at));
        blocks.restore("lobby", &[]).unwrap();
        frames.clear();
        cache.append_updates(&blocks, "lobby", at, Some(old), &mut frames);
        assert!(frames.is_empty());
    }

    #[test]
    fn reuse_same_arena_in_one_tick_invalidates_old_jobs_and_columns() {
        let mut s = Stream::default();
        s.focus("practice7", [0, 0], 2, &mut vec![]);
        s.loaded.insert([0, 0]);
        let (tx, rx) = std::sync::mpsc::channel();
        s.in_flight = Some(rx);
        s.invalidate();
        assert!(tx.send(vec![]).is_err());
        assert!(!s.has_column([0, 0]));
        assert!(s.unload.contains(&[0, 0]));
        s.focus("practice7", [0, 0], 2, &mut vec![]);
        assert_eq!(s.missing.front(), Some(&[0, 0]));
    }
    #[test]
    fn arena_cache_does_not_bleed_into_a_reused_slot() {
        let mut b = Blocks::default();
        let mut cache = ColumnCache::default();
        let at = [0, 0];
        b.restore("practice0", &[([2, 65, 2], 4926)]).unwrap();
        b.protect_arena("practice0", 0);
        let old = cache.lights(&b, "practice0", at);
        assert!(Arc::ptr_eq(&old, &cache.lights(&b, "practice0", at)));
        assert!(!cache.updates(&b, "practice0", at).is_empty());
        cache.release("practice0");
        assert!(!cache.worlds.contains_key("practice0"));
        b.remove("practice0");
        b.restore("practice0", &[]).unwrap();
        b.protect_arena("practice0", 1);
        assert!(cache.lights(&b, "practice0", at).is_empty());
        assert!(cache.updates(&b, "practice0", at).is_empty());
    }
    #[test]
    fn shared_lobby_cache_tracks_revisions_and_does_not_cross_worlds() {
        let mut blocks = Blocks::default();
        let mut cache = ColumnCache::default();
        let at = [0, 0];
        blocks.restore("lobby", &[([2, 65, 2], 4926)]).unwrap();
        let lit = cache.lights(&blocks, "lobby", at);
        assert!(!lit.is_empty());
        assert!(Arc::ptr_eq(&lit, &cache.lights(&blocks, "lobby", at)));
        assert!(!cache.updates(&blocks, "lobby", at).is_empty());
        assert!(cache.lights(&blocks, "practice0", at).is_empty());
        assert!(cache.updates(&blocks, "practice0", at).is_empty());
        blocks.restore("lobby", &[]).unwrap();
        assert!(cache.updates(&blocks, "lobby", at).is_empty());
        assert!(cache.lights(&blocks, "lobby", at).is_empty());
    }

    #[test]
    fn delayed_light_frames_do_not_restore_removed_torches() {
        let mut blocks = Blocks::default();
        let mut cache = ColumnCache::default();
        let mut s = Stream::default();
        s.focus("lobby", [0, 0], view(), &mut vec![]);
        let (tx, rx) = std::sync::mpsc::channel();
        s.in_flight = Some(rx);
        tx.send(vec![ResultFrame {
            at: [0, 0],
            terrain: Some(chunk::chunk(0, 0)),
            light: Some((50, vec![1])),
            lit: true,
            overlay: None,
        }])
        .unwrap();
        blocks.restore("lobby", &[]).unwrap();
        let packets = s.poll(&blocks, "lobby", [0., 65., 0.], &mut cache);
        assert!(packets.iter().all(|(id, _)| *id != 50));
        assert!(!s.lit.contains(&[0, 0]));
    }
    #[test]
    fn void_is_opt_in_and_does_not_follow_reused_names() {
        let mut worlds = Worlds::default();
        assert!(!worlds.set_void("gap", true));
        assert!(worlds.create("gap"));
        assert!(worlds.set_void("gap", true));
        assert!(worlds.inside("gap", [20., -130., 0.]));
        assert!(!worlds.inside("gap", [20., -131., 0.]));
        assert!(!worlds.inside("world", [20., -10., 0.]));
        assert!(island([0, 60, 0]) && island([15, 63, 15]));
        assert!(!island([16, 63, 15]) && !island([8, 59, 8]) && !island([8, 64, 7]));
        assert!(worlds.remove("gap") && worlds.create("gap"));
        assert!(!worlds.is_void("gap"));
    }
    #[test]
    fn focus_orders_center_first_and_separates_instances() {
        let mut s = Stream::default();
        let mut packets = vec![];
        s.focus("a", [-2, 1], 2, &mut packets);
        assert_eq!(packets[0], (98, vec![2]));
        assert_eq!(s.missing.front(), Some(&[-2, 1]));
        assert_eq!(s.missing.len(), 25);
        s.loaded.extend(s.missing.drain(..));
        s.focus("a", [-1, 1], 2, &mut packets);
        assert_eq!((s.missing.len(), s.unload.len()), (5, 5));
        s.focus("b", [-1, 1], 2, &mut packets);
        assert!(s.loaded.is_empty());
        assert_eq!(s.missing.len(), 25);
    }

    #[test]
    fn asynchronous_delivery_is_bounded_and_stale_jobs_are_dropped() {
        let mut s = Stream::default();
        let blocks = Blocks::default();
        let mut cache = ColumnCache::default();
        s.poll(&blocks, "a", [0., 64., 0.], &mut cache);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut seen = BTreeSet::new();
        while !s.missing.is_empty() || s.in_flight.is_some() {
            assert!(std::time::Instant::now() < deadline);
            let batch = s.poll(&blocks, "b", [1600., 64., 0.], &mut cache);
            let mut count = 0;
            for (_, data) in batch.iter().filter(|(id, _)| *id == 47) {
                let at = [
                    i32::from_be_bytes(data[..4].try_into().unwrap()),
                    i32::from_be_bytes(data[4..8].try_into().unwrap()),
                ];
                assert!(visible(at, [100, 0], view()));
                assert!(seen.insert(at));
                count += 1;
            }
            assert!(count <= 12);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(seen.len(), (2 * view() + 1).pow(2) as usize);
    }
    #[test]
    fn lobby_transfer_limits_columns_each_tick() {
        let mut s = Stream::default();
        let blocks = Blocks::default();
        let mut cache = ColumnCache::default();
        let start = std::time::Instant::now();
        let mut total = 0;
        loop {
            let frames = s.poll(&blocks, "lobby", [0., 92., 0.], &mut cache);
            let count = frames.iter().filter(|(id, _)| *id == 47).count();
            assert!(count <= 4);
            total += count;
            if s.missing.is_empty() && s.in_flight.is_none() {
                break;
            }
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(total, (2 * view() + 1).pow(2) as usize);
    }
    #[test]
    fn worlds_have_separate_bounds() {
        let mut w = Worlds::default();
        assert!(w.create("practice"));
        assert!(!w.create("practice") && !w.create("../bad"));
        assert_eq!(w.names().collect::<Vec<_>>(), ["practice", "world"]);
        assert!(w.set_border("practice", 32.));
        assert!(!w.set_border("practice", f64::NAN));
        let p = [31.9, 64., 0.];
        assert!(w.inside("world", p) && !w.inside("practice", p));
        assert!(w.remove("practice") && !w.remove("world"));
        assert!(!w.inside("practice", [0., 64., 0.]));
    }
    #[test]
    fn collision_and_hitbox() {
        let p = [0., 64., 0.];
        assert!(ground(p) && valid_move(p, [1., 65., 1.]));
        assert!(!ground([0., 65., 0.]));
        for q in [[0., 63.9, 0.], [4., 64., 4.], [f64::NAN, 64., 0.]] {
            assert!(!valid_move(p, q));
        }
        assert!(in_reach(p, [3.3, 64., 0.], 3.));
        assert!(!in_reach(p, [3.31, 64., 0.], 3.));
        assert!(!in_reach(p, [3., 67., 0.], 3.));
        assert!(!in_reach(p, [f64::NAN, 64., 0.], 3.));
    }
    #[test]
    fn stream_deltas() {
        let (old, first) = stream(None, [0., 64., 0.]);
        assert_eq!(first.len(), 49);
        assert!(stream(Some(old), [15.99, 64., 0.]).1.is_empty());
        let (new, delta) = stream(Some(old), [-0.01, 64., 0.]);
        assert_eq!(new, [-1, 0]);
        assert_eq!(delta.len(), 15);
        assert_eq!(delta[0], (39, vec![255, 255, 255, 253, 0, 0, 0, 3]));
        assert_eq!(delta[7].0, 97);
        assert!(delta[8..].iter().all(|p| p.0 == 47));
        assert_eq!(stream(Some(old), [16., 64., 16.]).1.len(), 27);
        assert_eq!(stream(Some(new), [512., 64., 512.]).1.len(), 99);
    }
}
