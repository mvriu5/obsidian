//! Practice friends and preferences use stable player keys, never session IDs.
use super::Player;
use crate::ui::{self, Effect};
use rusqlite::{Connection, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS social_profiles(
 profile TEXT PRIMARY KEY, name TEXT NOT NULL, particles INTEGER NOT NULL DEFAULT 1,
 scoreboard INTEGER NOT NULL DEFAULT 1, requests INTEGER NOT NULL DEFAULT 1,
 portals INTEGER NOT NULL DEFAULT 1, effect TEXT NOT NULL DEFAULT 'spark'
);
CREATE TABLE IF NOT EXISTS social_links(
 sender TEXT NOT NULL REFERENCES social_profiles(profile),
 recipient TEXT NOT NULL REFERENCES social_profiles(profile),
 accepted INTEGER NOT NULL DEFAULT 0, CHECK(sender<>recipient),
 PRIMARY KEY(sender,recipient)
);
CREATE UNIQUE INDEX IF NOT EXISTS social_pair ON social_links(
 min(sender,recipient), max(sender,recipient)
);
CREATE INDEX IF NOT EXISTS social_incoming ON social_links(recipient,accepted);";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) particles: bool,
    pub(super) scoreboard: bool,
    pub(super) requests: bool,
    pub(super) portals: bool,
    pub(super) messages: bool,
    pub(super) badge: &'static str,
    reply: Option<i32>,
    last_message: Option<u64>,
    pub(super) effect: &'static str,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            particles: true,
            scoreboard: true,
            requests: true,
            portals: true,
            effect: "spark",
            messages: true,
            badge: "none",
            reply: None,
            last_message: None,
        }
    }
}

pub(super) const TAGS: [(&str, &str); 5] = [
    ("none", ""),
    ("star", "§6★ §r"),
    ("moon", "§d☾ §r"),
    ("gem", "§b◆ §r"),
    ("heart", "§c♥ §r"),
];
pub(super) fn tag(s: Settings) -> &'static str {
    TAGS.iter().find(|t| t.0 == s.badge).map_or("", |t| t.1)
}
fn badge(name: &str) -> Option<&'static str> {
    TAGS.iter().find(|t| t.0 == name).map(|t| t.0)
}
const EFFECTS: [&str; 5] = ["none", "hearts", "portal", "spark", "cloud"];
fn effect_name(s: &str) -> Option<&'static str> {
    EFFECTS.into_iter().find(|&v| v == s)
}

fn open() -> rusqlite::Result<Connection> {
    let c = Connection::open("worlds/practice.sqlite3")?;
    c.busy_timeout(std::time::Duration::from_millis(25))?;
    c.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(c)
}

fn register(db: &Connection, key: &str, name: &str) -> rusqlite::Result<Settings> {
    db.execute_batch(SCHEMA)?;
    for (field, sql) in [
        (
            "badge",
            "ALTER TABLE social_profiles ADD COLUMN badge TEXT NOT NULL DEFAULT 'none'",
        ),
        (
            "messages",
            "ALTER TABLE social_profiles ADD COLUMN messages INTEGER NOT NULL DEFAULT 1",
        ),
    ] {
        if !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('social_profiles') WHERE name=?)",
            [field],
            |r| r.get::<_, bool>(0),
        )? {
            db.execute_batch(sql)?;
        }
    }
    db.execute(
        "INSERT INTO social_profiles(profile,name) VALUES(?1,?2)
        ON CONFLICT(profile) DO UPDATE SET name=excluded.name WHERE name<>excluded.name",
        [key, name],
    )?;
    db.query_row(
        "SELECT particles,scoreboard,requests,portals,effect,badge,messages FROM social_profiles WHERE profile=?",
        [key],
        |r| {
            Ok(Settings {
                particles: r.get(0)?,
                scoreboard: r.get(1)?,
                requests: r.get(2)?,
                portals: r.get(3)?,
                badge:badge(&r.get::<_,String>(5)?).unwrap_or("none"),messages:r.get(6)?,reply:None,last_message:None, effect: effect_name(&r.get::<_, String>(4)?).unwrap_or("none"),
            })
        },
    )
}

