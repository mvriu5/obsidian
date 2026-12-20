use super::*;
use crate::stack::{Item, Stack};
use serde_json::json;
use std::{fs, path::Path};

pub(crate) fn items() -> Value {
    Value::Array(
        (1..)
            .map_while(Item::from_id)
            .map(|i| json!({"name":i.name(),"max":i.max_stack()}))
            .collect(),
    )
}

pub(in crate::arena) fn editable(p: &Player, rt: &Runtime) -> bool {
    p.ready
        && !p.closed
        && !p.dead
        && !p.pending
        && !p.spectating
        && !p.celebrating
        && p.before_match.is_none()
        && !rt.practice.queued(p.id)
        && !practice_ui::opened(p)
        && p.container.is_none()
        && p.trade.is_none()
        && !p.inventory.is_open()
        && !p.inventory.dragging()
        && p.inventory.cursor().is_empty()
}

fn edit(v: &Value, players: &mut [Player], rt: &Runtime) -> ResultText {
    let i = player_index(v, players)?;
    let p = &mut players[i];
    if !editable(p, rt) {
        return Err("Inventar ist gerade gesperrt.".into());
    }
    let slot = v["slot"]
        .as_u64()
        .filter(|n| (9..=44).contains(n))
        .ok_or("Nur Inventar und Schnellleiste sind editierbar.")? as usize
        - 9;
    let old = p.inventory.player_slots()[slot];
    let old_name = if old.is_empty() { "" } else { old.item.name() };
    if v["previousItem"] != old_name || v["previousCount"].as_u64() != Some(old.count as u64) {
        return Err("Dieser Platz hat sich geändert. Bitte neu auswählen.".into());
    }
    let name = v["item"].as_str().ok_or("Item fehlt.")?;
    let count = v["count"]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .ok_or("Ungültige Menge.")?;
    let new = if name.is_empty() && count == 0 {
        Stack::default()
    } else {
        let item = Item::from_name(name)
            .filter(|i| i.name() == name && (1..=i.max_stack()).contains(&count))
            .ok_or("Item oder Stapelgröße ungültig.")?;
        if old_name == name {
            Stack { count, ..old }
        } else {
            Stack::new(item, count)
        }
    };
    p.cancel_use();
    p.inventory.player_slots_mut()[slot] = new;
    p.inventory.changed();
    if rt.cfg.lobby() && p.world == "lobby" {
        practice_ui::refresh(p, rt);
    } else {
        p.batch(p.inventory.resync());
    }
    let packet = p.inventory.full_equipment(p.id);

    players.swap(0, i);
    let (p, others) = players.split_first_mut().unwrap();
    p.broadcast(others, vec![packet]);
    players.swap(0, i);
    Ok("Inventar synchronisiert.".into())
}

