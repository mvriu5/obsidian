//! Review-only flags, player reports and explicitly authorized time-limited sanctions.
use super::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub(super) struct Moderation {
    db: Connection,
    staff: Vec<i32>,
    // The simulation thread builds dashboard snapshots several times a second.
    // Writes clear this copy. Expiring penalties need a refresh every second.
    view: std::cell::RefCell<Option<(Instant, Value)>>,
}

fn identity(name: &str, uuid: [u8; 16], verified: bool) -> String {
    if verified {
        format!("online-{:032x}", u128::from_be_bytes(uuid))
    } else {
        format!("offline-{}", name.to_ascii_lowercase())
    }
}
fn key(p: &Player) -> String {
    identity(&p.name, p.uuid, p.verified)
}
fn failed(e: rusqlite::Error) -> String {
    eprintln!("Moderation: {e}");
    "Moderationsdaten momentan nicht verfügbar.".into()
}
fn reason(s: &str) -> Result<&str, String> {
    if s.trim().is_empty()
        || s.chars().count() > 160
        || s.chars().any(|c| c == '§' || c.is_control())
    {
        return Err("Grund muss 1 bis 160 Zeichen ohne Formatierung enthalten.".into());
    }
    Ok(s.trim())
}
impl Moderation {
    pub(super) fn open() -> Result<Self, String> {
        std::fs::create_dir_all("worlds").map_err(|e| e.to_string())?;
        let db = Connection::open("worlds/moderation.sqlite3").map_err(failed)?;
        Self::init(db).map_err(failed)
    }
    fn init(db: Connection) -> rusqlite::Result<Self> {
        db.busy_timeout(Duration::from_millis(10))?;
        db.execute_batch(
            "PRAGMA journal_mode=DELETE;
        PRAGMA synchronous=NORMAL;
        CREATE TABLE IF NOT EXISTS cases(
            id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
            profile TEXT NOT NULL,name TEXT NOT NULL,kind TEXT NOT NULL,
            category TEXT NOT NULL,reason TEXT NOT NULL,actor TEXT NOT NULL,
            until INTEGER NOT NULL DEFAULT 0,review TEXT NOT NULL DEFAULT '',
            replay TEXT,evidence TEXT,revoked INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS by_profile ON cases(profile,kind,revoked,until);
        CREATE INDEX IF NOT EXISTS by_event ON cases(kind,at);
 CREATE INDEX IF NOT EXISTS by_review ON cases(review,id);
        CREATE INDEX IF NOT EXISTS by_actor ON cases(actor COLLATE NOCASE,kind,at);
        CREATE INDEX IF NOT EXISTS by_expiry ON cases(until);
        CREATE INDEX IF NOT EXISTS by_replay ON cases(replay) WHERE replay IS NOT NULL;
        ",
        )?;
        Ok(Self {
            db,
            staff: vec![],
            view: Default::default(),
        })
    }
    pub(super) fn refresh_staff(&mut self, players: &[Player]) {
        self.staff.clear();
        self.staff.extend(
            players
                .iter()
                .filter(|p| {
                    (p.admin || p.staff_access) && p.ready && !p.closed && p.watch.subscribed()
                })
                .map(|p| p.id),
        );
    }
    fn penalty(&self, profile: &str, kind: &str) -> Option<String> {
        let at = now();
        let row = self
            .db
            .prepare_cached(
                "SELECT until,reason FROM cases
             WHERE profile=? AND kind=? AND revoked=0 AND until>?
             ORDER BY until DESC LIMIT 1",
            )
            .and_then(|mut stmt| {
                stmt.query_row(params![profile, kind, at], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })
                .optional()
            });
        match row {
            Ok(Some((until, why))) => Some(format!(
                "{} · noch {} Min. · {why}",
                if kind == "ban" {
                    "Gesperrt"
                } else {
                    "Stummgeschaltet"
                },
                (until - at + 59) / 60
            )),
            Ok(None) => None,
            Err(e) => Some(failed(e)),
        }
    }
    pub(super) fn ban(&self, name: &str, uuid: [u8; 16], verified: bool) -> Option<String> {
        self.penalty(&identity(name, uuid, verified), "ban")
    }
    pub(super) fn mute(&self, p: &Player) -> Option<String> {
        self.penalty(&key(p), "mute")
    }

