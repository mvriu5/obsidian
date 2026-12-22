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
    // Prefer the nearest ledge. Legacy fluids look up to four further
    // horizontal steps ahead and never turn straight back.
    fn outlet(&self, w: &str, p: Cell, prev: Cell, remaining: u8) -> u8 {
        let down = offset(p, FACES[0]);
        if down[1] >= 64 && !self.protected(w, down) && matches!(self.state(w, down), 0 | 4962) {
            return 0;
        }
        if remaining == 0 || p[1] <= 64 {
            return u8::MAX;
        }
        FACES[2..]
            .iter()
            .map(|&d| offset(p, d))
            .filter(|&q| q != prev && matches!(self.state(w, q), 0 | 4962) && !self.protected(w, q))
            .map(|q| self.outlet(w, q, p, remaining - 1).saturating_add(1))
            .min()
            .unwrap_or(u8::MAX)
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
        // Contact from above and from the side must not wait for a slower lava tick.
        if base == 89 {
            for q in sides.clone().chain([below]) {
                let lava = self.state(w, q);
                if liquid(lava) == 105 {
                    self.change(w, q, if lava == 105 { 4925 } else { 14 }, out);
                }
            }
        }
        if base == 105 && liquid(under) == 89 {
            self.change(w, below, 1, out);
            return;
        }
        if (under == 0 || under == 4962) && below[1] >= 64 && !self.protected(w, below) {
            self.change(w, below, base + 8, out);
            return;
        } else if liquid(under) == base && (depth != 0 || under == base + 8) {
            return;
        }
        let next = depth % 8 + cost;
        if next >= 8 {
            return;
        }
        let mut routes = [None; 4];
        let mut best = u8::MAX;
        for (i, q) in sides.enumerate() {
            let n = self.state(w, q);
            if self.protected(w, q)
                || !(n == 0 || n == 4962 || (liquid(n) == base && (next..8).contains(&(n - base))))
            {
                continue;
            }
            let distance = self.outlet(w, q, p, 4);
            best = best.min(distance);
            routes[i] = Some((q, distance));
        }
        for (q, distance) in routes.into_iter().flatten() {
            if distance == best {
                self.change(w, q, base + next, out);
            }
        }
    }

    // Resolve blast exposure against the original terrain so a block
    // removed by this blast cannot expose another one behind it.
    pub fn explode(&mut self, w: &str, origin: Point) -> Vec<(Cell, Packet)> {
        if !origin
            .iter()
            .all(|v| v.is_finite() && v.abs() < 30_000_000.)
        {
            return vec![];
        }
        let center = origin.map(|v| v.floor() as i32);
        let mut targets = Vec::new();
        for x in -2..=2 {
            for z in -2..=2 {
                for y in -2..=2 {
                    let p = offset(center, [x, y, z]);
                    if !matches!(
                        self.state(w, p),
                        15 | 661 | 2409 | 2411 | 2415 | 9184 | 9190 | 9191 | 10478 | 25219
                    ) {
                        continue;
                    }
                    let delta: Point = std::array::from_fn(|i| f64::from(p[i]) + 0.5 - origin[i]);
                    if delta.iter().map(|d| d * d).sum::<f64>() > 4. {
                        continue;
                    }
                    if (1..=8).all(|step| {
                        let q = std::array::from_fn(|i| {
                            (origin[i] + delta[i] * f64::from(step) / 8.).floor() as i32
                        });
                        q == p || self.state(w, q) == 0
                    }) {
                        targets.push(p);
                    }
                }
            }
        }
        targets
            .into_iter()
            .filter(|&p| self.edit(w, p, 0))
            .map(|p| (p, update(p, 0)))
            .collect()
    }
    #[cfg(test)]
    pub fn advance(&mut self, w: &str, occupants: &[Point], limit: usize) -> Vec<(Cell, Packet)> {
        self.advance_near(w, occupants, limit, &[], 0)
    }

    pub fn advance_near(
        &mut self,
        w: &str,
        occupants: &[Point],
        limit: usize,
        views: &[Column],
        radius: i32,
    ) -> Vec<(Cell, Packet)> {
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
            if !views.is_empty() {
                let [x, z] = column(p);
                if !views
                    .iter()
                    .any(|&[cx, cz]| (x - cx).abs() <= radius && (z - cz).abs() <= radius)
                {
                    // Bound the cost of checking distant cells. A newly arrived
                    // player can wait up to one second for offscreen flow.
                    queue.insert((self.clock + 20, p));
                    continue;
                }
            }
            let id = self.state(w, p);
            if matches!(id, 121 | 127) {
                let q = offset(p, FACES[0]);
                if q[1] >= 64
                    && !self.protected(w, p)
                    && !self.protected(w, q)
                    && matches!(self.state(w, q), 0 | 89..=120 | 4962)
                {
                    if occupants.iter().any(|&a| overlaps(a, q)) {
                        self.schedule(w, p);
                        continue;
                    }
                    self.change(w, p, 0, &mut out);
                    if self.state(w, p) == 0 {
                        self.change(w, q, id, &mut out);
                    }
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
    fn copy_isolation_blast_and_region_protection() {
        let mut b = Blocks::default();
        let cells = [([0, 65, 0], 2409), ([0, 65, 1], 2409), ([1, 65, 0], 1)];
        b.restore("source", &cells).unwrap();
        b.copy_world("source", "dest").unwrap();
        b.set_regions(BTreeMap::from([(
            "dest".into(),
            vec![crate::settings::Region {
                min: [0, 65, 1],
                max: [0, 65, 1],
            }],
        )]));
        assert_eq!(b.explode("dest", [0.5, 65., 0.5]).len(), 1);
        assert_eq!(b.state("source", [0, 65, 0]), 2409);
        assert_eq!(b.state("dest", [0, 65, 0]), 0);
        assert_eq!(b.state("dest", [0, 65, 1]), 2409);
        assert_eq!(b.state("dest", [1, 65, 0]), 1);
    }
    #[test]
    fn distant_falling_block_sleeps_and_resumes() {
        let mut b = Blocks::default();
        let cell = [-49, 65, 0];
        b.restore("w", &[(cell, 121)]).unwrap();
        for _ in 0..3 {
            b.next_tick();
            b.advance_near("w", &[], 32, &[[0, 0]], 3);
        }
        assert_eq!(b.state("w", cell), 121);
        for _ in 0..21 {
            b.next_tick();
            b.advance_near("w", &[], 32, &[[-1, 0]], 3);
        }
        assert_eq!(b.state("w", [-49, 64, 0]), 121);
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
    fn stream_follows_the_nearest_ledge_and_water_cools_lava_on_contact() {
        let mut b = Blocks::default();
        b.restore(
            "w",
            &[
                ([0, 65, 0], 89),
                ([0, 64, 0], 1),
                ([-1, 64, 0], 1),
                ([0, 64, -1], 1),
                ([0, 64, 1], 1),
                ([12, 64, 0], 89),
                ([13, 64, 0], 105),
                ([11, 64, 0], 107),
            ],
        )
        .unwrap();
        run(&mut b, 10);
        assert_eq!(b.state("w", [1, 65, 0]), 90);
        assert_eq!(b.state("w", [-1, 65, 0]), 0);
        assert_eq!(b.state("w", [13, 64, 0]), 4925);
        assert_eq!(b.state("w", [11, 64, 0]), 14);
    }
    #[test]
    fn water_heads_for_a_ledge_four_steps_past_its_first_cell() {
        // A stone floor at y=64 with a single hole along +x.
        for (hole, straight) in [(5, true), (6, false)] {
            let mut b = Blocks::default();
            let mut cells = vec![([0, 65, 0], 89)];
            for x in -9..=9 {
                for z in -9..=9 {
                    if [x, z] != [hole, 0] {
                        cells.push(([x, 64, z], 1));
                    }
                }
            }
            b.restore("w", &cells).unwrap();
            run(&mut b, 6);
            assert_eq!(b.state("w", [1, 65, 0]), 90);
            assert_eq!(b.state("w", [-1, 65, 0]) == 0, straight);
        }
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
