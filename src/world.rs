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
            || self.borders.len() >= 256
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
    pub fn has_column(&self, at: Coord) -> bool {
        self.loaded.contains(&at)
    }
    fn focus(&mut self, world: &str, center: Coord, radius: i32, out: &mut Vec<Packet>) {
        if self.world == world && self.center == center && self.radius == radius {
            return;
        }
        let switched = self.world != world;
        if switched {
            self.world = world.to_owned();
            self.in_flight = None;
            self.lit.clear();
            self.relight.clear();
        }
        if self.radius != radius {
            out.push((98, vec![radius as u8]));
        }
        self.center = center;
        self.radius = radius;
        out.push(center_packet(center));
        self.loaded.retain(|at| {
            if switched || !visible(*at, center, radius) {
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

    pub fn poll(&mut self, blocks: &Blocks, world: &str, pos: [f64; 3]) -> Vec<Packet> {
        let center = [pos[0], pos[2]].map(|v| (v.floor() as i32).div_euclid(16));
        let mut out = Vec::new();
        let void = blocks.is_void(world);
        if self.void != void {
            self.void = void;
            self.world.clear(); // Invalidate in-flight terrain even if only the generator changed.
        }
        self.focus(world, center, view(), &mut out);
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
                        out.extend(blocks.chunk_updates(world, at));
                    }
                    if let Some(light) = frame.light
                        && self.loaded.contains(&at)
                    {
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
        let mut requests = Vec::new();
        let mut scanned = 0;
        while requests.len() < 12 && scanned < 64 {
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
            let lights = blocks.lights(world, at);
            if lights.is_empty() && !terrain && !self.lit.contains(&at) {
                continue;
            }
            requests.push(Request {
                at,
                terrain,
                void,
                lights,
            });
        }
        if !requests.is_empty() {
            let jobs: Vec<_> = requests
                .iter()
                .map(|q| (q.at, q.terrain, !q.lights.is_empty()))
                .collect();
            self.in_flight = chunk::submit(requests);
            for (at, terrain, lit) in jobs {
                if self.in_flight.is_some() {
                    if lit {
                        self.lit.insert(at);
                    } else {
                        self.lit.remove(&at);
                    }
                } else if terrain {
                    self.missing.push_front(at);
                } else {
                    self.relight.insert(at);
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
        s.poll(&blocks, "a", [0., 64., 0.]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut seen = BTreeSet::new();
        while !s.missing.is_empty() || s.in_flight.is_some() {
            assert!(std::time::Instant::now() < deadline);
            let batch = s.poll(&blocks, "b", [1600., 64., 0.]);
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