    pub(super) fn flag(
        &self,
        p: &Player,
        category: &str,
        detail: &str,
        replay: Option<(String, u64)>,
        event: u64,
    ) {
        if let Err(e) = self.note(p, ("flag", category), detail, "Watch", replay, event) {
            eprintln!("Flag: {e}")
        }
    }
    fn note(
        &self,
        p: &Player,
        (kind, category): (&str, &str),
        detail: &str,
        actor: &str,
        replay: Option<(String, u64)>,
        event: u64,
    ) -> Result<i64, String> {
        let mut evidence = json!({"world":p.world,"x":p.pos[0],"y":p.pos[1],"z":p.pos[2],
            "yaw":p.yaw,"pitch":p.pitch,"ping":p.latency,"ground":p.ground,
            "sprint":p.sprint,"sneak":p.sneak,"speed":p.fast,"pending":p.pending,
            "corrections":p.diagnostics.corrections,"frames":p.watch.frames(),
            "strikes":diagnostics::recent(p,event),"replayTick":replay.as_ref().map(|(_,tick)|*tick)});
        if let (Some(dst), Value::Object(metrics)) =
            (evidence.as_object_mut(), p.watch.metrics(event))
        {
            dst.extend(metrics);
        }
        let replay = replay.map(|(key, _)| key);
        self.view.take();
        self.db.execute(
            "INSERT INTO cases(at,profile,name,kind,category,reason,actor,review,replay,evidence)
             VALUES(?,?,?,?,?,?,?,'open',?,?)",
            params![now(),key(p),p.name,kind,category,detail,actor,replay,evidence.to_string()]
        ).map_err(failed)?;
        Ok(self.db.last_insert_rowid())
    }

    fn sanction(&self, p: &Player, kind: &str, minutes: i64, why: &str) -> Result<(), String> {
        if !(1..=43200).contains(&minutes) {
            return Err("Dauer muss 1 bis 43200 Minuten betragen.".into());
        }
        let at = now();
        self.view.take();
        let changed = self
            .db
            .execute(
                "INSERT INTO cases(at,profile,name,kind,category,reason,actor,until)
          SELECT ?1,?2,?3,?4,'',?5,'Dashboard',?6 WHERE NOT EXISTS(
          SELECT 1 FROM cases WHERE profile=?2 AND kind=?4 AND until>?1 AND revoked=0)",
                params![at, key(p), p.name, kind, reason(why)?, at + minutes * 60],
            )
            .map_err(failed)?;
        if changed == 0 {
            return Err("Diese Maßnahme ist bereits aktiv.".into());
        }
        Ok(())
    }

    fn resolve(&mut self, id: i64, status: Option<&str>) -> Result<String, String> {
        self.view.take();
        let tx = self.db.transaction().map_err(failed)?;
        let at = now();
        let (changed, kind, label) = match status {
            Some(state @ ("confirmed" | "dismissed")) => (
                tx.execute(
                    "UPDATE cases SET review=? WHERE id=? AND review='open'",
                    params![state, id],
                ),
                "review",
                state,
            ),
            None => (
                tx.execute(
                    "UPDATE cases SET revoked=1
                     WHERE id=? AND kind IN ('ban','mute') AND until>? AND revoked=0",
                    params![id, at],
                ),
                "revoke",
                "revoked",
            ),
            _ => return Err("Ungültiger Prüfstatus.".into()),
        };
        if changed.map_err(failed)? != 1 {
            return Err("Eintrag nicht mehr offen oder aktiv.".into());
        }
        tx.execute(
            "INSERT INTO cases(at,profile,name,kind,category,reason,actor)
          SELECT ?,profile,name,?,category,?,'Dashboard' FROM cases WHERE id=?",
            params![at, kind, format!("#{id} · {label}"), id],
        )
        .map_err(failed)?;
        tx.commit().map_err(failed)?;
        Ok(if status.is_some() {
            "Prüfung gespeichert. Keine automatische Sanktion."
        } else {
            "Maßnahme aufgehoben."
        }
        .into())
    }