fn config(raw: &str, v: &Value) -> ResultText {
    let mut doc = raw.parse::<toml::Table>().map_err(|e| e.to_string())?;
    doc.insert(
        "pvp".into(),
        toml::Value::Boolean(v["pvp"].as_bool().ok_or("PvP fehlt.")?),
    );
    doc.insert(
        "reach".into(),
        toml::Value::Float(number(v, "reach", 1., 6.)?),
    );
    let combat = doc
        .get_mut("combat")
        .and_then(toml::Value::as_table_mut)
        .ok_or("combat fehlt.")?;
    for (key, field) in [
        ("horizontal", "horizontal"),
        ("vertical", "vertical"),
        ("sprint", "sprint_horizontal"),
        ("verticalLimit", "vertical_limit"),
    ] {
        let value = toml::Value::Float(number(v, key, 0., 2.)?);
        if let Some(kb) = combat
            .get_mut("knockback")
            .and_then(toml::Value::as_table_mut)
            .filter(|kb| kb.contains_key(field))
        {
            kb.insert(field.into(), value);
        } else {
            combat.insert(field.into(), value);
        }
    }
    for (key, field, lo, hi) in [
        ("damageScale", "damage_scale", 0.1, 5.),
        ("criticalMultiplier", "critical_multiplier", 1., 5.),
        ("sharpness", "sharpness_per_level", 0., 10.),
        ("sprintVertical", "sprint_vertical", 0., 2.),
        ("friction", "friction", 1., 10.),
        ("slowdown", "attacker_slowdown", 0., 1.),
        ("sprintReset", "sprint_reset", 0., 1.),
        ("hurtTicks", "hurt_resistance_ticks", 0., 100.),
    ] {
        if v.get(key).is_none() {
            continue;
        }
        let value = match key {
            "sprintReset" => toml::Value::Boolean(v[key].as_bool().ok_or("Sprint-Reset ungültig")?),
            "hurtTicks" => toml::Value::Integer(
                v[key]
                    .as_i64()
                    .filter(|n| (0..=100).contains(n))
                    .ok_or("Trefferschutz ungültig")?,
            ),
            _ => toml::Value::Float(number(v, key, lo, hi)?),
        };
        if let Some(kb) = combat
            .get_mut("knockback")
            .and_then(toml::Value::as_table_mut)
            .filter(|kb| kb.contains_key(field))
        {
            kb.insert(field.into(), value);
        } else {
            combat.insert(field.into(), value);
        }
    }
    // Keep comments and line endings for ordinary scalar assignments. A
    // second parse checks the complete result, including multiline literals.
    let mut section = "";
    let mut text = String::with_capacity(raw.len());
    for line in raw.split_inclusive('\n') {
        let body = line.split('#').next().unwrap_or_default();
        if body.trim_start().starts_with('[') {
            section = body.trim();
        }
        if let Some((key, value)) = body.split_once('=') {
            let key = key.trim();
            let replacement = match (section, key) {
                ("", "pvp" | "reach") => doc.get(key),
                (
                    "[combat]",
                    "damage_scale"
                    | "critical_multiplier"
                    | "sharpness_per_level"
                    | "sprint_vertical"
                    | "friction"
                    | "attacker_slowdown"
                    | "sprint_reset"
                    | "hurt_resistance_ticks",
                ) => doc["combat"].get(key),
                (
                    "[combat]",
                    "horizontal" | "vertical" | "vertical_limit" | "sprint_horizontal",
                ) => doc["combat"].get(key),
                (
                    "[combat.knockback]",
                    "horizontal" | "vertical" | "vertical_limit" | "sprint_horizontal",
                ) => doc["combat"].get("knockback").and_then(|v| v.get(key)),
                _ => None,
            };
            if let Some(new) = replacement
                && !value.trim().is_empty()
            {
                let start = body.len() - value.trim_start().len();
                text.push_str(&line[..start]);
                text.push_str(&new.to_string());
                text.push_str(&line[start + value.trim().len()..]);
                continue;
            }
        }
        text.push_str(line);
    }
    if text
        .parse::<toml::Table>()
        .is_ok_and(|parsed| parsed == doc)
    {
        return Ok(text);
    }
    toml::to_string_pretty(&doc).map_err(|e| e.to_string())
}

fn plugins() -> Vec<(String, bool)> {
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir("plugins") {
        for e in entries.flatten().take(512) {
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Ok(n) = e.file_name().into_string() else {
                continue;
            };
            let base = n.strip_suffix(".disabled").unwrap_or(&n);
            if base.ends_with(".wat") || base.ends_with(".wasm") {
                list.push((base.to_owned(), base == n));
            }
        }
    }
    list.sort();
    list
}

fn toggle(v: &Value, players: &mut [Player], rt: &mut Runtime) -> ResultText {
    let name = field(v, "name")?;
    let enabled = v["enabled"].as_bool().ok_or("Status fehlt.")?;
    if name.contains(['/', '\\', ':'])
        || !plugins().iter().any(|(s, on)| s == name && *on != enabled)
    {
        return Err("Plugin nicht verfügbar oder bereits umgestellt.".into());
    }
    let root = Path::new("plugins");
    if !fs::symlink_metadata(root).is_ok_and(|m| m.is_dir() && !m.is_symlink()) {
        return Err("Pluginordner ungültig.".into());
    }
    let mut from = root.join(name);
    let mut to = root.join(format!("{name}.disabled"));
    if enabled {
        std::mem::swap(&mut from, &mut to)
    }
    if !matches!(fs::symlink_metadata(&to),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Err("Zieldatei bereits vorhanden.".into());
    }
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    if let Err(e) = control::reload(players, rt) {
        fs::rename(&to, &from).map_err(|err| format!("{e} · Rücknahme fehlgeschlagen: {err}"))?;
        return Err(e);
    }
    Ok(format!("{name} aktualisiert."))
}