pub(super) fn load(a: &mut Player) {
    match open().and_then(|db| register(&db, &a.key(), &a.name)) {
        Ok(settings) => a.social = settings,
        Err(e) => eprintln!("Practice social profile unavailable: {e}"),
    }
}

fn save(c: &Connection, key: &str, s: Settings) -> rusqlite::Result<()> {
    let n=c.execute("UPDATE social_profiles SET particles=?,scoreboard=?,requests=?,portals=?,effect=?,badge=?,messages=? WHERE profile=?",
        params![s.particles,s.scoreboard,s.requests,s.portals,s.effect,s.badge,s.messages,key])?;
    if n == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

fn names(c: &Connection, key: &str, accepted: bool) -> rusqlite::Result<Vec<String>> {
    let mut q = c.prepare(
        "SELECT p.name FROM social_links l JOIN social_profiles p
        ON p.profile=CASE WHEN sender=?1 THEN recipient ELSE sender END
        WHERE (recipient=?1 OR (sender=?1 AND ?2)) AND accepted=?2 ORDER BY p.name COLLATE NOCASE",
    )?;
    q.query_map(params![key, accepted], |r| r.get(0))?.collect()
}

pub(super) fn friends(a: &Player) -> Vec<String> {
    open()
        .and_then(|db| names(&db, &a.key(), true))
        .unwrap_or_default()
}
pub(super) fn invites(a: &Player) -> Vec<String> {
    open()
        .and_then(|db| names(&db, &a.key(), false))
        .unwrap_or_default()
}

fn request(c: &Connection, me: &str, other: &str) -> rusqlite::Result<bool> {
    Ok(c.execute("INSERT OR IGNORE INTO social_links(sender,recipient)
        SELECT ?1,?2 WHERE ?1<>?2 AND EXISTS(SELECT 1 FROM social_profiles WHERE profile=?2 AND requests=1)
        AND (SELECT count(*) FROM social_links WHERE sender=?1 AND accepted=0)<32
        AND (SELECT count(*) FROM social_links WHERE recipient=?2 AND accepted=0)<32",
        [me,other])?==1)
}

// Only the recipient can accept. Offline friends can be removed by name.
fn resolve(c: &Connection, me: &str, action: &str, name: &str) -> rusqlite::Result<Option<String>> {
    let removing = action == "remove";
    let mut q = c.prepare(
        "SELECT p.profile FROM social_links l JOIN social_profiles p
        ON p.profile=CASE WHEN sender=?1 THEN recipient ELSE sender END
        WHERE (recipient=?1 OR (sender=?1 AND ?2)) AND accepted=?2
        AND p.name=?3 COLLATE NOCASE LIMIT 2",
    )?;
    let mut rows = q.query(params![me, removing, name])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let other: String = row.get(0)?;
    if rows.next()?.is_some() {
        return Ok(None);
    }
    let sql = match action {
        "remove" => {
            "DELETE FROM social_links WHERE accepted=1 AND ((recipient=?1 AND sender=?2) OR (recipient=?2 AND sender=?1))"
        }
        "accept" => {
            "UPDATE social_links SET accepted=1 WHERE recipient=?1 AND sender=?2 AND accepted=0"
        }
        "deny" => "DELETE FROM social_links WHERE recipient=?1 AND sender=?2 AND accepted=0",
        _ => return Ok(None),
    };
    Ok((c.execute(sql, [me, &other])? == 1).then_some(other))
}

fn change(a: &mut Player, c: &Connection, words: &[&str]) -> rusqlite::Result<String> {
    let mut s = a.social;
    match words {
        ["tag", name] => {
            let Some(value) = badge(name) else {
                return Ok("/tag none|star|moon|gem|heart".into());
            };
            s.badge = value;
        }
        ["tag", ..] => return Ok("/tag none|star|moon|gem|heart".into()),
        ["effect", name] => {
            let Some(name) = effect_name(name) else {
                return Ok("Effekte • none, hearts, spark, portal, cloud".into());
            };
            s.effect = name;
        }
        ["settings", option, value @ ("on" | "off")] => {
            let active = *value == "on";
            match *option {
                "messages" => s.messages = active,
                "particles" => s.particles = active,
                "scoreboard" => s.scoreboard = active,
                "requests" => s.requests = active,
                "portals" => s.portals = active,
                _ => {
                    return Ok(
                        "Optionen • particles, scoreboard, requests, portals, messages".into(),
                    );
                }
            }
        }
        ["effect", ..] => {
            return Ok(format!(
                "Effekt nach einem Sieg · {}\n/effect none|hearts|spark|portal|cloud",
                s.effect
            ));
        }
        _ => {
            return Ok(format!(
                "Einstellungen · Effekt {}\n/settings <Option> on|off\nOptionen · particles, scoreboard, requests, portals, messages",
                s.effect
            ));
        }
    }
    save(c, &a.key(), s)?;
    a.social = s;
    let change = match words {
        ["settings", option, value] => {
            let label = match *option {
                "messages" => "Privatnachrichten",
                "particles" => "Partikel",
                "scoreboard" => "Scoreboard",
                "requests" => "Freundschaftsanfragen",
                "portals" => "Portale",
                _ => unreachable!(),
            };
            format!(
                "{label} {}",
                if *value == "on" {
                    "aktiviert"
                } else {
                    "deaktiviert"
                }
            )
        }
        ["effect", name] => format!("Siegeffekt · {name}"),
        ["tag", name] => format!("Abzeichen · {name}"),
        _ => unreachable!(),
    };
    Ok(format!("Gespeichert · {change}"))
}

pub(super) fn friend_list(c: &Connection, me: &str) -> rusqlite::Result<Vec<String>> {
    let list = |v: Vec<String>| {
        if v.is_empty() {
            "–".to_owned()
        } else {
            v.join(", ")
        }
    };
    Ok(vec![
        format!("Freunde · {}", list(names(c, me, true)?)),
        format!("Anfragen · {}", list(names(c, me, false)?)),
        "/friend add|accept|deny|remove <Name>".into(),
    ])
}

fn execute(
    c: &Connection,
    players: &mut [Player],
    i: usize,
    words: &[&str],
) -> rusqlite::Result<String> {
    let me = players[i].key();
    let sender = players[i].name.clone();
    let (other, reply, note) = match words {
        ["settings" | "effect" | "tag", ..] => return change(&mut players[i], c, words),
        [_, "add", name] => {
            let Some(target) = players
                .iter()
                .find(|b| b.ready && !b.closed && b.name.eq_ignore_ascii_case(name))
            else {
                return Ok("Spieler nicht online.".into());
            };
            let other = target.key();
            if !request(c, &me, &other)? {
                return Ok("Anfrage nicht möglich oder bereits vorhanden.".into());
            }
            (
                other,
                "Anfrage gesendet.",
                format!(
                    "{sender} möchte dich als Freund hinzufügen.\n/friend accept {sender} · /friend deny {sender}"
                ),
            )
        }
        [_, action @ ("accept" | "deny" | "remove"), name] => {
            let Some(other) = resolve(c, &me, action, name)? else {
                return Ok("Kein passender Eintrag.".into());
            };
            match *action {
                "accept" => (
                    other,
                    "Freundschaft bestätigt.",
                    format!("{sender} hat deine Anfrage angenommen."),
                ),
                "deny" => return Ok("Anfrage abgelehnt.".into()),
                _ => return Ok("Freundschaft beendet.".into()),
            }
        }
        _ => return Ok("/friend add|accept|deny|remove <Name>".into()),
    };
    if let Some(b) = players.iter_mut().find(|a| !a.closed && a.key() == other) {
        b.chat(&note);
    }
    Ok(reply.into())
}

fn send(players: &mut [Player], i: usize, words: &[&str], rt: &super::Runtime) {
    let actor = players[i].id;
    if players[i]
        .social
        .last_message
        .is_some_and(|t| rt.practice_time.saturating_sub(t) < 6)
    {
        return;
    }
    players[i].social.last_message = Some(rt.practice_time);
    if let Some(reason) = rt.moderation.mute(&players[i]) {
        players[i].chat(&reason);
        return;
    }
    let party = if words.first() == Some(&"party") {
        rt.practice.party_members(actor)
    } else {
        &[]
    };
    deliver(players, i, words, party)
}

fn deliver(players: &mut [Player], i: usize, words: &[&str], party: &[i32]) {
    let actor = players[i].id;
    let (target, body) = match words {
        ["msg", name, body @ ..] => (
            Some(
                players
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(name) && p.ready && !p.closed),
            ),
            body,
        ),
        ["reply", body @ ..] => (
            Some(
                players
                    .iter()
                    .position(|p| Some(p.id) == players[i].social.reply && p.ready && !p.closed),
            ),
            body,
        ),
        ["party", "chat", body @ ..] if !party.is_empty() => (None, body),
        ["party", "chat", ..] => {
            players[i].chat("Du bist in keiner Party.");
            return;
        }
        _ => {
            players[i].chat("/msg <Name> <Nachricht> · /reply <Nachricht>");
            return;
        }
    };
    let text = body.join(" ");
    if text.is_empty()
        || text.chars().count() > 256
        || text.chars().any(|c| c == '§' || c.is_control())
    {
        players[i].chat("Nachricht mit 1–256 Zeichen ohne Formatcodes eingeben.");
        return;
    }
    let from = players[i].name.clone();
    if let Some(to) = target {
        let Some(j) = to.filter(|&j| j != i) else {
            players[i].chat("Kein erreichbarer Gesprächspartner.");
            return;
        };
        if !players[j].social.messages || !players[i].social.messages {
            players[i].chat("Privatnachrichten sind deaktiviert.");
            return;
        }
        let recipient = players[j].name.clone();
        players[i].social.reply = Some(players[j].id);
        players[j].social.reply = Some(actor);
        players[i].emit(ui::private_chat(&recipient, true, &text));
        players[j].emit(ui::private_chat(&from, false, &text));
    } else {
        let packet = ui::party_chat(&from, &text);
        for p in players
            .iter_mut()
            .filter(|p| p.ready && !p.closed && party.contains(&p.id))
        {
            p.emit(packet.clone());
        }
    }
}
pub(super) fn command(
    players: &mut [Player],
    actor: i32,
    line: &str,
    rt: &mut super::Runtime,
) -> bool {
    if !matches!(
        line.split_whitespace().next(),
        Some(
            "friend"
                | "friends"
                | "settings"
                | "effect"
                | "tag"
                | "msg"
                | "reply"
                | "party"
                | "trend"
        )
    ) {
        return false;
    }
    let Some(i) = players.iter().position(|a| a.id == actor) else {
        return true;
    };
    let words = line.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        ["party", "chat", ..] | ["msg" | "reply", ..] => {
            send(players, i, &words, rt);
            return true;
        }
        ["party", ..] => return false,
        ["friend" | "friends"] | ["friend" | "friends", "list"] => {
            if let Some(db) = rt.ratings.as_mut() {
                db.query(&mut players[i], super::ratings::Query::Friends);
            } else {
                players[i].chat("Datenbank nicht verfügbar.");
            }
            return true;
        }
        ["trend", args @ ..] => {
            let kit = match args {
                [] => Some(None),
                [name] => obsidian_practice::Kit::parse(name).map(Some),
                _ => None,
            };
            if let (Some(db), Some(kit)) = (rt.ratings.as_mut(), kit) {
                db.query(&mut players[i], super::ratings::Query::Trend(kit));
            } else {
                players[i].chat("/trend [Kit]");
            }
            return true;
        }
        _ => {}
    }
    let Some(db) = rt.ratings.as_ref() else {
        players[i].chat("Datenbank nicht verfügbar.");
        return true;
    };
    match execute(db.social_connection(), players, i, &words) {
        Ok(reply) => {
            for msg in reply.lines() {
                players[i].chat(msg)
            }
        }
        Err(e) => {
            eprintln!("Practice social storage: {e}");
            players[i].chat("Speichern oder Laden fehlgeschlagen. Bitte erneut versuchen.");
        }
    }
    true
}

