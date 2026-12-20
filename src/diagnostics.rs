//! Last combat decisions. Game-thread only; no file IO or chat content.
use super::*;
use serde::Serialize;
use std::{cell::RefCell, collections::VecDeque};

#[derive(Serialize)]
struct Strike {
    actor: i32,
    world: String,
    origin: [f64; 3],
    #[serde(rename = "targetName")]
    target_name: Option<String>,
    #[serde(rename = "targetPos")]
    target_pos: Option<[f64; 3]>,
    reach: Option<f64>,
    #[serde(rename = "replayId")]
    replay_id: Option<String>,
    path: Vec<[f64; 3]>,
    #[serde(skip)]
    ended: bool,
    time: u64,
    player: String,
    target: i32,
    ping: u64,
    yaw: f32,
    pitch: f32,
    sprint: bool,
    result: String,
    distance: Option<f64>,
    rewind: u64,
    damage: f32,
    blocked: bool,
    velocity: Option<[f64; 3]>,
}
thread_local! {static LOG:RefCell<VecDeque<Strike>>=const{RefCell::new(VecDeque::new())};}
pub(super) fn snapshot() -> serde_json::Value {
    LOG.with(|l| serde_json::json!(&*l.borrow()))
}
pub(super) fn recent(p: &Player, now: u64) -> serde_json::Value {
    LOG.with(|l| {
        let log = l.borrow();
        let subset: Vec<_> = log
            .iter()
            .filter(|s| {
                s.world == p.world
                    && (s.actor == p.id || s.target == p.id)
                    && s.time <= now
                    && now - s.time <= 4000
            })
            .take(12)
            .collect();
        serde_json::json!(subset)
    })
}
pub(super) fn sample(players: &[Player], now: u64, replay: &impl Fn(i32) -> Option<(String, u64)>) {
    LOG.with(|l| {
        let mut log = l.borrow_mut();
        for s in log
            .iter_mut()
            .filter(|s| !s.ended && s.velocity.is_some())
            .take(6)
        {
            if now.saturating_sub(s.time) > 1000 || s.path.len() >= 21 {
                s.ended = true;
                continue;
            }
            let Some(target) = players.iter().find(|p| {
                p.id == s.target
                    && p.ready
                    && !p.pending
                    && !p.dead
                    && !p.closed
                    && p.world == s.world
            }) else {
                s.ended = true;
                continue;
            };
            let Some(previous) = s.path.last().copied().or(s.target_pos) else {
                s.ended = true;
                continue;
            };
            if previous
                .iter()
                .zip(target.pos)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
                > 16.
            {
                s.ended = true;
                continue;
            }
            if s.path.is_empty() {
                s.replay_id = replay(s.actor).map(|(id, _)| id);
            }
            s.path.push(target.pos.map(|v| (v * 1000.).round() / 1000.));
        }
    })
}
pub(super) struct Attempt(Option<Strike>);
impl Attempt {
    pub(super) fn new(p: &Player, target: i32, time: u64) -> Self {
        Self(Some(Strike {
            actor: p.id,
            world: p.world.clone(),
            origin: p.pos,
            target_name: None,
            target_pos: None,
            reach: None,
            path: vec![],
            ended: false,
            replay_id: None,
            time,
            player: p.name.clone(),
            target,
            ping: p.latency,
            yaw: p.yaw,
            pitch: p.pitch,
            sprint: p.sprint,
            result: "Ziel ungültig".into(),
            distance: None,
            rewind: 0,
            damage: 0.,
            blocked: false,
            velocity: None,
        }))
    }
    pub(super) fn result(&mut self, reason: &str) {
        self.0.as_mut().unwrap().result = reason.into();
    }
    pub(super) fn target(&mut self, p: &Player, reach: f64) {
        let s = self.0.as_mut().unwrap();
        s.target_name = Some(p.name.clone());
        s.target_pos = Some(p.pos);
        s.reach = Some(reach);
    }
    pub(super) fn ray(&mut self, d: f64, ms: u64, blocked: bool) {
        let v = self.0.as_mut().unwrap();
        v.distance = Some(d);
        v.rewind = ms;
        v.blocked = blocked;
    }
    pub(super) fn accepted(&mut self, damage: f32, fresh: bool) {
        self.result(if fresh { "Treffer" } else { "Mehrschaden" });
        self.0.as_mut().unwrap().damage = damage;
    }
    pub(super) fn impulse(&mut self, v: [f64; 3]) {
        self.0.as_mut().unwrap().velocity = Some(v);
    }
}
impl Drop for Attempt {
    fn drop(&mut self) {
        LOG.with(|l| {
            let mut buf = l.borrow_mut();
            if buf.len() >= 64 {
                buf.pop_back();
            }
            buf.push_front(self.0.take().unwrap());
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_is_scoped_and_path_stops_at_teleport() {
        LOG.with(|log| log.borrow_mut().clear());
        let (tx, _) = std::sync::mpsc::sync_channel(1);
        let attacker = Player::new(1, [0; 16], "Example".into(), tx.clone(), [0., 64., 0.]);
        let mut target = Player::new(2, [1; 16], "Other".into(), tx, [2., 64., 0.]);
        target.ready = true;
        target.pending = false;
        let mut hit = Attempt::new(&attacker, target.id, 100);
        hit.target(&target, 3.);
        hit.impulse([0.3, 0.4, 0.]);
        drop(hit);
        for x in [2.15, 2.4, 20., 2.8] {
            target.pos[0] = x;
            sample(std::slice::from_ref(&target), 200, &|_| {
                Some(("demo".into(), 20))
            });
        }
        assert_eq!(recent(&target, 200)[0]["path"].as_array().unwrap().len(), 2);
        assert_eq!(recent(&attacker, 200)[0]["replayId"], "demo");
        target.world = "elsewhere".into();
        assert!(recent(&target, 200).as_array().unwrap().is_empty());
        assert!(recent(&attacker, 5000).as_array().unwrap().is_empty());
    }
    #[test]
    fn bounded_and_keeps_rejected_attacks() {
        let (tx, _) = std::sync::mpsc::sync_channel(1);
        let p = Player::new(1, [0; 16], "Example".into(), tx, [0., 64., 0.]);
        for i in 0..100 {
            let mut a = Attempt::new(&p, 2, i);
            a.result("Aim");
        }
        let log = snapshot();
        assert_eq!(log.as_array().unwrap().len(), 64);
        assert_eq!(log[0]["time"], 99);
        assert_eq!(log[0]["result"], "Aim");
    }
}
