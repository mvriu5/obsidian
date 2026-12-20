use super::*;
use crate::stack::{Item, Stack};
#[path = "permissions.rs"]
mod permissions;
pub(super) use permissions::Permissions;

// Keep the last two accepted main configurations in memory only. Access and
// plugin policy are read afresh, never resurrected from an obsolete snapshot.
#[derive(Default)]
struct Versions {
    pending: Option<(String, serde_json::Value)>,
    revision: u64,
    editable_previous: bool,
    current: String,
    previous: Option<String>,
}
impl Versions {
    fn accept(&mut self, candidate: String) {
        if self.current != candidate {
            self.previous = Some(std::mem::replace(&mut self.current, candidate));
        }
    }
}
static VERSIONS: std::sync::Mutex<Option<Versions>> = std::sync::Mutex::new(None);
pub(super) fn remember_config() -> Result<(), String> {
    let current = std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?;
    Settings::load_from(&current)?;
    *VERSIONS
        .lock()
        .map_err(|_| "Konfigurationsspeicher fehlt")? = Some(Versions {
        current,
        previous: None,
        revision: rand::random(),
        ..Default::default()
    });
    Ok(())
}

pub(super) fn reload(players: &mut [Player], rt: &mut Runtime) -> Result<(), String> {
    apply_config(players, rt, false, None)
}
pub(super) fn rollback(players: &mut [Player], rt: &mut Runtime) -> Result<(), String> {
    apply_config(players, rt, true, None)
}
pub(super) fn can_rollback() -> bool {
    VERSIONS.lock().is_ok_and(|v| {
        v.as_ref()
            .is_some_and(|s| s.previous.is_some() && s.editable_previous && s.pending.is_none())
    })
}
pub(super) fn revision() -> (String, serde_json::Value) {
    let lock = VERSIONS.lock().unwrap();
    lock.as_ref()
        .map(|s| {
            (
                s.revision.to_string(),
                s.pending.as_ref().map(|p| p.1.clone()).unwrap_or_default(),
            )
        })
        .unwrap_or_default()
}
pub(super) fn stage(
    next: Option<(&serde_json::Value, serde_json::Value)>,
) -> Result<String, String> {
    let mut lock = VERSIONS.lock().map_err(|_| "Konfiguration gesperrt")?;
    let s = lock.as_mut().ok_or("Konfiguration fehlt")?;
    let disk = std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?;
    if &disk != s.pending.as_ref().map_or(&s.current, |p| &p.0) {
        return Err("Datei extern geändert.".into());
    }
    let staged = if let Some((v, safe)) = next {
        let mut doc = s
            .current
            .parse::<toml::Table>()
            .map_err(|e| e.to_string())?;
        doc.insert(
            "view_distance".into(),
            toml::Value::Integer(v["viewDistance"].as_i64().ok_or("Sichtweite fehlt")?),
        );
        let practice = doc
            .entry("practice")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or("Practice fehlt")?;
        for (key, field) in [("practice", "enabled"), ("lobby", "lobby")] {
            practice.insert(
                field.into(),
                toml::Value::Boolean(v[key].as_bool().ok_or("Schalter fehlt")?),
            );
        }
        let raw = toml::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        Settings::load_from(&raw)?;
        Some((raw, safe))
    } else {
        if s.pending.is_none() {
            return Err("Keine vorgemerkten Änderungen.".into());
        }
        None
    };
    let target = staged.as_ref().map_or(&s.current, |p| &p.0);
    storage::atomic(std::path::Path::new("obsidian.toml"), target.as_bytes())
        .map_err(|e| e.to_string())?;
    s.pending = staged;
    s.revision = s.revision.wrapping_add(1);
    Ok(if s.pending.is_some() {
        "Für den nächsten Start gespeichert."
    } else {
        "Vormerkung zurückgenommen."
    }
    .into())
}
pub(super) fn configure(
    players: &mut [Player],
    rt: &mut Runtime,
    update: fn(&str, &serde_json::Value) -> Result<String, String>,
    input: &serde_json::Value,
) -> Result<(), String> {
    let current = std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?;
    let next = update(&current, input)?;
    apply_config(players, rt, false, Some((current, next)))
}
fn apply_config(
    players: &mut [Player],
    rt: &mut Runtime,
    rollback: bool,
    update: Option<(String, String)>,
) -> Result<(), String> {
    let mut locked = VERSIONS
        .lock()
        .map_err(|_| "Konfigurationsspeicher fehlt")?;
    let versions = locked
        .as_mut()
        .ok_or("Keine Startkonfiguration gespeichert")?;
    let disk = std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?;
    let write = rollback || update.is_some();
    if versions.pending.is_some() {
        return Err("Neustart oder Rücknahme der vorgemerkten Einstellungen erforderlich.".into());
    }
    let candidate = if let Some((original, next)) = update {
        if original != disk || disk != versions.current {
            return Err("Konfiguration extern geändert. Erst neu laden.".into());
        }
        next
    } else if rollback {
        if disk != versions.current {
            return Err(
                "Nicht geladene Änderungen in obsidian.toml. Datei zuerst sichern und abgleichen."
                    .into(),
            );
        }
        versions
            .previous
            .clone()
            .ok_or("Keine frühere Konfiguration vorhanden.")?
    } else {
        disk
    };
    let cfg = Settings::load_from(&candidate)?;
    let permissions = Permissions::load()?;
    if cfg.practice.enabled != rt.cfg.practice.enabled || cfg.lobby() != rt.cfg.lobby() {
        return Err("Practice enable/disable requires restart".into());
    }
    if players.iter().any(|a| a.before_match.is_some()) {
        return Err("Finish active duels before reload".into());
    }
    if cfg.view_distance != rt.cfg.view_distance
        || cfg.network != rt.cfg.network
        || cfg.port != rt.cfg.port
    {
        return Err("Network changes require restart".into());
    }
    let mut worlds = rt.worlds.clone();
    for name in rt
        .cfg
        .instances
        .keys()
        .filter(|n| !cfg.instances.contains_key(*n))
    {
        if name == "world" {
            worlds.set_border(name, 1024.);
        } else {
            worlds.remove(name);
        }
    }
    cfg.populate(&mut worlds)?;
    if players.iter().any(|a| !worlds.inside(&a.world, a.pos)) {
        return Err("Move players out before removing or shrinking their world".into());
    }
    if worlds
        .names()
        .any(|w| worlds.is_void(w) != rt.worlds.is_void(w))
    {
        return Err("Restart required to change terrain type".into());
    }
    let access = storage::Access::load()?;
    rt.plugins.flush().map_err(|e| e.to_string())?;
    let plugins = Plugins::load()?;
    if write {
        storage::atomic(std::path::Path::new("obsidian.toml"), candidate.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    if candidate != versions.current {
        versions.revision = versions.revision.wrapping_add(1);
        versions.editable_previous = write && (!rollback || versions.editable_previous);
    }
    versions.accept(candidate);
    drop(locked);
    rt.permissions = permissions;
    rt.access = access;
    for name in rt.worlds.names().filter(|n| !worlds.contains(n)) {
        rt.spawns.remove(name);
        rt.blocks.remove(name);
        rt.containers.remove(name);
        rt.projectiles.remove_world(name)
    }
    rt.worlds = worlds;
    rt.cfg = cfg;
    rt.blocks.set_regions(rt.cfg.region_rules());
    rt.plugins = plugins;
    let actions = rt.practice.reset();
    practice::apply(players, rt, actions);
    rt.overrides = None;
    for a in players.iter_mut() {
        a.admin = admin(&rt.cfg, &a.name, a.local_owner);
        a.staff_access = a.admin || rt.permissions.allows(&a.name, "staff");
        if !a.staff_access {
            a.watch.set_alerts(false)
        }
        if a.apply_world_rules(rt.cfg.world_rules(&a.world)) {
            a.emit(a.vitals());
        }
        if !rt.access.allowed(&a.name) {
            a.emit(message(33, "Access revoked"));
            a.closed = true;
        }
        hud::clear(a);
        practice_ui::clear(a);
        a.clear_ui();
        practice_ui::refresh(a, rt);
        a.emit(ui::border(rt.worlds.radius(&a.world)));
        a.diagnostics = Default::default();
        a.debug = false;
        a.hitboxes = false;
        a.emit(crate::commands::tree(
            a.admin,
            &rt.commands(a.admin),
            rt.permissions.nodes(&a.name),
        ));
    }
    Ok(())
}
pub(super) fn admin(cfg: &Settings, name: &str, local_owner: bool) -> bool {
    if !cfg.network.bind.is_loopback() && !storage::verified(cfg) {
        return false;
    }
    cfg.operators.iter().any(|s| s.eq_ignore_ascii_case(name))
        || (cfg.operators.is_empty()
            && local_owner
            && cfg.local_admin
            && cfg.network.bind.is_loopback()
            && !cfg.network.online_mode)
}

fn combat(rt: &mut Runtime, world: &str, args: &[&str]) -> String {
    let (_, reach, c) = rt.cfg.rules(world);
    let (mut reach, mut rules) = rt.overrides.unwrap_or((reach, *c));
    let msg = match args {
        ["profile", "default"] => {
            rt.overrides = None;
            return "Global: default (config)".to_owned();
        }
        ["profile", "legacy"] => {
            rules = obsidian_combat::Config::default();
            reach = 3.;
            "Global: legacy".to_owned()
        }
        ["reach", v] => {
            let Ok(value) = v.parse() else {
                return "Reach: 1..6".into();
            };
            if !(1.0..=6.).contains(&value) {
                return "Reach: 1..6".into();
            }
            reach = value;
            format!("Global: reach {value}")
        }
        ["knockback", "sprint_reset", v] => {
            let Ok(value) = v.parse::<bool>() else {
                return "sprint_reset true | false".into();
            };
            rules.sprint_reset = value;
            format!("Global: sprint reset {value}")
        }
        ["knockback", axis, v] => {
            let Ok(value) = v.parse() else {
                return "Knockback: 0..2".into();
            };
            let range = match *axis {
                "friction_horizontal" | "friction_vertical" => 1.0..=10.0,
                "attacker_slowdown" => 0.0..=1.0,
                _ => 0.0..=2.0,
            };
            if !range.contains(&value) {
                return format!("Knockback: {range:?}");
            }
            match *axis {
                "air_horizontal" => rules.air_horizontal = Some(value),
                "air_vertical" => rules.air_vertical = Some(value),
                "vertical_limit" => rules.vertical_limit = value,
                "sprint_vertical" => rules.sprint_vertical = value,
                "friction_horizontal" => rules.friction_horizontal = Some(value),
                "friction_vertical" => rules.friction_vertical = Some(value),
                "attacker_slowdown" => rules.attacker_slowdown = value,
                "horizontal" => rules.horizontal = value,
                "vertical" => {
                    rules.vertical = value;
                    rules.vertical_limit = value;
                }
                "sprint" => rules.sprint_horizontal = value,
                _ => return "horizontal | vertical | sprint".into(),
            }
            format!("Global: knockback {axis} {value}")
        }
        _ => {
            return format!(
                "Global: reach {reach}, horizontal {}, vertical {}, sprint {}, immunity {} ms, air {}/{}, friction {}/{}, slowdown {}, reset {}",
                rules.horizontal,
                rules.vertical,
                rules.sprint_horizontal,
                rules.hurt_resistance_ticks * 50,
                rules.air_horizontal.unwrap_or(rules.horizontal),
                rules.air_vertical.unwrap_or(rules.vertical),
                rules.friction_horizontal.unwrap_or(rules.friction),
                rules.friction_vertical.unwrap_or(rules.friction),
                rules.attacker_slowdown,
                rules.sprint_reset
            );
        }
    };
    rt.overrides = Some((reach, rules));
    msg
}
const HELP: &str = "/obsidian performance | worlds | entities | plugins | debug movement/damage/packets | reload | rollback | staff | reports | combat profile legacy/default | combat knockback horizontal/vertical/sprint <n> | combat reach <n> | combat debug | hitbox debug";
pub(super) fn console_item(rt: &Runtime, players: &mut [Player], name: &str, parts: &[&str]) {
    let Some(i) = players
        .iter()
        .position(|a| a.name.eq_ignore_ascii_case(name))
    else {
        return;
    };
    players.swap(i, 0);
    let (a, others) = players.split_first_mut().unwrap();
    let result = match parts {
        ["give", _, id] | ["give", _, id, _] => {
            let count = parts.get(3).unwrap_or(&"1").parse::<u8>().unwrap_or(0);
            if let Some(item) = Item::from_name(id)
                && count > 0
                && count <= item.max_stack()
            {
                let left = a.inventory.insert(Stack::new(item, count));
                format!("Given {} x {}", count - left.count, id)
            } else {
                "Invalid item or count".into()
            }
        }
        ["enchant", _, kind, level]
            if level
                .parse::<u8>()
                .ok()
                .is_some_and(|n| a.inventory.enchant(kind, n)) =>
        {
            format!("Enchanted: {kind} {level}")
        }
        _ => "Invalid arguments or incompatible item".into(),
    };

    a.batch(a.inventory.resync());
    a.broadcast(others, vec![a.inventory.full_equipment(a.id)]);
    practice_ui::refresh(a, rt);
    println!("{result}");
}
pub(super) fn handle(
    players: &mut [Player],
    actor: i32,
    body: &[u8],
    rt: &mut Runtime,
    m: &Metrics,
) {
    let mut r = body;
    let Ok(command) = text(&mut r, 1024) else {
        return;
    };
    let Some(i) = players
        .iter()
        .position(|a| a.id == actor && a.ready && !a.closed)
    else {
        return;
    };
    let mut raw = command.trim_start_matches('/').split_ascii_whitespace();
    let mut root = raw.next().unwrap_or("").to_ascii_lowercase();
    if root == "obsidian" {
        root = raw.next().unwrap_or("").to_ascii_lowercase();
    } else if !crate::commands::direct(&root, rt.cfg.practice.enabled) {
        players[i].chat("Unbekannter Befehl · /help");
        return;
    }
    let parts = (!root.is_empty())
        .then_some(root.as_str())
        .into_iter()
        .chain(raw)
        .collect::<Vec<_>>();

    if moderation::command(players, actor, &parts, rt) {
        return;
    }
    if rt.cfg.practice.enabled {
        if parts
            .first()
            .is_some_and(|cmd| practice::COMMANDS.contains(cmd))
        {
            practice::command(players, rt, actor, &parts.join(" "));
            return;
        }
        if parts.is_empty() || parts == ["help"] {
            players[i].chat("§bPractice §8· §f/duel <Name> §8· §f/duel accept <Name> §8· §f/queue §8· §f/editor §8· §f/party §8· §f/profile §8· §f/friends §8· §f/leave");
        }
    }
    let admin = players[i].admin;
    let capability = match root.as_str() {
        "alerts" => "staff",
        "rollback" => "reload",
        other => other,
    };
    let permitted = admin || rt.permissions.allows(&players[i].name, capability);
    let world = players[i].world.clone();
    if let Some(first) = parts.first()
        && !matches!(
            *first,
            "help"
                | "stats"
                | "ping"
                | "version"
                | "performance"
                | "worlds"
                | "entities"
                | "plugins"
                | "debug"
                | "combat"
                | "hitbox"
                | "reload"
                | "rollback"
                | "alerts"
        )
        && rt.plugins.command(actor, admin, &parts.join(" "))
    {
        return;
    }
    let msg = match parts.as_slice() {
        [] | ["help"] if admin => HELP.into(),
        [] | ["help"] => "/stats · /ping · /version".into(),
        ["version"] => format!(
            "Obsidian {} | Java {} | protocol {}",
            env!("CARGO_PKG_VERSION"),
            crate::VERSION,
            crate::PROTOCOL
        ),
        ["ping"] => format!("Ping: {} ms", players[i].latency),
        ["stats"] => format!(
            "Players {} | TPS {:.2} | MSPT {:.3} | Packets {}",
            ONLINE.load(Relaxed),
            m.tps,
            m.mspt,
            PACKETS.load(Relaxed)
        ),
        _ if !permitted => "Keine Berechtigung.".into(),
        ["alerts"] => players[i].watch.toggle(),
        ["performance"] => m.report(),
        ["worlds"] => rt
            .worlds
            .names()
            .map(|w| format!("{w} ({})", rt.worlds.radius(w)))
            .collect::<Vec<_>>()
            .join(", "),
        ["entities"] => format!(
            "{} players | {} other entities in {}",
            players.iter().filter(|p| p.world == world).count(),
            rt.projectiles.count(&world),
            world
        ),
        ["plugins"] => format!(
            "Plugins ({}): {}",
            rt.plugin_names().len(),
            rt.plugin_names().join(", ")
        ),
        ["debug", key] => players[i].diagnostics.toggle(key),
        [cmd @ ("reload" | "rollback")] => match if *cmd == "rollback" {
            rollback(players, rt)
        } else {
            reload(players, rt)
        } {
            Ok(()) => "Konfiguration, Welten und Plugins aktualisiert.".into(),
            Err(e) => format!(
                "Reload rejected: {}",
                e.lines().next().unwrap_or("invalid input")
            ),
        },
        ["combat", "debug"] => {
            players[i].debug ^= true;
            format!("Combat debug: {}", players[i].debug)
        }
        ["hitbox", "debug"] => {
            players[i].hitboxes ^= true;
            format!("Hitbox debug: {}", players[i].hitboxes)
        }
        ["combat", args @ ..] => combat(rt, &world, args),
        _ => "Use /obsidian help".into(),
    };
    if let Some(a) = players.iter_mut().find(|a| a.id == actor) {
        a.chat(&msg)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_reload_keeps_rollback_point() {
        let mut versions = Versions {
            current: "initial".into(),
            previous: None,
            ..Default::default()
        };
        versions.accept("new".into());
        versions.accept("new".into());
        assert_eq!(versions.previous.as_deref(), Some("initial"));
    }
    #[test]
    fn internal_only() {
        let mut c: Settings = toml::from_str("port=25565\nlocal_admin=true\n[combat]").unwrap();
        assert!(admin(&c, "A", true));
        assert!(!admin(&c, "A", false));
        c.network.online_mode = true;
        assert!(!admin(&c, "A", true));
        c.operators.push("X".into());
        assert!(admin(&c, "x", false));
        assert!(!admin(&c, "A", true));
    }
}
