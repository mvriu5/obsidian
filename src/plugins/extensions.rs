//! Additional imports share the original actor, fuel and call limits.
use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender};

#[derive(Default)]
pub struct Entity {
    pub name: String,
    pub pos: [f64; 3],
    pub angles: [f32; 2],
    pub hp: f32,
    pub flags: i32,
    pub radius: f64,
    pub void: bool,
    pub replay: Option<String>,
    pub grants: Vec<String>,
    pub hidden: bool,
}

pub(super) struct Extension {
    id: String,
    requires: Vec<String>,
    pub priority: [i32; 26],
    pub cancelled: bool,
    pub suggestions: BTreeSet<(i32, String)>,
    pub fuel: u64,
    pub budget_us: u32,
    pub max_timers: usize,
    pub memory_kib: usize,
    pub worker: Option<Worker>,
}

impl Default for Extension {
    fn default() -> Self {
        Self {
            id: String::new(),
            requires: vec![],
            priority: [0; 26],
            cancelled: false,
            suggestions: BTreeSet::new(),
            fuel: FUEL,
            budget_us: 1000,
            max_timers: 32,
            memory_kib: 2048,
            worker: None,
        }
    }
}
impl Extension {
    pub fn parse(path: &Path, cfg: &str) -> io::Result<(Values, Self)> {
        let mut table: toml::Table = toml::from_str(cfg).map_err(io::Error::other)?;
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| io::Error::other("invalid module name"))?
            .to_ascii_lowercase();
        let requires: Vec<String> = match table.remove("requires") {
            Some(v) => v.try_into().map_err(io::Error::other)?,
            None => vec![],
        };
        if requires.len() > MAX_PLUGINS || requires.iter().any(|d| !valid_key(d) || d == &id) {
            return Err(io::Error::other("invalid module dependency"));
        }
        let config: Values = toml::Value::Table(table)
            .try_into()
            .map_err(io::Error::other)?;
        let limit = |name: &str, min: i32, max: i32, default: i32| -> io::Result<i32> {
            let value = config.get(name).copied().unwrap_or(default);
            if !(min..=max).contains(&value) {
                return Err(io::Error::other(format!("{name} outside {min}..={max}")));
            }
            Ok(value)
        };
        let ext = Self {
            id,
            requires,
            fuel: limit("fuel", 1, FUEL as i32, FUEL as i32)? as u64,
            budget_us: limit("budget_us", 1, 50000, 1000)? as u32,
            max_timers: limit("max_timers", 0, 32, 32)? as usize,
            memory_kib: limit("memory_kib", 64, 2048, 2048)? as usize,
            ..Self::default()
        };
        Ok((config, ext))
    }
}

impl Plugins {
    // Stable topological order keeps the existing filename order where possible.
    pub(super) fn resolve(&mut self) -> io::Result<()> {
        let mut loaded = BTreeSet::new();
        let mut pending = std::mem::take(&mut self.0);
        while !pending.is_empty() {
            let Some(i) = pending.iter().position(|p| {
                p.store
                    .data()
                    .ext
                    .requires
                    .iter()
                    .all(|d| loaded.contains(d))
            }) else {
                return Err(io::Error::other("missing or circular plugin dependency"));
            };
            let p = pending.remove(i);
            let id = p.store.data().ext.id.clone();
            if !loaded.insert(id.clone()) {
                return Err(io::Error::other(format!("duplicate plugin id {id}")));
            }
            self.0.push(p);
        }
        Ok(())
    }
    pub(super) fn remove_orphans(&mut self) {
        if self
            .0
            .iter()
            .all(|p| p.store.data().ext.requires.is_empty())
        {
            return;
        }
        let mut loaded = BTreeSet::new();
        self.0.retain(|p| {
            let ext = &p.store.data().ext;
            if !ext.requires.iter().all(|d| loaded.contains(d)) {
                eprintln!("Disabled {}: dependency unavailable", p.name);
                return false;
            }
            loaded.insert(ext.id.clone());
            true
        });
    }
    pub fn replay(&mut self, actor: i32, id: &str) {
        if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return;
        }
        for p in &mut self.0 {
            p.store.data_mut().args = id.to_owned();
        }
        self.event(23, actor, 0, 0);
        for p in &mut self.0 {
            p.store.data_mut().args.clear();
        }
    }
}

