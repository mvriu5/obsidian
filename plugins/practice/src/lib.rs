//! Practice rules and matchmaking. Player IDs are valid for one connection.
//! The host owns the clock, world transitions and temporary inventories.
pub mod kits;
pub mod lobby;
pub mod maps;
use std::collections::{BTreeMap, VecDeque};

const SECOND: u64 = 20;
const INVITE: u64 = 30 * SECOND;
const COUNTDOWN: u64 = 3 * SECOND;
const LIMIT: u64 = 10 * 60 * SECOND;
const KITS: &str = "classic | nodebuff | combo | builduhc";
pub const MAPS: [&str; 3] = ["Citadel", "Oasis", "Glacier"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kit {
    Classic,
    NoDebuff,
    Combo,
    BuildUhc,
}
impl Kit {
    const ALL: [Self; 4] = [Self::Classic, Self::NoDebuff, Self::Combo, Self::BuildUhc];
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::NoDebuff => "nodebuff",
            Self::Combo => "combo",
            Self::BuildUhc => "builduhc",
        }
    }
    fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(name))
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Message(i32, String),
    Start {
        players: [i32; 2],
        arena: usize,
        kit: Kit,
    },
    End {
        players: [i32; 2],
        arena: usize,
    },
}
use Action::{End, Message, Start};

struct Challenge {
    from: i32,
    to: i32,
    kit: Kit,
    expires: u64,
}
struct Duel {
    kit: Kit,
    players: [i32; 2],
    start: u64,
    seconds: u64,
}

#[derive(Default)]
pub struct Practice {
    names: BTreeMap<i32, String>,
    waiting: VecDeque<(i32, Kit)>,
    invites: Vec<Challenge>,
    arenas: [Option<Duel>; MAPS.len()],
    next: usize,
}