    fn rows(&self) -> rusqlite::Result<Value> {
        let at = now();
        let active=self.db.prepare_cached(
            "SELECT id,name,kind,until,reason FROM cases WHERE until>? AND revoked=0 ORDER BY until DESC"
        )?.query_map([at],|r|Ok(json!({
            "id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,
            "kind":r.get::<_,String>(2)?,"until":r.get::<_,i64>(3)?,
            "reason":r.get::<_,String>(4)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        // Keep the oldest pending cases reachable even under a steady stream of flags.
        let history=self.db.prepare_cached(
            "SELECT id,at,name,kind,category,reason,actor,until,review,replay,evidence,revoked
             FROM cases WHERE id IN (SELECT id FROM cases ORDER BY id DESC LIMIT 64)
             OR id IN (SELECT id FROM cases WHERE review='open' ORDER BY id LIMIT 16)
             ORDER BY id DESC"
        )?
            .query_map([],|r|{
                let evidence=r.get::<_,Option<String>>(10)?.and_then(|s|serde_json::from_str::<Value>(&s).ok());
                Ok(json!({"id":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"name":r.get::<_,String>(2)?,
                "kind":r.get::<_,String>(3)?,"check":r.get::<_,String>(4)?,"reason":r.get::<_,String>(5)?,
                "actor":r.get::<_,String>(6)?,"until":r.get::<_,i64>(7)?,"review":r.get::<_,String>(8)?,
                "replayId":r.get::<_,Option<String>>(9)?,"evidence":evidence,"revoked":r.get::<_,bool>(11)?}))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
        let open =
            self.db
                .query_row("SELECT count(*) FROM cases WHERE review='open'", [], |r| {
                    r.get::<_, i64>(0)
                })?;
        let levels=self.db.prepare_cached("SELECT max(name),category,count(*) FROM cases WHERE kind='flag' AND review!='dismissed' AND at>? GROUP BY profile,category ORDER BY count(*) DESC LIMIT 256")?.query_map([at-900],|row|Ok(json!({"name":row.get::<_,String>(0)?,"check":row.get::<_,String>(1)?,"level":row.get::<_,i64>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"active":active,"history":history,"open":open,"levels":levels}))
    }
    pub(super) fn snapshot(&self) -> Value {
        let mut view = self.view.borrow_mut();
        if view
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(1))
        {
            let rows = self.rows().unwrap_or_else(
                |e| json!({"error":failed(e),"active":[],"history":[],"open":0,"levels":[]}),
            );
            *view = Some((Instant::now(), rows));
        }
        let mut result = view.as_ref().unwrap().1.clone();
        result["staff"] = json!(self.staff);
        result
    }
}

fn reader() -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(
        "worlds/moderation.sqlite3",
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    db.busy_timeout(Duration::from_millis(150))?;
    Ok(db)
}
/// Flags and reports as timeline marks. They stay in this database because
/// anyone who knows a replay ID can open the clip itself.
pub(crate) fn replay_marks(id: &str) -> rusqlite::Result<Value> {
    marks(&reader()?, id)
}
fn marks(db: &Connection, id: &str) -> rusqlite::Result<Value> {
    let rows = db
        .prepare(
            "SELECT id,name,kind,category,reason,review,evidence FROM cases
             WHERE replay=? AND kind IN ('flag','report') ORDER BY id LIMIT 200",
        )?
        .query_map([id], |r| {
            let tick = r
                .get::<_, Option<String>>(6)?
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v["replayTick"].as_u64());
            Ok(
                json!({"case":r.get::<_,i64>(0)?,"player":r.get::<_,String>(1)?,
                "kind":r.get::<_,String>(2)?,"check":r.get::<_,String>(3)?,
                "reason":r.get::<_,String>(4)?,"review":r.get::<_,String>(5)?,"tick":tick}),
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Value::Array(
        rows.into_iter().filter(|r| r["tick"].is_u64()).collect(),
    ))
}
pub(crate) fn page(before: i64) -> rusqlite::Result<Value> {
    let db = reader()?;
    let rows=db.prepare("SELECT id,at,name,kind,category,reason,actor,until,review,replay,evidence,revoked FROM cases WHERE id<? ORDER BY id DESC LIMIT 40")?.query_map([before],|r|{
let evidence=r.get::<_,Option<String>>(10)?.and_then(|s|serde_json::from_str::<Value>(&s).ok());
Ok(json!({"id":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"name":r.get::<_,String>(2)?,
"kind":r.get::<_,String>(3)?,"check":r.get::<_,String>(4)?,"reason":r.get::<_,String>(5)?,
"actor":r.get::<_,String>(6)?,"until":r.get::<_,i64>(7)?,"review":r.get::<_,String>(8)?,
"replayId":r.get::<_,Option<String>>(9)?,"evidence":evidence,"revoked":r.get::<_,bool>(11)?}))
})?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Value::Array(rows))
}
pub(super) fn action(
    v: &Value,
    players: &mut [Player],
    rt: &mut Runtime,
) -> Option<Result<String, String>> {
    let kind = v["action"].as_str()?;
    if !matches!(
        kind,
        "reviewFlag" | "revokePenalty" | "staffMode" | "tempBan" | "tempMute"
    ) {
        return None;
    }
    Some((|| {
        let id = v["id"].as_i64().filter(|n| *n > 0).ok_or("Ungültige ID.")?;
        if kind == "reviewFlag" {
            return rt
                .moderation
                .resolve(id, Some(v["status"].as_str().ok_or("Prüfstatus fehlt.")?));
        }
        if kind == "revokePenalty" {
            return rt.moderation.resolve(id, None);
        }
        let p = players
            .iter_mut()
            .find(|p| i64::from(p.id) == id && p.ready && !p.closed && !p.npc)
            .ok_or("Spieler nicht online.")?;
        if kind == "staffMode" {
            if !p.admin && !p.staff_access {
                return Err("Nur für Admins verfügbar.".into());
            }
            let enabled = v["enabled"].as_bool().ok_or("Status fehlt.")?;
            p.watch.set_alerts(enabled);
            let text = if enabled {
                "Staff-Hinweise aktiviert."
            } else {
                "Staff-Hinweise deaktiviert."
            };
            let _ = p.out.try_send(ui::notice(text));
            rt.moderation.refresh_staff(players);
            return Ok(text.into());
        }
        let minutes = v["minutes"].as_i64().ok_or("Dauer fehlt.")?;
        let why = reason(v["reason"].as_str().ok_or("Grund fehlt.")?)?;
        let ban = kind == "tempBan";
        rt.moderation
            .sanction(p, if ban { "ban" } else { "mute" }, minutes, why)?;
        let msg = format!(
            "{} für {minutes} Min. · {why}",
            if ban { "Gesperrt" } else { "Stummgeschaltet" }
        );
        if ban {
            p.emit(message(33, &msg));
            p.closed = true;
        } else {
            p.chat(&msg);
        }
        Ok(format!("{} · {msg}", p.name))
    })())
}

fn report(
    players: &[Player],
    actor: &Player,
    target: &str,
    text: &str,
    rt: &Runtime,
) -> Result<String, String> {
    let detail = reason(text)?;
    let p = players
        .iter()
        .find(|p| p.ready && !p.closed && !p.npc && p.name.eq_ignore_ascii_case(target))
        .ok_or("Spieler nicht online.")?;
    if p.id == actor.id {
        return Err("Du kannst dich nicht selbst melden.".into());
    }
    let recent = rt
        .moderation
        .db
        .query_row(
            "SELECT 1 FROM cases WHERE actor=? COLLATE NOCASE AND kind='report' AND at>? LIMIT 1",
            params![actor.name, now() - 30],
            |_| Ok(()),
        )
        .optional()
        .map_err(failed)?;
    if recent.is_some() {
        return Err("Nur eine Meldung pro 30 Sekunden möglich.".into());
    }
    let id = rt.moderation.note(
        p,
        ("report", "Spielermeldung"),
        detail,
        &actor.name,
        rt.replays
            .id_for(p.id)
            .map(|key| (key, rt.replays.tick_for(p.id).unwrap_or_default())),
        p.watch.last_time(),
    )?;
    let packet = ui::notice(&format!(
        "[Report #{id}] {} → {} · {detail}",
        actor.name, p.name
    ));
    for staff in players
        .iter()
        .filter(|p| (p.admin || p.staff_access) && p.ready && !p.closed && p.watch.subscribed())
    {
        let _ = staff.out.try_send(packet.clone());
    }
    Ok(format!("Meldung #{id} gespeichert. Danke!"))
}

fn list(m: &Moderation) -> rusqlite::Result<Vec<String>> {
    let mut stmt = m.db.prepare(
        "SELECT id,name,category,reason FROM cases WHERE review='open' ORDER BY id DESC LIMIT 5",
    )?;
    stmt.query_map([], |r| {
        Ok(format!(
            "#{} · {} · {} · {}",
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?
        ))
    })?
    .collect()
}

pub(super) fn command(
    players: &mut [Player],
    actor: i32,
    parts: &[&str],
    rt: &mut Runtime,
) -> bool {
    if !matches!(parts.first(), Some(&("staff" | "reports" | "report"))) {
        return false;
    }
    let Some(i) = players
        .iter()
        .position(|p| p.id == actor && p.ready && !p.closed)
    else {
        return true;
    };
    let msg = match parts {
        ["report", name, words @ ..] if !words.is_empty() => {
            report(players, &players[i], name, &words.join(" "), rt).unwrap_or_else(|e| e)
        }
        ["report", ..] => "/obsidian report <Spieler> <Grund>".into(),
        _ if !players[i].admin && !players[i].staff_access => "Keine Berechtigung.".into(),
        ["staff", "watch", name]
            if rt.cfg.practice.enabled
                && players[i].before_match.is_none()
                && !players[i].spectating
                && !players[i].celebrating
                && rt.practice.arena(actor).is_none() =>
        {
            players[i].watch.set_alerts(true);
            practice::command(players, rt, actor, &format!("spectate {name}"));
            return true;
        }
        ["reports"] => match list(&rt.moderation) {
            Ok(rows) if rows.is_empty() => "Keine offenen Fälle.".into(),
            Ok(rows) => rows.join("\n"),
            Err(e) => failed(e),
        },
        ["staff"] | ["staff", "on" | "off"] => {
            let watch = &mut players[i].watch;
            let enabled = parts.get(1).map_or(!watch.subscribed(), |s| *s == "on");
            watch.set_alerts(enabled);
            rt.moderation.refresh_staff(players);
            if enabled {
                "Staff aktiv · /obsidian reports · /obsidian staff watch <Name>"
            } else {
                "Staff-Hinweise deaktiviert."
            }
            .into()
        }
        _ => "/obsidian staff [on|off] · /obsidian reports".into(),
    };
    players[i].chat(&msg);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (Moderation, Player) {
        let m = Moderation::init(Connection::open_in_memory().unwrap()).unwrap();
        let p = Player::new(
            1,
            [7; 16],
            "Alex".into(),
            std::sync::mpsc::sync_channel(2).0,
            [0.; 3],
        );
        (m, p)
    }
    #[test]
    fn watch_stores_replay_and_frames_but_respects_lag() {
        let (mut m, mut p) = setup();
        p.ready = true;
        p.pending = false;
        p.latency = 400;
        for n in 0..3 {
            p.pitch = 110.;
            p.watch.packet(31, n * 100);
            watch::review(std::slice::from_mut(&mut p), n * 100, &mut m, |_| None);
        }
        assert_eq!(m.snapshot()["open"], 0);
        p.latency = 15;
        for n in 0..14 {
            let t = 12000 + n * 100;
            p.watch.packet(31, t);
            watch::review(std::slice::from_mut(&mut p), t, &mut m, |id| {
                Some((format!("test{id}"), 42))
            });
        }
        let state = m.snapshot();
        assert_eq!(state["open"], 1);
        assert_eq!(state["history"][0]["replayId"], "test1");
        assert_eq!(state["history"][0]["evidence"]["replayTick"], 42);
        assert_eq!(state["history"][0]["evidence"]["lagGrace"], false);
        assert_eq!(state["history"][0]["check"], "Pitch");
        assert!(state["history"][0]["evidence"]["frames"][0]["t"].is_number());
        let marks = marks(&m.db, "test1").unwrap();
        assert_eq!(marks.as_array().unwrap().len(), 1);
        assert_eq!(marks[0]["tick"], 42);
        assert_eq!(marks[0]["check"], "Pitch");
        assert_eq!(super::marks(&m.db, "other").unwrap(), json!([]));
    }

    #[test]
    fn sanctions_expire_and_revoke_once() {
        let (mut m, p) = setup();
        assert!(m.sanction(&p, "mute", 0, "spam").is_err());
        assert!(m.sanction(&p, "mute", 1, "§cspam").is_err());
        m.sanction(&p, "mute", 1, "spam").unwrap();
        assert!(m.mute(&p).is_some());
        assert!(m.sanction(&p, "mute", 2, "spam").is_err());
        let id = m.db.last_insert_rowid();
        m.resolve(id, None).unwrap();
        assert!(m.resolve(id, None).is_err());
        assert!(m.mute(&p).is_none());
        m.sanction(&p, "ban", 5, "spam").unwrap();
        assert!(m.ban("ALEX", [9; 16], false).is_some());
        assert!(m.ban("Alex", p.uuid, true).is_none());
        m.db.execute("UPDATE cases SET until=? WHERE kind='ban'", [now()])
            .unwrap();
        assert!(m.ban("Alex", p.uuid, false).is_none());
        assert_eq!(m.snapshot()["active"], json!([]));
    }
    #[test]
    fn review_keeps_evidence_and_never_punishes() {
        let (mut m, mut p) = setup();
        p.verified = true;
        let id = m
            .note(
                &p,
                ("flag", "Reach"),
                "review",
                "Watch",
                Some(("demo".into(), 10)),
                100,
            )
            .unwrap();
        assert!(m.resolve(id, None).is_err());
        assert!(m.resolve(id, Some("ban")).is_err());
        assert_eq!(m.snapshot()["open"], 1);
        m.resolve(id, Some("confirmed")).unwrap();
        assert!(m.resolve(id, Some("dismissed")).is_err());
        let state = m.snapshot();
        assert_eq!(state["open"], 0);
        assert_eq!(state["history"][1]["replayId"], "demo");
        assert_eq!(state["history"][1]["evidence"]["world"], p.world);
        assert!(m.ban(&p.name, p.uuid, true).is_none());
        assert!(m.mute(&p).is_none());
    }
}
