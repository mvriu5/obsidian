//! Sparse scheduled updates. Only affected cells and immediate neighbours wake up.
use super::*;

fn offset(a: Cell, b: Cell) -> Cell {
    std::array::from_fn(|i| a[i] + b[i])
}
fn liquid(s: i32) -> i32 {
    match s {
        89..=104 => 89,
        105..=120 => 105,
        _ => 0,
    }
}
impl Blocks {
    pub(super) fn schedule(&mut self, w: &str, p: Cell) {
        self.schedule_state(w, p, self.state(w, p));
    }
    pub(super) fn schedule_state(&mut self, w: &str, p: Cell, s: i32) {
        let delay = match s {
            121 | 127 => 2,
            89..=104 => 5,
            105..=120 => 30,
            _ => return,
        };
        self.maps
            .get_mut(w)
            .unwrap()
            .active
            .insert((self.clock + delay, p));
    }
    pub(super) fn wake(&mut self, w: &str, p: Cell) {
        self.schedule(w, p);
        for d in FACES {
            self.schedule(w, offset(p, d))
        }
    }
    fn change(&mut self, w: &str, p: Cell, id: i32, out: &mut Vec<(Cell, Packet)>) {
        let old = self.state(w, p);
        if old == id
            || p[1] < 64
            || p[1] >= 320
            || p[0].unsigned_abs() > 29_999_984
            || p[2].unsigned_abs() > 29_999_984
        {
            return;
        }
        if old != 0 && !self.edit(w, p, 0) {
            return;
        }
        if id == 0 || self.edit(w, p, id) {
            out.push((p, update(p, id)))
        }
    }
    fn flow(&mut self, w: &str, p: Cell, out: &mut Vec<(Cell, Packet)>) {
        let s = self.state(w, p);
        let base = liquid(s);
        if base == 0 {
            return;
        }
        let below = offset(p, FACES[0]);
        let under = self.state(w, below);
        let sides = FACES[2..].iter().map(|&d| offset(p, d));
        let above = self.state(w, offset(p, FACES[1]));
        if base == 105
            && (liquid(above) == 89 || sides.clone().any(|q| liquid(self.state(w, q)) == 89))
        {
            self.change(w, p, if s == 105 { 4925 } else { 14 }, out);
            return;
        }
        let cost = if base == 89 { 1 } else { 2 };
        let mut depth = s - base;
        if depth != 0 {
            // A stream needs an upstream source. Recompute depth when support
            // changes, including when a bucket removes the original source.
            let mut best = 8;
            let mut sources = 0;
            for q in sides.clone() {
                let n = self.state(w, q);
                if liquid(n) != base {
                    continue;
                }
                if n == base {
                    sources += 1
                }
                if n == base || self.state(w, offset(q, FACES[0])) != 0 {
                    best = best.min((n - base) % 8 + cost);
                }
            }
            depth = if base == 89 && sources >= 2 && (blocks_motion(under) || under == 89) {
                0
            } else if liquid(above) == base {
                8
            } else if best >= 8 {
                self.change(w, p, 0, out);
                return;
            } else {
                best
            };
            if depth != s - base {
                self.change(w, p, base + depth, out);
                return;
            }
        }
        if base == 105 && liquid(under) == 89 {
            self.change(w, below, 1, out);
            return;
        }
        if under == 0 || under == 4962 {
            self.change(w, below, base + 8, out);
            return;
        } else if liquid(under) == base && (depth != 0 || under == base + 8) {
            return;
        }
        let next = depth % 8 + cost;
        if next >= 8 {
            return;
        }
        for q in sides {
            let n = self.state(w, q);
            if n == 0 || n == 4962 || (liquid(n) == base && n - base > next && n - base < 8) {
                self.change(w, q, base + next, out)
            }
        }
    }

    pub fn advance(&mut self, w: &str, occupants: &[Point], limit: usize) -> Vec<(Cell, Packet)> {
        let mut out = Vec::new();
        for _ in 0..limit {
            let Some(queue) = self.maps.get_mut(w).map(|m| &mut m.active) else {
                break;
            };
            let Some(&(due, p)) = queue.first() else {
                break;
            };
            if due > self.clock {
                break;
            }
            queue.pop_first();
            let id = self.state(w, p);
            if matches!(id, 121 | 127) {
                let q = offset(p, FACES[0]);
                if matches!(self.state(w, q), 0 | 89..=120 | 4962) {
                    if occupants.iter().any(|&a| overlaps(a, q)) {
                        self.schedule(w, p);
                        continue;
                    }
                    self.change(w, p, 0, &mut out);
                    self.change(w, q, id, &mut out);
                }
            } else {
                self.flow(w, p, &mut out)
            }
        }
        out
    }
    pub fn next_tick(&mut self) {
        self.clock += 1
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(b: &mut Blocks, ticks: usize) {
        for _ in 0..ticks {
            b.next_tick();
            b.advance("w", &[], 512);
        }
    }
    #[test]
    fn bounded_stream_drains_and_reloads() {
        let mut b = Blocks::default();
        assert!(b.edit("w", [0, 64, 0], 89));
        run(&mut b, 50);
        assert_eq!(b.state("w", [7, 64, 0]), 96);
        assert_eq!(b.state("w", [8, 64, 0]), 0);
        let saved = b.snapshot("w");
        b.restore("w", &saved).unwrap();
        assert!(b.edit("w", [0, 64, 0], 0));
        run(&mut b, 110);
        assert!(b.snapshot("w").is_empty());
    }
    #[test]
    fn gravity_support_and_mixing() {
        let mut b = Blocks::default();
        b.restore(
            "w",
            &[
                ([0, 68, 0], 121),
                ([0, 69, 0], 127),
                ([5, 64, 0], 105),
                ([6, 64, 0], 89),
            ],
        )
        .unwrap();
        run(&mut b, 32);
        assert_eq!(b.state("w", [0, 64, 0]), 121);
        assert_eq!(b.state("w", [0, 65, 0]), 127);
        assert_eq!(b.state("w", [5, 64, 0]), 4925);
        b.edit("w", [0, 64, 0], 0);
        run(&mut b, 4);
        assert_eq!(b.state("w", [0, 64, 0]), 127);
    }
    #[test]
    fn vertical_water_column_on_floor_and_source_renewal() {
        let mut b = Blocks::default();
        b.restore(
            "w",
            &[([0, 67, 0], 89), ([12, 64, 0], 89), ([14, 64, 0], 89)],
        )
        .unwrap();
        run(&mut b, 30);
        assert_eq!(b.state("w", [0, 64, 0]), 97);
        assert_eq!(b.state("w", [1, 64, 0]), 90);
        assert_eq!(b.state("w", [13, 64, 0]), 89);
    }
}
