//! Ranked solo queues. All deadlines use server ticks. Queue filters are
//! session preferences and do not infer geography from an IP address.
use super::{Entry, Kit, Practice, SECOND};
use std::collections::{BTreeMap, VecDeque};

const PLACEMENTS: u32 = 5;
const MAX_WAIT: u64 = 60 * SECOND;
const KITS: usize = Kit::ALL.len();

#[derive(Copy, Clone)]
struct Skill {
    elo: i32,
    games: u32,
}
impl Default for Skill {
    fn default() -> Self {
        Self {
            elo: 1000,
            games: 0,
        }
    }
}
#[derive(Default)]
struct Profile {
    skills: [Skill; KITS],
    ping: u64,
    cap: Option<u64>,
    region: String,
    recent: VecDeque<i32>,
}

#[derive(Default)]
pub(super) struct Search {
    profiles: BTreeMap<i32, Profile>,
    average: [[Option<u64>; 2]; KITS],
    retry: Option<u64>,
}

impl Practice {
    pub fn update_profile(&mut self, id: i32, kit: Kit, elo: i32, ping: u64, games: u32) {
        let profile = self.search.profiles.entry(id).or_default();
        profile.skills[kit as usize] = Skill { elo, games };
        profile.ping = ping;
    }

    /// The current match kit, including warm-up and eliminated participants.
    pub fn kit(&self, id: i32) -> Option<Kit> {
        Some(self.arenas[self.arena(id)?].as_ref()?.kit)
    }

    /// Estimated seconds, using a moving average when no candidate exists.
    pub fn eta(&self, id: i32, now: u64) -> Option<u64> {
        let e = self.waiting.iter().find(|e| e.players.contains(&id))?;
        let known = self
            .waiting
            .iter()
            .filter(|other| !other.players.contains(&id) && other.bucket() == e.bucket())
            .filter_map(|other| self.search.compatibility(e, other).map(|p| p.0))
            .min();
        let ticks = known.map_or_else(
            || {
                let typical = self.search.average[e.kit as usize][usize::from(e.ranked)]
                    .unwrap_or(15 * SECOND);
                typical
                    .saturating_sub(now.saturating_sub(e.since))
                    .max(SECOND)
            },
            |ready| ready.saturating_sub(now),
        );
        Some(ticks.div_ceil(SECOND).max(1))
    }