const SWITCHES: [&str; 12] = [
    "pvp",
    "hunger",
    "fall_damage",
    "damage",
    "environment_damage",
    "natural_regeneration",
    "block_breaking",
    "block_placing",
    "item_dropping",
    "player_collision",
    "daylight_cycle",
    "physics",
];
fn section<'a>(doc: &'a mut toml::Table, name: &str) -> Result<&'a mut toml::Table, String> {
    doc.entry(name)
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .ok_or_else(|| "Ungültige Tabelle".into())
}
fn world_config(raw: &str, v: &Value) -> ResultText {
    let name = field(v, "name")?;
    let mut doc = raw.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let instance = section(section(&mut doc, "instances")?, name)?;
    instance.insert(
        "radius".into(),
        toml::Value::Float(number(v, "radius", 16., 29999984.)?),
    );
    instance.insert(
        "pvp".into(),
        toml::Value::Boolean(v["instancePvp"].as_bool().ok_or("Instanz-PvP fehlt")?),
    );
    let rules = section(section(&mut doc, "worlds")?, name)?;
    for key in SWITCHES {
        rules.insert(
            key.into(),
            toml::Value::Boolean(v[key].as_bool().ok_or_else(|| format!("{key} fehlt"))?),
        );
    }
    for key in ["view_distance", "time"] {
        rules.insert(
            key.into(),
            toml::Value::Integer(v[key].as_i64().ok_or_else(|| format!("{key} fehlt"))?),
        );
    }
    rules.insert(
        "weather".into(),
        toml::Value::String(field(v, "weather")?.into()),
    );
    toml::to_string_pretty(&doc).map_err(|e| e.to_string())
}
pub(in crate::arena) fn management(rt: &Runtime) -> Value {
    let c = &rt.cfg.combat;
    let (backups, status) = backups::catalog();
    let (revision, pending) = control::revision();
    let worlds=rt.worlds.names().filter(|w| !storage::managed(&rt.cfg,w)&& (*w=="world"||rt.cfg.instances.contains_key(*w))).map(|name|{
        let r=rt.cfg.worlds.get(name).copied().unwrap_or_default();
        let inst=rt.cfg.instances.get(name);
        json!({"name":name,"radius":inst.map_or_else(||rt.worlds.radius(name),|i|i.radius),"instancePvp":inst.and_then(|i|i.pvp).unwrap_or(true),
        "pvp":r.pvp,"hunger":r.hunger,"damage":r.damage,"fall_damage":r.fall_damage,"environment_damage":r.environment_damage,"natural_regeneration":r.natural_regeneration,"block_breaking":r.block_breaking,"block_placing":r.block_placing,"item_dropping":r.item_dropping,"player_collision":r.player_collision,"weather":r.weather.name(),"time":r.time,"daylight_cycle":r.daylight_cycle,"physics":r.physics,"view_distance":r.view_distance})
    }).collect::<Vec<_>>();
    json!({"worlds":worlds,"revision":revision,"pending":pending,"startup":{"viewDistance":rt.cfg.view_distance,"practice":rt.cfg.practice.enabled,"lobby":rt.cfg.practice.lobby},
    "config":{"pvp":rt.cfg.pvp,"reach":rt.cfg.reach,"horizontal":c.horizontal,"vertical":c.vertical,"verticalLimit":c.vertical_limit,"sprint":c.sprint_horizontal,"damageScale":c.damage_scale,"criticalMultiplier":c.critical_multiplier,"sharpness":c.sharpness_per_level,"hurtTicks":c.hurt_resistance_ticks,"sprintVertical":c.sprint_vertical,"friction":c.friction,"slowdown":c.attacker_slowdown,"sprintReset":c.sprint_reset},
 "canRollback":control::can_rollback(),
 "plugins":plugins().into_iter().map(|(name,enabled)|json!({"name":name,"enabled":enabled})).collect::<Vec<_>>(),
 "backups":backups,"restoreStatus":status})
}

