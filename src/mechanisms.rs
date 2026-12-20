use super::*;

fn offset(p: Cell, dir: usize) -> Cell {
    std::array::from_fn(|i| p[i] + FACES[dir][i])
}

impl Blocks {
    pub fn hoppers(&self, world: &str) -> Vec<Cell> {
        self.maps
            .get(world)
            .map(|m| m.hoppers.iter().copied().collect())
            .unwrap_or_default()
    }

    fn powered(&self, world: &str, p: Cell) -> bool {
        (0..6).any(|d| self.state(world, offset(p, d)) == 13491)
    }

    pub fn hopper_output(&self, world: &str, p: Cell) -> Option<Cell> {
        let id = self.state(world, p);
        if !(13493..=13497).contains(&id) || self.powered(world, p) {
            return None;
        }
        Some(offset(p, [0, 2, 3, 4, 5][(id - 13493) as usize]))
    }

    pub fn chest_pair(&self, world: &str, p: Cell) -> Option<[Cell; 2]> {
        let id = self.state(world, p);
        if !(5543..=5566).contains(&id) {
            return None;
        }
        let face = (id - 5543) / 6;
        let half = (id - 5543) % 6 / 2;
        if half == 0 {
            return None;
        }
        let dir = [5, 4, 2, 3][face as usize] ^ usize::from(half == 2);
        let q = offset(p, dir);
        let other = self.state(world, q);
        if !(5543..=5566).contains(&other) || (other - 5543) / 2 != face * 3 + 3 - half {
            return None;
        }
        // Java renders the right half in the first three rows.
        Some(if half == 2 { [p, q] } else { [q, p] })
    }

    // Only change properties of existing blocks within the current edit revision.
    fn properties(&mut self, world: &str, p: Cell, id: i32) {
        if let Some(slot) = self
            .maps
            .get_mut(world)
            .and_then(|m| m.columns.get_mut(&column(p)))
            .and_then(|c| Arc::make_mut(c).get_mut(&p))
        {
            *slot = id;
        }
    }

    fn refresh_hopper(&mut self, world: &str, p: Cell) {
        let id = self.state(world, p);
        if (13493..=13502).contains(&id) {
            self.properties(
                world,
                p,
                13493 + (id - 13493) % 5 + 5 * i32::from(self.powered(world, p)),
            );
        }
    }

    pub(super) fn refresh_mechanisms(&mut self, world: &str, p: Cell, old: i32, new: i32) {
        if new == 5544 {
            for dir in 2..6 {
                let q = offset(p, dir);
                let id = self.state(world, q);
                if (5543..=5566).contains(&id) && (id - 5543) % 6 < 2 {
                    let left = if dir >= 4 { 5546 } else { 5564 };
                    let right = left + 2;
                    let first = dir % 2 == 1;
                    self.properties(world, p, if first { left } else { right });
                    self.properties(
                        world,
                        q,
                        if first { right } else { left } - i32::from(id % 2 == 1),
                    );
                    break;
                }
            }
        }
        if (5543..=5566).contains(&old) {
            for d in 2..6 {
                let q = offset(p, d);
                let id = self.state(world, q);
                if (5543..=5566).contains(&id) && self.chest_pair(world, q).is_none() {
                    self.properties(world, q, id - ((id - 5543) % 6 / 2) * 2);
                }
            }
        }
        self.refresh_hopper(world, p);
        if old == 13491 || new == 13491 {
            for d in 0..6 {
                self.refresh_hopper(world, offset(p, d))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves_stay_paired_across_chunk_boundary_and_reload() {
        for d in [2, 3, 4, 5] {
            let mut b = Blocks::default();
            let p = [0, 64, 0];
            let q = offset(p, d);
            let r = offset(q, d);
            for x in [p, q, r] {
                assert!(b.edit("w", x, 5544))
            }
            let pair = b.chest_pair("w", p).unwrap();
            assert_eq!(b.chest_pair("w", q), Some(pair));
            assert_eq!(b.chest_pair("w", r), None);
            let data = [p, q, r].map(|x| (x, b.state("w", x)));
            b.restore("w", &data).unwrap();
            assert_eq!(b.chest_pair("w", p), Some(pair));
            assert!(b.edit("w", p, 0));
            assert_eq!((b.state("w", q) - 5543) % 6, 1);
        }
    }
    #[test]
    fn powered_hopper_keeps_direction() {
        let mut b = Blocks::default();
        let p = [0, 65, 0];
        let switch = [0, 66, 0];
        b.edit("w", p, 13496);
        assert_eq!(b.hoppers("w"), vec![p]);
        b.edit("w", switch, 13491);
        assert_eq!(b.hopper_output("w", p), None);
        b.edit("w", switch, 0);
        assert_eq!(b.hopper_output("w", p), Some([-1, 65, 0]));
        b.edit("w", p, 0);
        assert!(b.hoppers("w").is_empty());
    }
}
