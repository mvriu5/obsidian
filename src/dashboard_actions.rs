//! Typed administration on the game thread. Never interpret browser input as console commands.
use super::*;
use serde_json::Value;
#[path = "dashboard_manage.rs"]
mod manage;
pub(crate) use manage::items;
pub(super) use manage::{editable, management};

type ResultText = Result<String, String>;

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.chars().any(|c| c.is_control() || c == '§'))
        .ok_or_else(|| format!("Ungültiger Wert für {key}."))
}

fn number(v: &Value, key: &str, low: f64, high: f64) -> Result<f64, String> {
    v[key]
        .as_f64()
        .filter(|n| (low..=high).contains(n))
        .ok_or_else(|| format!("{key} muss zwischen {low} und {high} liegen."))
}

fn identifier(value: &Value) -> Result<i32, String> {
    value
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| "Ungültige ID.".to_owned())
}

fn player_index(v: &Value, players: &[Player]) -> Result<usize, String> {
    let id = identifier(&v["id"])?;
    players
        .iter()
        .position(|p| p.id == id && !p.closed && p.ready)
        .ok_or_else(|| "Spieler ist nicht mehr verbunden.".to_owned())
}

fn access(v: &Value, kind: &str, players: &mut [Player], rt: &mut Runtime) -> ResultText {
    let args = match kind {
        "whitelist" => vec![
            "whitelist",
            if v["enabled"].as_bool().ok_or("Whitelist-Status fehlt.")? {
                "on"
            } else {
                "off"
            },
        ],
        "allow" => vec!["whitelist", "add", field(v, "name")?],
        "disallow" => vec!["whitelist", "remove", field(v, "name")?],
        "ban" | "unban" => vec![kind, field(v, "name")?],
        _ => return Err("Unbekannte Zugriffsregel.".into()),
    };
    storage::manage(&args, players, rt)
        .map_err(|e| format!("Zugriff konnte nicht geändert werden. {e}"))?;
    Ok("Zugriffsregeln gespeichert.".into())
}

fn move_player(v: &Value, players: &mut [Player], rt: &mut Runtime) -> ResultText {
    let i = player_index(v, players)?;
    let dest = field(v, "world")?;
    let p = &players[i];
    if storage::reserved(&rt.cfg, dest) || !rt.worlds.contains(dest) {
        return Err("Diese Welt ist nicht verfügbar.".into());
    }
    if p.before_match.is_some()
        || p.spectating
        || p.celebrating
        || practice_ui::editing(p)
        || rt.practice.queued(p.id)
        || p.dead
        || p.pending
        || p.world == dest
    {
        return Err("Spieler kann gerade nicht in diese Welt wechseln.".into());
    }
    let spawn = rt.spawn_point(dest, p.original_home);
    if !rt.worlds.inside(dest, spawn)
        || rt.blocks.collides(dest, spawn)
        || !rt
            .blocks
            .collides(dest, [spawn[0], spawn[1] - 1e-5, spawn[2]])
    {
        return Err("Kein erreichbarer Spawn in dieser Welt.".into());
    }
    players.swap(0, i);
    let (a, rest) = players.split_first_mut().unwrap();
    a.close_container(rt);
    a.close_workbench(rt);
    rt.blocks.cancel(a.id);
    practice_ui::clear(a);
    hud::clear(a);
    depart(a, rest);
    a.emit(rt.projectiles.hide(&a.world));
    rt.events.extend(rt.projectiles.remove_owner(a.id));
    a.world = dest.into();
    a.clear_ui();
    a.home = spawn;
    a.reset();
    a.emit(ui::border(rt.worlds.radius(dest)));
    a.batch(rt.projectiles.visible(dest));
    practice_ui::refresh(a, rt);
    arrive(a, rest);
    players.swap(0, i);
    Ok(format!("{} ist jetzt in {dest}.", players[i].name))
}

