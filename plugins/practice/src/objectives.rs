//! Two-sided Highlands objectives. Side zero spawns west (negative X).
//! The host owns block edits and applies Respawn before the next movement.
use super::{Action, Duel, Kit, Practice};

pub const BEDS: [[i32; 3]; 2] = [[-16, 65, 0], [16, 65, 0]];
pub const GOALS_TO_WIN: u8 = 5;

#[derive(Default)]
pub(super) struct State {
    destroyed: [bool; 2],
    goals: [u8; 2],
    // Repeated movement packets on a scoring pad count as one crossing.
    on_pad: Vec<i32>,
}

impl Kit {
    pub fn beds(self) -> bool {
        matches!(self, Self::BedFight | Self::FireballFight)
    }
    pub fn objective(self) -> bool {
        self.beds() || self == Self::Bridge
    }
}

impl Duel {
    fn enemy_bed(&self, id: i32, cell: [i32; 3]) -> Option<usize> {
        if !self.kit.beds() || self.seconds != 0 || !self.alive.contains(&id) {
            return None;
        }
        let enemy = 1 - self.side(id);
        (BEDS[enemy] == cell && !self.objective.destroyed[enemy]).then_some(enemy)
    }
}

impl Practice {
    pub fn can_break_bed(&self, id: i32, cell: [i32; 3]) -> bool {
        self.arena(id)
            .and_then(|arena| self.arenas[arena].as_ref()?.enemy_bed(id, cell))
            .is_some()
    }

    /// Call after the block change has been accepted, never on a mining preview.
    pub fn break_bed(&mut self, id: i32, cell: [i32; 3]) -> bool {
        let Some(arena) = self.arena(id) else {
            return false;
        };
        let m = self.arenas[arena].as_mut().unwrap();
        let Some(enemy) = m.enemy_bed(id, cell) else {
            return false;
        };
        m.objective.destroyed[enemy] = true;
        true
    }

    pub fn bed_alive(&self, id: i32) -> bool {
        self.arena(id).is_some_and(|n| {
            let m = self.arenas[n].as_ref().unwrap();
            m.kit.beds() && !m.objective.destroyed[m.side(id)]
        })
    }

    pub(super) fn respawns(&self, id: i32) -> bool {
        self.arena(id).is_some_and(|n| {
            let m = self.arenas[n].as_ref().unwrap();
            m.alive.contains(&id) && (m.kit == Kit::Bridge || self.bed_alive(id))
        })
    }

    /// Score in west, east order.
    pub fn goals(&self, id: i32) -> Option<[u8; 2]> {
        let m = self.arenas[self.arena(id)?].as_ref()?;
        (m.kit == Kit::Bridge).then_some(m.objective.goals)
    }

    /// Accept only a player's validated feet position within the opposing 3x3 pad.
    pub fn goal(&mut self, id: i32, [x, y, z]: [f64; 3]) -> Vec<Action> {
        let Some(arena) = self.arena(id) else {
            return Vec::new();
        };
        let m = self.arenas[arena].as_mut().unwrap();
        if m.kit != Kit::Bridge || m.seconds > 0 || !m.alive.contains(&id) {
            return Vec::new();
        }
        let side = m.side(id);
        let center = f64::from(BEDS[1 - side][0]) + 0.5;
        if !(center - 1.5..center + 1.5).contains(&x)
            || !(-1.0..2.0).contains(&z)
            || !(64.95..65.1).contains(&y)
        {
            m.objective.on_pad.retain(|p| *p != id);
            return Vec::new();
        }
        if m.objective.on_pad.contains(&id) {
            return Vec::new();
        }
        m.objective.on_pad.push(id);
        m.objective.goals[side] += 1;
        let [a, b] = m.objective.goals;
        let mut out: Vec<_> = m
            .players
            .iter()
            .map(|&p| {
                Action::Message(
                    p,
                    format!("Bridge · Team {} erzielt einen Punkt! {a} : {b}", side + 1),
                )
            })
            .collect();
        if m.objective.goals[side] >= GOALS_TO_WIN {
            out.extend(self.complete(arena, id, None));
        } else {
            out.extend(m.alive.iter().copied().map(Action::Respawn));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn begin(kit: Kit) -> Practice {
        let mut p = Practice::default();
        for id in [1, 2] {
            p.command(
                id,
                &format!("queue {}", kit.name()),
                &[(1, "A".into()), (2, "B".into())],
                0,
            );
        }
        assert_eq!(p.map(1), Some(3));
        p
    }
    #[test]
    fn beds_must_be_destroyed_by_opponents_before_final_kill() {
        for kit in [Kit::BedFight, Kit::FireballFight] {
            let mut p = begin(kit);
            assert!(!p.break_bed(1, BEDS[1]));
            p.tick(60);
            assert!(p.building(1));
            assert_eq!(p.death(2), [Action::Respawn(2)]);
            assert!(!p.break_bed(1, BEDS[0]));
            assert!(!p.break_bed(1, [16, 64, 0]));
            assert!(p.can_break_bed(1, BEDS[1]));
            assert!(p.break_bed(1, BEDS[1]));
            assert!(!p.break_bed(1, BEDS[1]));
            assert!(p.bed_alive(1) && !p.bed_alive(2));
            assert!(matches!(
                p.death(2).first(),
                Some(Action::End {
                    winner: Some(1),
                    ..
                })
            ));
        }
    }
    #[test]
    fn bridge_scores_once_per_crossing_and_wins_at_five() {
        let mut p = begin(Kit::Bridge);
        let east = [16.5, 65., 0.5];
        let west = [-16.5, 65., 0.5];
        assert!(p.goal(1, east).is_empty());
        p.tick(60);
        assert!(p.goal(1, west).is_empty());
        assert!(p.goal(2, [-16.5, 67., 0.5]).is_empty());
        assert_eq!(p.death(2), [Action::Respawn(2)]);
        for n in 1..5 {
            let actions = p.goal(1, east);
            assert!(actions.contains(&Action::Respawn(1)) && actions.contains(&Action::Respawn(2)));
            assert!(p.goal(1, east).is_empty());
            assert_eq!(p.goals(2), Some([n, 0]));
            assert!(p.goal(1, west).is_empty());
        }
        assert!(p.goal(1, east).iter().any(|a| matches!(
            a,
            Action::End {
                winner: Some(1),
                ..
            }
        )));
        assert!(p.arena(2).is_none());
    }
    #[test]
    fn protected_player_can_still_forfeit() {
        let mut p = begin(Kit::BedFight);
        let actions = p.command(1, "leave", &[(1, "A".into()), (2, "B".into())], 10);
        assert!(actions.iter().any(|a| matches!(
            a,
            Action::End {
                winner: Some(2),
                ..
            }
        )));
    }
}
