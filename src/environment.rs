//! Clock and weather state for protocol 779. Relative motion is never sent
//! across a skipped update. Every pending endpoint is absolute.
use super::*;
use crate::settings::WorldRules;
use std::collections::{HashMap, HashSet};
#[derive(Default)]
pub(super) struct Client {
    environment: Option<WorldRules>,
    deferred: HashSet<i32>,
}
fn clock(tick: u64, r: WorldRules) -> Packet {
    let mut body = tick.to_be_bytes().to_vec();
    // One world_clock holder (overworld = 0), followed by ClockNetworkState.
    body.extend([1, 0]);
    let mut total = r.time as u64 + if r.daylight_cycle { tick } else { 0 };
    while total >= 128 {
        body.push(total as u8 | 128);
        total >>= 7;
    }
    body.push(total as u8);
    body.extend(0f32.to_be_bytes());
    body.extend(f32::from(u8::from(r.daylight_cycle)).to_be_bytes());
    (116, body)
}
fn event(id: u8, value: bool) -> Packet {
    let mut data = vec![id];
    data.extend(f32::from(u8::from(value)).to_be_bytes());
    (40, data)
}
impl Player {
    pub(super) fn send_environment(&mut self, cfg: &Settings, tick: u64) {
        let rules = cfg.world_rules(&self.world);
        if self.environment.environment != Some(rules) {
            self.environment.environment = Some(rules);
            if self.apply_world_rules(rules) {
                self.emit(self.vitals());
            }
            let rain = rules.weather.name() != "clear";
            self.emit(event(if rain { 1 } else { 2 }, false));
            self.emit(event(7, rain));
            self.emit(event(8, rules.weather.name() == "thunder"));
            self.emit(clock(tick, rules));
        } else if tick.is_multiple_of(200) {
            self.emit(clock(tick, rules));
        }
    }
    pub(super) fn move_observers(&self, others: &mut [Player], old: [f64; 3], tick: u64) {
        let mut frames = None;
        let mut absolute = None;
        for b in others.iter_mut().filter(|b| !b.closed && b.sees(self)) {
            let dist = (self.pos[0] - b.pos[0]).powi(2) + (self.pos[2] - b.pos[2]).powi(2);
            if self.before_match.is_none() && !crate::network::send_entity(b.id, dist, tick) {
                b.environment.deferred.insert(self.id);
                continue;
            }
            let updates = if b.environment.deferred.remove(&self.id) {
                absolute.get_or_insert_with(|| self.movement())
            } else {
                frames.get_or_insert_with(|| {
                    p::relative(self.id, old, self.pos, self.yaw, self.pitch, self.ground)
                })
            };
            for packet in updates.iter() {
                b.emit(packet.clone());
            }
        }
    }
}
pub(super) fn flush(players: &mut [Player], tick: u64) {
    if !tick.is_multiple_of(4) || players.iter().all(|a| a.environment.deferred.is_empty()) {
        return;
    }
    let positions: HashMap<_, _> = players
        .iter()
        .filter(|a| !a.spectating && !a.closed)
        .map(|p| (p.id, (p.pos, p.yaw, p.pitch, p.ground, p.world.clone())))
        .collect();
    for a in players
        .iter_mut()
        .filter(|a| !a.closed && !a.environment.deferred.is_empty())
    {
        let mut ids = std::mem::take(&mut a.environment.deferred);
        for id in ids.drain() {
            if let Some((pos, yaw, pitch, ground, w)) = positions.get(&id)
                && *w == a.world
                && !(a.hidden && w == "lobby")
            {
                a.batch(p::movement(id, *pos, *yaw, *pitch, *ground));
            }
        }
        a.environment.deferred = ids;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deferred_observer_resynchronizes_once_in_same_world() {
        let (tx, rx) = std::sync::mpsc::sync_channel(32);
        let mut a = Player::new(1, [0; 16], "A".into(), tx.clone(), [0.; 3]);
        let b = Player::new(2, [1; 16], "B".into(), tx, [42., 64., 3.]);
        a.environment.deferred.insert(2);
        let expected = b.movement();
        let mut players = [a, b];
        flush(&mut players, 3);
        assert!(rx.try_recv().is_err());
        flush(&mut players, 4);
        flush(&mut players, 8);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), expected);
        players[0].environment.deferred.insert(2);
        players[1].world = "other".into();
        flush(&mut players, 12);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn frozen_clock_does_not_drift() {
        let rules = WorldRules {
            time: 6000,
            daylight_cycle: false,
            ..Default::default()
        };
        let (_, a) = clock(5, rules);
        let (_, b) = clock(987654321, rules);
        assert_eq!(&a[8..], &b[8..]);
        assert_eq!(&a[8..12], &[1, 0, 240, 46]);
        assert_eq!(&a[12..], &[0; 8]);
    }
}