fn cancel(v: &Value, players: &mut [Player], rt: &mut Runtime) -> ResultText {
    let slot = identifier(&v["id"])? as usize - 1;
    let start = v["startTick"].as_u64().ok_or("Startzeit fehlt.")?;
    let ids = v["players"]
        .as_array()
        .ok_or("Spielerliste fehlt.")?
        .iter()
        .map(identifier)
        .collect::<Result<Vec<_>, _>>()?;
    if !rt.matches.contains_key(&slot) {
        return Err("Match ist bereits beendet.".into());
    }
    let end = rt
        .practice
        .cancel_match(slot, start, &ids)
        .ok_or("Match hat sich geändert. Bitte neu auswählen.")?;
    // Remove scoring state first. The regular End handler still restores
    // inventories, returns spectators and frees world resources exactly once.
    rt.matches.remove(&slot);
    for a in players
        .iter_mut()
        .filter(|a| a.world == crate::settings::PRACTICE_WORLDS[slot])
    {
        a.chat("Match durch die Spielleitung abgebrochen. Keine Wertung.");
    }
    practice::apply(players, rt, vec![end]);
    Ok("Match ohne Wertung beendet.".into())
}

fn live_console(v: &Value, players: &mut [Player], rt: &mut Runtime, m: &Metrics) -> ResultText {
    let raw = field(v, "text")?.trim().trim_start_matches('/');
    let text = raw.strip_prefix("obsidian ").unwrap_or(raw).trim();
    if text.len() > 1024 {
        return Err("Befehl zu lang.".into());
    }
    let args = text.split_whitespace().collect::<Vec<_>>();
    let result=match args.as_slice(){
["help"]=>Ok("list · stats · performance · plugins · worlds · version · save · backup · reload · say TEXT · kick NAME".into()),
["stats"]=>Ok(format!("{} Spieler | {:.2} TPS | {:.3} ms/tick",players.len(),m.tps,m.mspt)),
["performance"]=>Ok(m.report()),
["version"]=>Ok(format!("Obsidian {}",env!("CARGO_PKG_VERSION"))),
["plugins"]=>Ok(rt.plugin_names().join(" · ")),
["worlds"]=>Ok(rt.worlds.names().collect::<Vec<_>>().join(" · ")),
["list"]=>Ok(format!("{} verbunden | {}",players.len(),players.iter().map(|p|p.name.as_str()).collect::<Vec<_>>().join(", "))),
[action @ ("save"|"backup"|"reload")]=>run(&serde_json::json!({"action":action}),players,rt,m),
["say",..]=>run(&serde_json::json!({"action":"broadcast","text":text[3..].trim()}),players,rt,m),
["kick",name]=>{
let id=players.iter().find(|p|p.name.eq_ignore_ascii_case(name)).ok_or("Spieler nicht online.")?.id;
run(&serde_json::json!({"action":"kick","id":id}),players,rt,m)
}
_=>Err("Unbekannter Dashboard-Befehl. Mit help die Liste anzeigen.".into())
};
    match &result {
        Ok(output) => crate::console::log("CONSOLE", output),
        Err(error) => crate::console::log("ERROR", error),
    }
    result
}
pub(super) fn run(v: &Value, players: &mut [Player], rt: &mut Runtime, m: &Metrics) -> ResultText {
    if let Some(result) = moderation::action(v, players, rt) {
        return result;
    }
    let kind = field(v, "action")?;
    match kind {
        "console" => live_console(v, players, rt, m),
        "plugin" | "config" | "inventory" | "restoreBackup" | "rollback" | "worldConfig"
        | "startupConfig" | "undoStartup" => manage::execute(v, kind, players, rt),
        "kick" => {
            let i = player_index(v, players)?;
            let a = &mut players[i];
            a.emit(message(33, "Verbindung durch die Spielleitung getrennt."));
            a.closed = true;
            Ok(format!("{} wurde getrennt.", a.name))
        }
        "ban" | "unban" | "allow" | "disallow" | "whitelist" => access(v, kind, players, rt),
        "move" => move_player(v, players, rt),
        "message" | "broadcast" => {
            let text = field(v, "text")?.trim();
            if text.chars().count() > 256 {
                return Err("Maximal 256 Zeichen pro Nachricht.".into());
            }
            if kind == "message" {
                let i = player_index(v, players)?;
                players[i].chat(&format!("Spielleitung · {text}"));
                Ok(format!("Nachricht an {} gesendet.", players[i].name))
            } else {
                let packet = ui::notice(&format!("Ankündigung · {text}"));
                let mut n = 0;
                for a in players.iter_mut().filter(|p| p.ready && !p.closed) {
                    a.emit(packet.clone());
                    n += 1;
                }
                if n == 0 {
                    return Err("Keine Spieler verbunden.".into());
                }
                Ok(format!("Ankündigung an {n} Spieler gesendet."))
            }
        }
        "leave" => {
            let i = player_index(v, players)?;
            let a = &players[i];
            if a.before_match.is_none() && !rt.practice.queued(a.id) {
                return Err("Kein Match oder Warteschlangenplatz gefunden.".into());
            }
            let id = a.id;
            practice::command(players, rt, id, "leave");
            if rt.practice.queued(id) || rt.practice.fighting(id) {
                return Err("Spieler konnte nicht entfernt werden.".into());
            }
            Ok("Teilnahme beendet.".into())
        }
        "endMatch" => cancel(v, players, rt),
        "save" => {
            rt.persist(players)?;
            Ok("Welten und Profile gespeichert.".into())
        }
        "backup" => rt.request_backup(players),
        "stop" => {
            STOP.store(true, Relaxed);
            Ok("Server wird beendet.".into())
        }
        "reload" | "seasonNext" => {
            if !rt.matches.is_empty()
                || !rt.finishes.is_empty()
                || players.iter().any(|a| rt.practice.queued(a.id))
            {
                return Err("Zuerst Matches und Warteschlangen beenden.".into());
            }
            if kind == "reload" {
                control::reload(players, rt)?;
                Ok("Konfiguration und Plugins neu geladen.".into())
            } else {
                rt.ratings
                    .as_mut()
                    .ok_or("Practice ist deaktiviert.")?
                    .rotate()
            }
        }
        "createWorld" => {
            let name = field(v, "name")?;
            if storage::managed(&rt.cfg, name) || !rt.worlds.create(name) {
                return Err("Name ungültig, belegt oder Weltlimit erreicht.".into());
            }
            Ok(format!("Welt {name} erstellt."))
        }
        "border" => {
            let world = field(v, "world")?;
            let radius = number(v, "radius", 16., 29_999_984.)?;
            if storage::managed(&rt.cfg, world)
                || players
                    .iter()
                    .any(|a| a.before_match.as_ref().is_some_and(|p| p.world == world))
            {
                return Err("Practice reserviert diese Welt.".into());
            }
            if players
                .iter()
                .any(|a| a.world == world && a.pos[0].abs().max(a.pos[2].abs()) + 0.3 > radius)
            {
                return Err("Spieler außerhalb der neuen Grenze.".into());
            }
            if !rt.worlds.set_border(world, radius) {
                return Err("Welt oder Radius ungültig.".into());
            }
            for p in players.iter_mut().filter(|a| a.world == world) {
                p.emit(ui::border(radius))
            }
            Ok(format!("Radius von {world} auf {radius} gesetzt."))
        }
        "combat" => {
            let horizontal = number(v, "horizontal", 0., 2.)?;
            let vertical = number(v, "vertical", 0., 2.)?;
            let sprint = number(v, "sprint", 0., 2.)?;
            let reach = number(v, "reach", 1., 6.)?;
            rt.cfg.combat.horizontal = horizontal;
            rt.cfg.combat.vertical = vertical;
            rt.cfg.combat.vertical_limit = vertical;
            rt.cfg.combat.sprint_horizontal = sprint;
            rt.cfg.reach = reach;
            rt.overrides = None;
            Ok("Standardwerte bis zum Neustart oder Neuladen übernommen. ".into())
        }
        _ => Err("Unbekannte Dashboard-Aktion.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rejects_markup_commands_and_invalid_numeric_fields() {
        for raw in ["", "  ", "hi\nstop", "§kspam"] {
            assert!(field(&json!({"text":raw}), "text").is_err());
        }
        for id in [
            json!(-1),
            json!(0),
            json!(1.5),
            json!("5"),
            json!(4294967296u64),
        ] {
            assert!(identifier(&id).is_err());
        }
        assert!(number(&json!({"reach":6.01}), "reach", 1., 6.).is_err());
        assert_eq!(number(&json!({"reach":6}), "reach", 1., 6.), Ok(6.));
    }
}
