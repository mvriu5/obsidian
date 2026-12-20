use super::*;

impl Practice {
    pub fn party_members(&self, id: i32) -> &[i32] {
        self.leader(id)
            .and_then(|leader| self.parties.get(&leader))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    fn leader(&self, id: i32) -> Option<i32> {
        self.parties
            .iter()
            .find_map(|(&head, team)| team.contains(&id).then_some(head))
    }
    pub(super) fn leave_party(&mut self, id: i32, out: &mut Vec<Action>) {
        self.requests
            .retain(|&to, (from, _)| to != id && *from != id);
        let Some(head) = self.leader(id) else { return };
        let mut team = self.parties.remove(&head).unwrap();
        team.retain(|p| *p != id);
        if let Some(&next) = team.first() {
            for &p in &team {
                out.push(Message(
                    p,
                    format!(
                        "{} hat die Party verlassen. Leitung: {}",
                        self.names[&id], self.names[&next]
                    ),
                ));
            }
            self.parties.insert(next, team);
        }
    }
    pub(super) fn party(
        &mut self,
        id: i32,
        args: &[&str],
        players: &[(i32, String)],
        now: u64,
        out: &mut Vec<Action>,
    ) {
        let reply = |msg: &str| Message(id, msg.into());
        let online = |who: i32| players.iter().any(|p| p.0 == who);
        let busy = |who: i32| !online(who) || self.queued(who) || self.arena(who).is_some();
        let head = self.leader(id);
        match args {
            ["leave"] => {
                if self.queued(id) {
                    self.clear(id, out)
                }
                self.leave_party(id, out);
                out.push(reply("Party verlassen."));
            }
            ["invite", name] => {
                let Some(&(to, _)) = players.iter().find(|p| p.1.eq_ignore_ascii_case(name)) else {
                    out.push(reply("Spieler nicht gefunden."));
                    return;
                };
                if to == id
                    || head.is_some_and(|h| h != id)
                    || self.leader(to).is_some()
                    || busy(to)
                    || busy(id)
                {
                    out.push(reply("Einladung nicht möglich."));
                    return;
                }
                if self.requests.contains_key(&to) {
                    out.push(reply("Spieler hat bereits eine offene Party-Einladung."));
                    return;
                }
                self.parties.entry(id).or_insert_with(|| vec![id]);
                self.requests.insert(to, (id, now.saturating_add(INVITE)));
                out.push(Message(
                    to,
                    format!(
                        "{} lädt dich in die Party ein. /party accept | 30 s gültig",
                        self.names[&id]
                    ),
                ));
                out.push(Message(
                    id,
                    format!("Party-Einladung an {}", self.names[&to]),
                ));
            }
            ["accept"] | ["accept", _] => {
                let Some(&(from, _)) = self.requests.get(&id) else {
                    out.push(reply("Keine offene Party-Einladung."));
                    return;
                };
                if head.is_some()
                    || busy(id)
                    || busy(from)
                    || args
                        .get(1)
                        .is_some_and(|s| !self.names[&from].eq_ignore_ascii_case(s))
                {
                    out.push(reply("Beitritt nicht möglich."));
                    return;
                }
                let team = &self.parties[&from];
                if team.len() >= 8 || team.iter().copied().any(busy) {
                    out.push(reply("Party voll oder bereits im Spiel."));
                    return;
                }
                self.requests.remove(&id);
                let team = self.parties.get_mut(&from).unwrap();
                team.push(id);
                for &p in team.iter() {
                    out.push(Message(
                        p,
                        format!("{} ist der Party beigetreten.", self.names[&id]),
                    ))
                }
            }
            ["split" | "ffa" | "2v2"] | ["split" | "ffa" | "2v2", _] => {
                if head != Some(id) {
                    out.push(reply("Nur die Party-Leitung kann starten."));
                    return;
                }
                let Some(kit) = Kit::parse(args.get(1).copied().unwrap_or("classic")) else {
                    out.push(reply(KITS));
                    return;
                };
                let team = &self.parties[&id];
                let mode = args[0];
                if mode == "ffa" && kit.objective() {
                    out.push(reply("Dieses Kit braucht zwei Teams. Nutze /party split."));
                    return;
                }
                if team.len() < 2
                    || (mode == "split" && !team.len().is_multiple_of(2))
                    || (mode == "2v2" && !matches!(team.len(), 2 | 4))
                {
                    out.push(reply("FFA ab zwei Spielern, Split mit gerader Anzahl, 2v2 mit zwei oder vier Spielern."));
                    return;
                }
                if team.iter().copied().any(busy) {
                    out.push(reply("Nicht alle Mitglieder sind verfügbar."));
                    return;
                }
                let entry = Entry {
                    since: now,
                    players: team.clone(),
                    kit,
                    ranked: false,
                };
                if mode == "2v2" && team.len() == 2 {
                    for &p in &entry.players {
                        self.clear(p, out);
                        out.push(Message(p, format!("Warteschlange: {} (2v2)", kit.name())));
                    }
                    self.waiting.push_back(entry);
                    self.pair(now, out);
                } else if let Some(arena) = self.free() {
                    self.start(arena, entry, mode != "ffa", now, out);
                } else {
                    out.push(reply("Alle Arenen belegt."))
                }
            }
            _ => {
                if let Some(h) = head {
                    let list = self.parties[&h]
                        .iter()
                        .map(|p| self.names[p].as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push(Message(id, format!("Party · {list}")));
                }
                out.push(reply(
                    "Party · /party invite <Name> | /party accept | /party leave",
                ));
                out.push(reply(
                    "Spielen · /party split [Kit] | /party ffa [Kit] | /party 2v2 [Kit]",
                ));
            }
        }
    }
}