pub(super) fn execute(
    v: &Value,
    kind: &str,
    players: &mut [Player],
    rt: &mut Runtime,
) -> ResultText {
    if kind == "inventory" {
        return edit(v, players, rt);
    }
    if kind == "restoreBackup" {
        return backups::recover(field(v, "name")?);
    }
    if kind != "plugin" && v["revision"].as_str() != Some(control::revision().0.as_str()) {
        return Err("Einstellungen inzwischen geändert. Bitte neu öffnen.".into());
    }
    if kind == "startupConfig" {
        return control::stage(Some((
            v,
            json!({"viewDistance":v["viewDistance"],"practice":v["practice"],"lobby":v["lobby"]}),
        )));
    }
    if kind == "undoStartup" {
        return control::stage(None);
    }
    if !rt.matches.is_empty()
        || !rt.finishes.is_empty()
        || players
            .iter()
            .any(|p| rt.practice.queued(p.id) || p.before_match.is_some())
    {
        return Err("Zuerst Matches und Warteschlangen beenden.".into());
    }
    match kind {
        "plugin" => toggle(v, players, rt),
        "worldConfig" => {
            let name = field(v, "name")?;
            if storage::managed(&rt.cfg, name)
                || !rt.worlds.contains(name)
                || (name != "world" && !rt.cfg.instances.contains_key(name))
            {
                return Err("Nicht konfigurierbare Welt".into());
            }
            control::configure(players, rt, world_config, v)
                .map(|()| "Weltregeln gespeichert.".into())
        }
        "config" => control::configure(players, rt, config, v)
            .map(|()| "Konfiguration gespeichert und geladen.".into()),
        "rollback" => {
            if !control::can_rollback() {
                return Err("Kein Dashboard-Änderungsstand verfügbar.".into());
            }
            control::rollback(players, rt).map(|()| "Vorherige Konfiguration geladen.".into())
        }
        _ => Err("Unbekannte Aktion.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn world_editor_limits_changes_to_public_gameplay_fields() {
        let mut v = json!({"name":"world","instancePvp":false,"radius":128,"weather":"rain","time":9000,"view_distance":3,
            "local_admin":true,"network":{"bind":"0.0.0.0"},"auto_restore":true});
        for key in SWITCHES {
            v[key] = json!(true);
        }
        let text = world_config(
            "port=25565\nlocal_admin=false\n[combat]\n[instances.world]\nradius=64",
            &v,
        )
        .unwrap();
        let cfg = Settings::load_from(&text).unwrap();
        assert!(cfg.network.bind.is_loopback());
        assert!(!cfg.local_admin);
        assert!(!cfg.world_rules("world").auto_restore);
        assert!(!cfg.world_rules("world").pvp);
        assert_eq!(cfg.world_rules("world").time, 9000);
        v["time"] = json!(24000);
        assert!(Settings::load_from(&world_config(&text, &v).unwrap()).is_err());
    }
    #[test]
    fn nested_knockback_is_edited_in_place() {
        let v = json!({"pvp":false,"reach":3.1,"horizontal":0.31,"vertical":0.32,"sprint":0.4,"verticalLimit":0.39});
        let raw = config("port=25565\n[combat.knockback]\nhorizontal=0.25", &v).unwrap();
        let cfg = Settings::load_from(&raw).unwrap();
        assert!(!cfg.pvp);
        assert_eq!(cfg.combat.horizontal, 0.31);
        assert_eq!(cfg.combat.vertical_limit, 0.39);
        let commented = "# server\r\nport=25565\r\npvp=true # active\r\nreach=3.0\r\n[combat]\r\nhorizontal=0.1\r\nvertical=0.2\r\nsprint_horizontal=0.5\r\nvertical_limit=0.7\r\n";
        assert!(
            config(commented, &v)
                .unwrap()
                .contains("pvp=false # active\r\n")
        );
    }
}