impl Host {
    fn entity(&self, id: i32) -> Option<&Entity> {
        let actor = self.viewers.get(&self.actor)?;
        if id == 0 || id == self.actor {
            return Some(&actor.entity);
        }
        let viewer = self.viewers.get(&id)?;
        (actor.world == viewer.world && !viewer.entity.hidden).then_some(&viewer.entity)
    }
    pub(super) fn permitted(&self, key: &str) -> bool {
        if self.actor <= 0 {
            return false;
        }
        let v = self.viewers.get(&self.actor);
        if let Some(permission) = self.config.get(&format!("perm_{key}")) {
            return match permission {
                1 => self.admin || v.is_some_and(|v| v.admin),
                2 => true,
                _ => false,
            };
        }
        let node = format!("plugin.{}.{key}", self.ext.id);
        v.is_some_and(|v| v.entity.grants.contains(&node))
    }
    pub(super) fn enqueue(&mut self, kind: i32, token: i32, text: String) -> i32 {
        if self.actor <= 0
            || self.ui.len() >= 16
            || !(1..=12).contains(&kind)
            || (self.practice_event && (6..=9).contains(&kind))
            || text.chars().any(|ch| ch.is_control() && ch != '\n')
        {
            return 0;
        }
        self.ui.push(Ui {
            actor: self.actor,
            kind,
            text,
            token,
        });
        1
    }
}