pub(super) fn kill(players: &mut [Player], killer: i32, victim: i32) {
    let Some(a) = players.iter().find(|p| p.id == killer) else {
        return;
    };
    let Some(b) = players
        .iter()
        .find(|p| p.id == victim && p.world == a.world && p.id != killer)
    else {
        return;
    };
    let effect = match a.social.effect {
        "hearts" => Effect::Heal,
        "portal" => Effect::Portal,
        "spark" => Effect::Spark,
        "cloud" => Effect::Cloud,
        _ => return,
    };
    let [x, y, z] = b.pos;
    let packet = ui::particles([x, y + 1., z], effect);
    let world = b.world.clone();
    for viewer in players.iter_mut().filter(|p| {
        p.world == world
            && p.social.particles
            && p.ready
            && !p.closed
            && !(p.hidden && world == "lobby")
    }) {
        viewer.emit(packet.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages_respect_privacy_and_membership() {
        let mut receivers = Vec::new();
        let mut players: Vec<_> = ["Alice", "Bob", "Eve"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let (tx, rx) = std::sync::mpsc::sync_channel(10);
                receivers.push(rx);
                let mut p = Player::new(i as i32 + 1, [i as u8; 16], name.into(), tx, [0.; 3]);
                p.ready = true;
                p
            })
            .collect();
        deliver(&mut players, 0, &["msg", "bob", "Hallo", "Bob"], &[]);
        assert_eq!(players[1].social.reply, Some(1));
        deliver(&mut players, 1, &["reply", "Hallo"], &[]);
        deliver(&mut players, 1, &["party", "chat", "Los"], &[1, 2]);
        assert_eq!(receivers[0].try_iter().count(), 3);
        assert_eq!(receivers[1].try_iter().count(), 3);
        players[1].social.messages = false;
        deliver(&mut players, 0, &["reply", "Hallo"], &[]);
        assert!(receivers[1].try_recv().is_err());
        assert!(receivers[2].try_recv().is_err());
    }

    #[test]
    fn friends_require_consent_and_can_be_removed_from_either_side() {
        let db = Connection::open_in_memory().unwrap();
        register(&db, "a", "Alice").unwrap();
        register(&db, "b", "Bob").unwrap();
        assert!(!request(&db, "a", "a").unwrap());
        assert!(request(&db, "a", "b").unwrap());
        assert!(!request(&db, "b", "a").unwrap());
        assert_eq!(names(&db, "b", false).unwrap(), ["Alice"]);
        assert!(names(&db, "a", false).unwrap().is_empty());
        assert!(resolve(&db, "a", "accept", "Bob").unwrap().is_none());
        assert_eq!(
            resolve(&db, "b", "accept", "alice").unwrap().as_deref(),
            Some("a")
        );
        register(&db, "a", "Alex").unwrap();
        assert_eq!(names(&db, "b", true).unwrap(), ["Alex"]);
        assert_eq!(names(&db, "a", true).unwrap(), ["Bob"]);
        assert!(resolve(&db, "a", "remove", "Bob").unwrap().is_some());
        assert!(names(&db, "b", true).unwrap().is_empty());
        assert!(request(&db, "a", "b").unwrap());
        assert!(resolve(&db, "b", "deny", "Alex").unwrap().is_some());
        assert!(names(&db, "b", false).unwrap().is_empty());
    }

    #[test]
    fn preferences_survive_login_and_prevent_unwanted_requests() {
        let db = Connection::open_in_memory().unwrap();
        register(&db, "a", "Alice").unwrap();
        register(&db, "b", "Bob").unwrap();
        let custom = Settings {
            scoreboard: false,
            particles: false,
            requests: false,
            portals: false,
            effect: "hearts",
            badge: "heart",
            messages: false,
            ..Default::default()
        };
        save(&db, "b", custom).unwrap();
        assert_eq!(register(&db, "b", "Bob").unwrap(), custom);
        assert!(!request(&db, "a", "b").unwrap());
        assert_eq!(register(&db, "a", "Alice").unwrap(), Settings::default());
    }
}
