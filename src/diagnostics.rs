//! Last combat decisions. Game-thread only; no file IO or chat content.
use super::*;
use serde::Serialize;
use std::{cell::RefCell, collections::VecDeque};

#[derive(Serialize)]
struct Strike {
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
pub(super) struct Attempt(Option<Strike>);
impl Attempt {
    pub(super) fn new(p: &Player, target: i32, time: u64) -> Self {
        Self(Some(Strike {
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