    pub(super) fn status(&self, id: i32, now: u64) -> String {
        let Some(e) = self.waiting.iter().find(|e| e.players.contains(&id)) else {
            return "Du bist in keiner Warteschlange.".into();
        };
        let mut msg = format!(
            "{} · Wartezeit {}s · geschätzt noch {}s",
            e.kit.name(),
            now.saturating_sub(e.since) / SECOND,
            self.eta(id, now).unwrap_or_default()
        );
        if e.ranked {
            let played = self
                .search
                .profiles
                .get(&id)
                .map_or(0, |p| p.skills[e.kit as usize].games);
            if played < PLACEMENTS {
                msg.push_str(&format!(" · Platzierung {played}/{PLACEMENTS}"))
            }
        }
        msg
    }
}
impl Entry {
    fn bucket(&self) -> usize {
        self.kit as usize
            + KITS * (usize::from(self.ranked) + 2 * usize::from(self.players.len() == 2))
    }
}
impl Search {
    pub(super) fn wake(&mut self) {
        self.retry = Some(0);
    }
    pub(super) fn forget(&mut self, id: i32) {
        self.profiles.remove(&id);
        for p in self.profiles.values_mut() {
            p.recent.retain(|v| *v != id)
        }
    }
    pub(super) fn remember(&mut self, a: i32, b: i32) {
        for (id, other) in [(a, b), (b, a)] {
            let recent = &mut self.profiles.entry(id).or_default().recent;
            recent.retain(|v| *v != other);
            recent.push_front(other);
            recent.truncate(3);
        }
    }
    pub(super) fn filter(&mut self, id: i32, key: &str, value: &str) -> String {
        let p = self.profiles.entry(id).or_default();
        match key {
            "ping" => {
                let Ok(cap @ 0..=1000) = value.parse::<u64>() else {
                    return "Pinglimit in ms (0 bis 1000, 0 deaktiviert).".into();
                };
                p.cap = (cap != 0).then_some(cap);
                format!("Ranked-Pinglimit: {cap} ms (0 = aus)")
            }
            "region"
                if (1..=16).contains(&value.len())
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-') =>
            {
                p.region = if value == "any" {
                    String::new()
                } else {
                    value.to_string()
                };
                format!("Ranked-Region: {value}")
            }
            _ => "Region mit 1–16 Zeichen oder any.".into(),
        }
    }
    /// Earliest eligible tick, then preference score. Both players get
    /// the advertised search window. Ping and region remain hard filters.
    fn compatibility(&self, a: &Entry, b: &Entry) -> Option<(u64, u64)> {
        let start = a.since.max(b.since);
        if !a.ranked {
            return Some((start, 0));
        }
        let (i, j) = (a.players[0], b.players[0]);
        let default = Profile::default();
        let x = self.profiles.get(&i).unwrap_or(&default);
        let y = self.profiles.get(&j).unwrap_or(&default);
        if x.cap.is_some_and(|max| y.ping > max)
            || y.cap.is_some_and(|max| x.ping > max)
            || (!x.region.is_empty() && !y.region.is_empty() && x.region != y.region)
        {
            return None;
        }
        let k = a.kit as usize;
        let diff = u64::from(x.skills[k].elo.abs_diff(y.skills[k].elo));
        // Start at ±100 Elo and expand by 100 every five seconds.
        let mut delay = (diff.saturating_sub(100).div_ceil(100) * 5 * SECOND).min(MAX_WAIT);
        let mixed = (x.skills[k].games < PLACEMENTS) != (y.skills[k].games < PLACEMENTS);
        let repeat = x.recent.contains(&j) || y.recent.contains(&i);
        if mixed {
            delay = delay.max(10 * SECOND)
        }
        if repeat {
            delay = delay.max(20 * SECOND)
        }
        let score = diff
            .saturating_add(x.ping.abs_diff(y.ping) / 4)
            .saturating_add(100 * u64::from(mixed) + 500 * u64::from(repeat));
        Some((start.saturating_add(delay), score))
    }
    pub(super) fn due(&self, now: u64) -> bool {
        self.retry.is_some_and(|at| at <= now)
    }
    pub(super) fn select(&mut self, waiting: &VecDeque<Entry>, now: u64) -> Option<(usize, usize)> {
        self.retry = None;
        let mut buckets: [Vec<usize>; KITS * 4] = std::array::from_fn(|_| vec![]);
        for (i, e) in waiting.iter().enumerate() {
            buckets[e.bucket()].push(i)
        }
        let mut result = None;
        for group in buckets {
            for (offset, &i) in group.iter().enumerate() {
                if result.is_some_and(|(first, _)| i >= first) {
                    break;
                }
                let mut best = None;
                for &j in &group[offset + 1..] {
                    let Some((at, score)) = self.compatibility(&waiting[i], &waiting[j]) else {
                        self.retry = Some(
                            self.retry
                                .unwrap_or(u64::MAX)
                                .min(now.saturating_add(SECOND)),
                        );
                        continue;
                    };
                    if at > now {
                        self.retry = Some(self.retry.unwrap_or(u64::MAX).min(at));
                    } else if best.is_none_or(|(s, _)| score < s) {
                        best = Some((score, j));
                        if score == 0 {
                            break;
                        }
                    }
                }
                if let Some((_, j)) = best {
                    result = Some((i, j));
                    break;
                }
            }
        }
        if let Some((i, j)) = result {
            for entry in [&waiting[i], &waiting[j]] {
                let sample = now.saturating_sub(entry.since).min(600 * SECOND);
                let avg = &mut self.average[entry.kit as usize][usize::from(entry.ranked)];
                *avg = Some(avg.map_or(sample, |x| (3 * x + sample) / 4));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(p: &mut Practice, id: i32, line: &str, now: u64) {
        p.command(
            id,
            line,
            &[(1, "A".into()), (2, "B".into()), (3, "C".into())],
            now,
        );
    }
    fn join(p: &mut Practice, now: u64) {
        for id in 1..=2 {
            cmd(p, id, "ranked boxing", now)
        }
    }
    #[test]
    fn search_expands_at_deadline_and_does_not_skip_an_eligible_pair() {
        let mut p = Practice::default();
        p.update_profile(1, Kit::Boxing, 1000, 30, 6);
        p.update_profile(2, Kit::Boxing, 1300, 30, 6);
        join(&mut p, 0);
        assert_eq!(p.eta(1, 0), Some(10));
        p.tick(199);
        assert!(p.queued(1));
        p.tick(200);
        assert_eq!(p.kit(1), Some(Kit::Boxing));
        p.death(1);
        join(&mut p, 201);
        assert_eq!(p.eta(1, 201), Some(20));
        p.update_profile(3, Kit::Boxing, 1310, 30, 10);
        cmd(&mut p, 3, "ranked boxing", 202);
        assert!(p.queued(1));
        assert_eq!(p.arena(2), Some(0));
    }
    #[test]
    fn placement_waits_even_at_equal_elo() {
        let mut p = Practice::default();
        p.update_profile(1, Kit::Boxing, 1000, 30, 5);
        join(&mut p, 0);
        assert!(p.queued(1));
        p.tick(200);
        assert_eq!(p.arena(1), Some(0));
    }
    #[test]
    fn hard_limits_survive_widening() {
        let mut p = Practice::default();
        p.update_profile(1, Kit::Boxing, 1000, 160, 1);
        cmd(&mut p, 2, "queue ping 100", 0);
        cmd(&mut p, 1, "queue region eu", 0);
        cmd(&mut p, 2, "queue region us", 0);
        join(&mut p, 0);
        p.tick(9000);
        assert!(p.queued(1));
        cmd(&mut p, 2, "queue region any", 9001);
        assert!(p.queued(1));
        cmd(&mut p, 2, "queue ping 0", 9002);
        assert_eq!(p.arena(2), Some(0));
    }
    #[test]
    fn dohyo_is_exclusive_to_ring_kits() {
        let mut p = Practice::default();
        for kit in Kit::ALL {
            assert_eq!(Kit::parse(kit.name()), Some(kit));
            cmd(
                &mut p,
                1,
                if matches!(kit, Kit::Sumo | Kit::StickFight) {
                    "vote Oasis"
                } else {
                    "vote Dohyo"
                },
                0,
            );
            for id in 1..=2 {
                cmd(&mut p, id, &format!("queue {}", kit.name()), 0)
            }
            assert_eq!(
                p.map(1) == Some(6),
                matches!(kit, Kit::Sumo | Kit::StickFight)
            );
            cmd(&mut p, 2, "leave", 0);
        }
    }
}