impl Practice {
    pub fn arena(&self, id: i32) -> Option<usize> {
        self.arenas
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|m| m.players.contains(&id)))
    }
    pub fn building(&self, id: i32) -> bool {
        self.arenas
            .iter()
            .flatten()
            .any(|m| m.kit == Kit::BuildUhc && m.seconds == 0 && m.players.contains(&id))
    }
    pub fn fighting(&self, id: i32) -> bool {
        self.arenas
            .iter()
            .flatten()
            .any(|m| m.seconds == 0 && m.players.contains(&id))
    }
    fn free(&self) -> Option<usize> {
        (0..MAPS.len())
            .map(|i| (self.next + i) % MAPS.len())
            .find(|&i| self.arenas[i].is_none())
    }
    fn queued(&self, id: i32) -> bool {
        self.waiting.iter().any(|p| p.0 == id)
    }
    fn clear(&mut self, id: i32, out: &mut Vec<Action>) {
        self.waiting.retain(|p| p.0 != id);
        self.invites.retain(|c| {
            if c.from == id || c.to == id {
                let other = if c.from == id { c.to } else { c.from };
                out.push(Message(
                    other,
                    format!("Herausforderung mit {} beendet.", self.names[&id]),
                ));
                false
            } else {
                true
            }
        });
    }
    fn expire(&mut self, now: u64, out: &mut Vec<Action>) {
        self.invites.retain(|c| {
            if now < c.expires {
                return true;
            }
            for p in [c.from, c.to] {
                out.push(Message(p, "Herausforderung abgelaufen.".into()));
            }
            false
        });
    }
    fn start(
        &mut self,
        arena: usize,
        players: [i32; 2],
        kit: Kit,
        now: u64,
        out: &mut Vec<Action>,
    ) {
        for id in players {
            self.clear(id, out)
        }
        self.next = (arena + 1) % MAPS.len();
        self.arenas[arena] = Some(Duel {
            kit,
            players,
            start: now.saturating_add(COUNTDOWN),
            seconds: 3,
        });
        out.push(Start {
            players,
            arena,
            kit,
        });
        for (i, p) in players.into_iter().enumerate() {
            out.push(Message(
                p,
                format!(
                    "{} gegen {} auf {}. Start in 3...",
                    kit.name(),
                    self.names[&players[1 - i]],
                    MAPS[arena]
                ),
            ));
        }
    }
    fn pair(&mut self, now: u64, out: &mut Vec<Action>) {
        // The earliest completed pair wins a free arena. An unmatched kit
        // never blocks the front of another kit's queue.
        while let Some(arena) = self.free() {
            let mut first = [None; Kit::ALL.len()];
            let pair = self.waiting.iter().find_map(|&(id, kit)| {
                let slot = &mut first[kit as usize];
                slot.replace(id).map(|p| ([p, id], kit))
            });
            let Some((players, kit)) = pair else { break };
            self.start(arena, players, kit, now, out);
        }
    }
    pub fn command(
        &mut self,
        actor: i32,
        line: &str,
        players: &[(i32, String)],
        now: u64,
    ) -> Vec<Action> {
        let mut out = vec![];
        self.expire(now, &mut out);
        if !players.iter().any(|p| p.0 == actor) {
            return out;
        }
        // A command can arrive before the host's disconnect notification.
        // Match only the connections in the current availability snapshot.
        self.waiting
            .retain(|(id, _)| players.iter().any(|p| p.0 == *id));
        self.names.extend(players.iter().cloned());
        let normalized = line.to_ascii_lowercase();
        let words: Vec<_> = normalized.split_whitespace().collect();
        let reply = |msg: &str| Message(actor, msg.into());
        match words.as_slice() {
            ["practice"] | ["practice", "help"] => {
                out.push(reply(
                    "/obsidian queue [kit] | /obsidian duel <Name> [kit] | /obsidian kits",
                ));
                out.push(reply(
                    "/obsidian accept [Name] | /obsidian deny [Name] | /obsidian leave",
                ));
            }
            ["kits"] => out.push(reply(KITS)),
            ["leave"] => {
                if self.arena(actor).is_some() {
                    out.extend(self.death(actor));
                } else {
                    let text = if self.queued(actor) {
                        "Warteschlange verlassen."
                    } else if self
                        .invites
                        .iter()
                        .any(|c| c.from == actor || c.to == actor)
                    {
                        "Herausforderungen beendet."
                    } else {
                        "Du wartest auf kein Duell."
                    };
                    self.clear(actor, &mut out);
                    out.push(reply(text));
                }
            }
            _ if self.arena(actor).is_some() => {
                out.push(reply("Du spielst bereits. /obsidian leave zum Aufgeben."))
            }
            ["queue"] | ["queue", _] | ["duel", _] | ["duel", _, _] => {
                let queue = words[0] == "queue";
                let Some(kit) = Kit::parse(
                    words
                        .get(if queue { 1 } else { 2 })
                        .copied()
                        .unwrap_or("classic"),
                ) else {
                    out.push(reply(KITS));
                    return out;
                };
                if self.queued(actor) {
                    out.push(reply("Du wartest bereits. /obsidian leave zum Verlassen."));
                } else if queue {
                    self.clear(actor, &mut out);
                    self.waiting.push_back((actor, kit));
                    out.push(Message(actor, format!("Warteschlange: {}", kit.name())));
                    self.pair(now, &mut out);
                } else if let Some((to, name)) =
                    players.iter().find(|p| p.1.eq_ignore_ascii_case(words[1]))
                {
                    if *to == actor {
                        out.push(reply("Du kannst dich nicht selbst herausfordern."))
                    } else if self.queued(*to) || self.arena(*to).is_some() {
                        out.push(reply("Spieler ist bereits beschäftigt."))
                    } else if self.invites.iter().any(|c| c.from == actor) {
                        out.push(reply("Du hast bereits eine offene Herausforderung."))
                    } else {
                        self.invites.push(Challenge {
                            from: actor,
                            to: *to,
                            kit,
                            expires: now.saturating_add(INVITE),
                        });
                        out.push(Message(
                            actor,
                            format!("Herausforderung an {name} ({}, 30s).", kit.name()),
                        ));
                        let from = &self.names[&actor];
                        out.push(Message(*to,format!("{from} fordert dich heraus ({}). /obsidian accept {from} oder /obsidian deny {from} (30s)",kit.name())));
                    }
                } else {
                    out.push(reply("Spieler nicht gefunden."))
                }
            }
            ["accept" | "deny"] | ["accept" | "deny", _] => {
                let mut matching = self.invites.iter().enumerate().filter(|(_, c)| {
                    c.to == actor
                        && words
                            .get(1)
                            .is_none_or(|name| self.names[&c.from].eq_ignore_ascii_case(name))
                });
                if let Some((index, c)) = matching.next() {
                    if matching.next().is_some() {
                        out.push(reply(
                            "Mehrere Herausforderungen. Bitte gib einen Spielernamen an.",
                        ))
                    } else if words[0] == "deny" {
                        for id in [actor, c.from] {
                            out.push(Message(id, "Herausforderung abgelehnt.".into()))
                        }
                        self.invites.remove(index);
                    } else if !players.iter().any(|p| p.0 == c.from) {
                        self.invites.remove(index);
                        out.push(reply("Spieler nicht mehr verfuegbar."));
                    } else if let Some(arena) = self.free() {
                        let c = self.invites.remove(index);
                        self.start(arena, [c.from, actor], c.kit, now, &mut out);
                    } else {
                        out.push(reply("Alle Arenen belegt. Bitte erneut versuchen."))
                    }
                } else {
                    out.push(reply("Keine passende Herausforderung."))
                }
            }
            _ => out.push(reply("Hilfe mit /obsidian practice")),
        }
        out
    }
    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        let mut out = vec![];
        self.expire(now, &mut out);
        for (arena, slot) in self.arenas.iter_mut().enumerate() {
            let Some(m) = slot else { continue };
            let players = m.players;
            if now.saturating_sub(m.start) >= LIMIT {
                *slot = None;
                out.push(End { arena, players });
                for p in players {
                    out.push(Message(p, "Zeitlimit erreicht. Unentschieden.".into()))
                }
                continue;
            }
            let left = m.start.saturating_sub(now).div_ceil(SECOND);
            if left < m.seconds {
                m.seconds = left;
                for p in players {
                    out.push(Message(
                        p,
                        if left == 0 {
                            "Los!".into()
                        } else {
                            format!("Start in {left}...")
                        },
                    ))
                }
            }
        }
        self.pair(now, &mut out);
        out
    }
    fn finish(&mut self, id: i32, offline: bool) -> Vec<Action> {
        let mut out = vec![];
        self.clear(id, &mut out);
        if let Some(arena) = self.arena(id) {
            let players = self.arenas[arena].take().unwrap().players;
            out.push(End { arena, players });
            for p in players {
                if p != id {
                    out.push(Message(p, "Du hast gewonnen!".into()))
                } else if !offline {
                    out.push(Message(p, "Du hast verloren.".into()))
                }
            }
        }
        out
    }
    pub fn death(&mut self, id: i32) -> Vec<Action> {
        self.finish(id, false)
    }
    pub fn disconnect(&mut self, id: i32) -> Vec<Action> {
        let out = self.finish(id, true);
        self.names.remove(&id);
        out
    }
    pub fn reset(&mut self) -> Vec<Action> {
        let mut out = vec![];
        for (arena, slot) in self.arenas.iter().enumerate() {
            if let Some(m) = slot {
                out.push(End {
                    arena,
                    players: m.players,
                });
            }
        }
        *self = Self::default();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(pr: &mut Practice, id: i32, line: &str) -> Vec<Action> {
        let players: Vec<_> = (1..=12).map(|p| (p, format!("P{p}"))).collect();
        pr.command(id, line, &players, 0)
    }
    #[test]
    fn building_only_during_active_build_uhc() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue builduhc");
        cmd(&mut p, 2, "queue classic");
        cmd(&mut p, 3, "queue BuildUHC");
        assert!(!p.building(1));
        p.tick(60);
        assert!(p.building(1) && p.building(3) && !p.building(2));
        p.death(1);
        assert!(!p.building(3));
        cmd(&mut p, 2, "leave");
        cmd(&mut p, 2, "duel P3 builduhc");
        cmd(&mut p, 3, "accept");
        p.tick(60);
        assert!(p.building(2));
    }
    #[test]
    fn fifo_is_per_kit_and_rotates() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue combo");
        cmd(&mut p, 2, "queue");
        cmd(&mut p, 3, "queue classic");
        assert_eq!(p.arena(1), None);
        assert_eq!(p.arena(2), Some(0));
        assert_eq!(p.arena(3), Some(0));
        cmd(&mut p, 4, "queue combo");
        assert_eq!(p.arena(1), Some(1));
        assert!(!p.fighting(4));
        p.tick(59);
        assert!(!p.fighting(4));
        p.tick(60);
        assert!(p.fighting(4));
        assert!(p.tick(60).is_empty());
        assert!(p.death(1).contains(&End {
            players: [1, 4],
            arena: 1
        }));
        assert_eq!(p.arena(4), None);
        assert!(p.death(4).is_empty());
        assert!(p.fighting(3));
        p.tick(LIMIT + COUNTDOWN);
        assert_eq!(p.arena(2), None);
    }
    #[test]
    fn full_pool_reuses_freed_arena_in_order() {
        let mut p = Practice::default();
        for id in 1..=9 {
            cmd(&mut p, id, "queue");
        }
        assert_eq!(p.arena(7), None);
        assert!(p.disconnect(3).contains(&End {
            players: [3, 4],
            arena: 1
        }));
        assert!(p.tick(1).contains(&Start {
            players: [7, 8],
            arena: 1,
            kit: Kit::Classic
        }));
        assert_eq!(p.arena(9), None);
        assert_eq!(p.reset().len(), 3);
        assert!(p.tick(100).is_empty());
    }
    #[test]
    fn challenge_is_targeted_and_single_use() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "duel P1");
        cmd(&mut p, 1, "duel P2 invalid");
        assert!(p.invites.is_empty());
        cmd(&mut p, 1, "duel p2 NoDebuff");
        cmd(&mut p, 3, "duel P2");
        cmd(&mut p, 4, "accept P1");
        cmd(&mut p, 2, "accept");
        assert_eq!(p.arena(2), None);
        cmd(&mut p, 2, "deny p3");
        assert!(cmd(&mut p, 2, "accept").contains(&Start {
            players: [1, 2],
            arena: 0,
            kit: Kit::NoDebuff
        }));
        assert!(p.invites.is_empty());
        assert!(cmd(&mut p, 2, "leave").contains(&End {
            players: [1, 2],
            arena: 0
        }));
        cmd(&mut p, 2, "accept p1");
        assert_eq!(p.arena(2), None);
    }
    #[test]
    fn queued_connection_absent_from_roster_cannot_match() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "queue");
        p.command(2, "queue", &[(2, "P2".into())], 1);
        assert_eq!(p.arena(2), None);
        assert!(!p.queued(1));
        assert!(p.queued(2));
    }

    #[test]
    fn stale_requests_never_start_games() {
        let mut p = Practice::default();
        cmd(&mut p, 1, "duel p2");
        p.tick(INVITE);
        cmd(&mut p, 2, "accept");
        assert_eq!(p.arena(2), None);
        cmd(&mut p, 1, "duel p2");
        p.disconnect(1);
        assert!(p.invites.is_empty());
        cmd(&mut p, 2, "queue");
        cmd(&mut p, 2, "queue");
        assert_eq!(p.waiting.len(), 1);
        cmd(&mut p, 2, "leave");
        cmd(&mut p, 3, "queue");
        assert_eq!(p.arena(3), None);
    }
}
