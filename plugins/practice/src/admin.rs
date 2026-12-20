use super::{Action, Practice};

impl Practice {
    /// Require the identity of the selected round, not just its recyclable slot.
    pub fn cancel_match(&mut self, slot: usize, start: u64, roster: &[i32]) -> Option<Action> {
        let entry = self.arenas.get_mut(slot)?;
        let duel = entry.as_ref()?;
        if duel.start != start || duel.players != roster {
            return None;
        }
        let duel = entry.take()?;
        self.search.wake();
        Some(Action::End {
            players: duel.players,
            arena: slot,
            winner: None,
            kit: duel.kit,
            ranked: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_cannot_hit_a_reused_arena() {
        let mut p = Practice::default();
        let roster = vec![(1, "Alex".into()), (2, "Steve".into())];
        p.command(1, "queue classic", &roster, 10);
        p.command(2, "queue classic", &roster, 10);
        let start = p.arenas[0].as_ref().unwrap().start;
        assert!(p.cancel_match(0, start + 1, &[1, 2]).is_none());
        assert!(p.cancel_match(0, start, &[3, 4]).is_none());
        assert!(matches!(
            p.cancel_match(0, start, &[1, 2]),
            Some(Action::End {
                winner: None,
                ranked: false,
                ..
            })
        ));
        assert!(p.cancel_match(0, start, &[1, 2]).is_none());
        assert_eq!(p.arena(1), None);
    }
}