// A worker has its own WASM instance, no ambient actor or shared guest memory.
// Bounded channels in both directions, no blocking on the game thread. Dropping
// the module disconnects both ends, including a worker blocked on its reply.
type Request = (i32, i32, i32);
pub(super) struct Worker {
    tx: SyncSender<Request>,
    rx: Receiver<(i32, i32, Option<i32>)>,
}
impl Worker {
    pub fn start(engine: &Engine, module: &Module, main: &Host) -> Result<Self, wasmi::Error> {
        let host = Host {
            config: main.config.clone(),
            ext: Extension {
                fuel: main.ext.fuel,
                memory_kib: main.ext.memory_kib,
                max_timers: main.ext.max_timers,
                ..Default::default()
            },
            ..Default::default()
        };
        let (mut store, instance) = Plugin::instance(engine, module, host)?;
        let f = instance.get_typed_func::<(i32, i32), i32>(&store, "obsidian_task")?;
        let (tx, jobs) = mpsc::sync_channel::<Request>(8);
        let (reply, rx) = mpsc::sync_channel(8);
        let fuel = main.ext.fuel;
        std::thread::Builder::new()
            .name("obsidian-wasm".into())
            .spawn(move || {
                while let Ok((actor, token, input)) = jobs.recv() {
                    store.data_mut().calls = 0;
                    let result = store
                        .set_fuel(fuel)
                        .and_then(|_| f.call(&mut store, (token, input)))
                        .ok();
                    if reply.send((actor, token, result)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| wasmi::Error::new(e.to_string()))?;
        Ok(Self { tx, rx })
    }
    pub fn poll(&mut self) -> Option<(i32, i32, Option<i32>)> {
        self.rx.try_recv().ok()
    }
}

fn copy(c: &mut Caller<'_, Host>, ptr: i32, cap: i32, text: Option<String>) -> i32 {
    let Some(text) = text.filter(|s| ptr >= 0 && cap >= 0 && s.len() <= cap as usize) else {
        return -1;
    };
    let Some(mem) = c.get_export("memory").and_then(|m| m.into_memory()) else {
        return -1;
    };
    if mem.write(c, ptr as usize, text.as_bytes()).is_err() {
        return -1;
    }
    text.len() as i32
}

pub(super) fn install(l: &mut Linker<Host>) -> Result<(), wasmi::Error> {
    l.func_wrap(
        "obsidian",
        "priority",
        |mut c: Caller<'_, Host>, kind: i32, rank: i32| {
            let h = c.data_mut();
            if h.running
                || !h.budget()
                || !(1..=23).contains(&kind)
                || !(-100..=100).contains(&rank)
            {
                return 0;
            }
            h.ext.priority[kind as usize] = rank;
            1
        },
    )?;
    l.func_wrap("obsidian", "cancelled", |c: Caller<'_, Host>| {
        i32::from(c.data().ext.cancelled)
    })?;
    l.func_wrap(
        "obsidian",
        "suggest",
        |mut c: Caller<'_, Host>, token: i32, ptr: i32, len: i32| {
            let Some(path) = string(&mut c, ptr, len, 96) else {
                return 0;
            };
            let h = c.data_mut();
            if h.running
                || h.ext.suggestions.len() >= 24
                || !h.commands.values().any(|&(t, _)| t == token)
                || path.split(' ').count() > 4
                || !path.split(' ').all(valid_key)
            {
                return 0;
            }
            i32::from(h.ext.suggestions.insert((token, path)))
        },
    )?;
    l.func_wrap(
        "obsidian",
        "task",
        |mut c: Caller<'_, Host>, token: i32, input: i32| {
            let h = c.data_mut();
            if h.actor <= 0 || !h.budget() {
                return 0;
            }
            i32::from(
                h.ext
                    .worker
                    .as_ref()
                    .is_some_and(|w| w.tx.try_send((h.actor, token, input)).is_ok()),
            )
        },
    )?;
    l.func_wrap(
        "obsidian",
        "entity_name",
        |mut c: Caller<'_, Host>, id: i32, ptr: i32, cap: i32| {
            if !c.data_mut().budget() {
                return -1;
            }
            let name = c.data().entity(id).map(|e| e.name.clone());
            copy(&mut c, ptr, cap, name)
        },
    )?;
    l.func_wrap(
        "obsidian",
        "entity",
        |mut c: Caller<'_, Host>, id: i32, key: i32| {
            if !c.data_mut().budget() {
                return i32::MIN;
            }
            let Some(e) = c.data().entity(id) else {
                return i32::MIN;
            };
            match key {
                0..=2 => (e.pos[key as usize] * 100.).round() as i32,
                3 | 4 => (e.angles[(key - 3) as usize] * 100.).round() as i32,
                5 => (e.hp * 100.).round() as i32,
                6 => e.flags,
                _ => i32::MIN,
            }
        },
    )?;
    l.func_wrap("obsidian", "world", |c: Caller<'_, Host>, key: i32| {
        let Some(e) = c.data().entity(0) else {
            return -1;
        };
        match key {
            0 => e.radius as i32,
            1 => i32::from(e.void),
            _ => -1,
        }
    })?;
    l.func_wrap(
        "obsidian",
        "replay_id",
        |mut c: Caller<'_, Host>, ptr: i32, cap: i32| {
            if !c.data_mut().budget() {
                return -1;
            }
            let text = c.data().entity(0).and_then(|e| e.replay.clone());
            copy(&mut c, ptr, cap, text)
        },
    )?;
    for (name, kind) in [
        ("scoreboard", 4),
        ("menu", 6),
        ("npc", 9),
        ("tablist", 10),
        ("hologram", 11),
        ("particles", 12),
    ] {
        l.func_wrap(
            "obsidian",
            name,
            move |mut c: Caller<'_, Host>, token: i32, ptr: i32, len: i32| {
                let text = if len == 0 && matches!(kind, 4 | 9..=11) && c.data_mut().budget() {
                    String::new()
                } else if let Some(text) = string(&mut c, ptr, len, 160) {
                    text
                } else {
                    return 0;
                };
                c.data_mut().enqueue(kind, token, text)
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_menu_worker_and_private_callbacks() {
        let stage = Plugin::new(
            "stage".into(),
            include_bytes!("../../plugins/stage.wat.example"),
        )
        .unwrap();
        let mut p = Plugins(vec![stage]);
        assert_eq!(p.commands(false), ["stage", "stage open"]);
        p.sync_viewers(std::iter::once((
            9,
            "lobby",
            false,
            false,
            Entity::default(),
        )));
        assert!(p.command(9, false, "stage open"));
        let ui = p.drain_ui();
        assert_eq!(
            (ui[0].kind, ui[0].token, ui[0].text.as_str()),
            (6, 101, "Stage|stone=Calculate")
        );
        p.event(17, 9, 101, 0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            p.event(5, 0, 0, 0);
            if let Some(result) = p.drain_ui().pop() {
                assert_eq!(
                    (result.actor, result.kind, result.text.as_str()),
                    (9, 2, "21 x 2 = 42")
                );
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no task result");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    #[test]
    fn priority_observes_veto_and_replay_passes_id() {
        let monitor=Plugin::new("observer".into(),br#"(module
          (import "obsidian" "cancelled" (func $cancelled (result i32)))
          (import "obsidian" "args" (func $args (param i32 i32) (result i32)))
          (import "obsidian" "ui" (func $ui (param i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "obsidian_event") (param i32 i32 i32 i32) (result i32)
            (if (i32.eq (local.get 0) (i32.const 3))
              (then (if (i32.eqz (call $cancelled)) (then unreachable))))
            (if (i32.eq (local.get 0) (i32.const 23))
              (then (drop (call $ui (i32.const 2) (i32.const 0) (call $args (i32.const 0) (i32.const 16))))))
            i32.const 0))"#).unwrap();
        let veto = Plugin::new(
            "guard".into(),
            br#"(module
          (import "obsidian" "priority" (func $prio (param i32 i32) (result i32)))
          (func $start (drop (call $prio (i32.const 3) (i32.const 10))))
          (start $start)
          (func (export "obsidian_event") (param i32 i32 i32 i32) (result i32) i32.const 1))"#,
        )
        .unwrap();
        let mut p = Plugins(vec![monitor, veto]);
        assert_eq!(p.event(3, 1, 2, 100), 1);
        assert_eq!(p.names().len(), 2);
        p.replay(1, "1234567890abcdef");
        assert_eq!(p.drain_ui()[0].text, "1234567890abcdef");
    }

    #[test]
    fn snapshot_is_scoped_and_explicit_denial_wins() {
        let mut h = Host {
            actor: 1,
            ..Default::default()
        };
        h.ext.id = "stage".into();
        let viewers = Arc::get_mut(&mut h.viewers).unwrap();
        for (id, world, hidden) in [
            (1, "hub", false),
            (2, "hub", false),
            (3, "hub", true),
            (4, "away", false),
        ] {
            viewers.insert(
                id,
                Viewer {
                    world: world.into(),
                    entity: Entity {
                        hidden,
                        grants: vec!["plugin.stage.use".into()],
                        ..Default::default()
                    },
                    ..Default::default()
                },
            );
        }
        assert!(h.entity(0).is_some() && h.entity(2).is_some());
        assert!(h.entity(3).is_none() && h.entity(4).is_none());
        assert!(h.permitted("use"));
        h.config.insert("perm_use".into(), 0);
        assert!(!h.permitted("use"));
    }
    #[test]
    fn dependency_order_and_resource_validation() {
        let make = |name: &str, cfg: &str| {
            let (_, ext) = Extension::parse(Path::new(name), cfg).unwrap();
            Plugin::instantiate(name.into(),br#"(module (func (export "obsidian_event") (param i32 i32 i32 i32) (result i32) i32.const 0))"#,Host{ext,..Default::default()}).unwrap()
        };
        let mut p = Plugins(vec![
            make("addon.wat", "requires=['base']"),
            make("base.wat", ""),
        ]);
        p.resolve().unwrap();
        assert_eq!(p.names(), ["base.wat", "addon.wat"]);
        let mut cycle = Plugins(vec![
            make("a", "requires=['b']"),
            make("b", "requires=['a']"),
        ]);
        assert!(cycle.resolve().is_err());
        assert!(Extension::parse(Path::new("demo"), "memory_kib=4096").is_err());
    }
}
