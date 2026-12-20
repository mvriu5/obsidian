//! Obsidian event ABI. The only imports are the bounded "obsidian" functions
//! below. The host chooses each module's config and persistence paths.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use wasmi::{
    Caller, Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc,
};

const MAX_PLUGINS: usize = 16;
const MAX_BYTES: u64 = 512 * 1024;
const FUEL: u64 = 50_000;

pub struct Ui {
    pub actor: i32,
    pub kind: i32,
    pub text: String,
}

type Values = BTreeMap<String, i32>;
fn valid_key(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn read_small(path: &Path) -> io::Result<String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
        Ok(m) if !m.is_file() || m.len() > 8192 => {
            return Err(io::Error::other("expected regular file <=8 KiB"));
        }
        _ => (),
    }
    let mut s = String::new();
    fs::File::open(path)?.take(8193).read_to_string(&mut s)?;
    if s.len() > 8192 || s.trim().is_empty() {
        return Err(io::Error::other("empty or oversized plugin file"));
    }
    Ok(s)
}

#[derive(Default)]
struct Host {
    limits: StoreLimits,
    config: Values,
    data: Values,
    save: Option<PathBuf>,
    dirty: bool,
    commands: BTreeMap<String, (i32, bool)>,
    running: bool,
    practice_event: bool,
    actor: i32,
    admin: bool,
    args: String,
    ui: Vec<Ui>,
    timers: Vec<(u32, i32, i32)>,
    calls: u8,
    ticks: u32,
}

impl Host {
    fn for_path(path: &Path) -> io::Result<Self> {
        let next = |suffix: &str| {
            path.with_file_name(format!(
                "{}{suffix}",
                path.file_name().unwrap().to_string_lossy()
            ))
        };
        let save = next(".data.json");
        let cfg = read_small(&next(".toml"))?;
        let data = read_small(&save)?;
        let config: Values = toml::from_str(&cfg).map_err(io::Error::other)?;
        let data: Values = if data.is_empty() {
            Values::new()
        } else {
            serde_json::from_str(&data)?
        };
        for map in [&config, &data] {
            if map.len() > 64 || !map.keys().all(|s| valid_key(s)) {
                return Err(io::Error::other("invalid plugin keys"));
            }
        }
        Ok(Self {
            config,
            data,
            save: Some(save),
            ..Self::default()
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        let Some(path) = &self.save else {
            return Ok(());
        };
        if !self.dirty {
            return Ok(());
        }
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        let mut f = fs::File::create_new(&temp)?;
        let result = (|| -> io::Result<()> {
            serde_json::to_writer(&mut f, &self.data)?;
            f.flush()?;
            drop(f);
            fs::rename(&temp, path)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        self.dirty = false;
        Ok(())
    }
    fn budget(&mut self) -> bool {
        self.calls = self.calls.saturating_add(1);
        self.calls <= 32
    }
}

fn string(c: &mut Caller<'_, Host>, offset: i32, len: i32, max: usize) -> Option<String> {
    if !c.data_mut().budget() || offset < 0 || !(1..=max).contains(&(len as usize)) {
        return None;
    }
    let mem = c.get_export("memory")?.into_memory()?;
    let mut buf = vec![0; len as usize];
    mem.read(&*c, offset as usize, &mut buf).ok()?;
    String::from_utf8(buf).ok()
}

fn linker(engine: &Engine) -> Result<Linker<Host>, wasmi::Error> {
    let mut l = Linker::new(engine);
    l.func_wrap(
        "obsidian",
        "register",
        |mut c: Caller<'_, Host>, ptr: i32, len: i32, token: i32, admin: i32| -> i32 {
            let Some(name) = string(&mut c, ptr, len, 32) else {
                return 0;
            };
            let h = c.data_mut();
            if h.running
                || !valid_key(&name)
                || matches!(
                    name.as_str(),
                    "obsidian"
                        | "stats"
                        | "help"
                        | "ping"
                        | "reload"
                        | "combat"
                        | "hitbox"
                        | "bot"
                        | "kit"
                        | "enchant"
                        | "give"
                        | "plugins"
                        | "world"
                        | "stop"
                        | "debug"
                )
                || h.commands.len() >= 8
                || h.commands.contains_key(&name)
            {
                return 0;
            }
            h.commands.insert(name, (token, admin != 0));
            1
        },
    )?;
    l.func_wrap("obsidian", "is_admin", |c: Caller<'_, Host>| {
        i32::from(c.data().admin)
    })?;
    // Display labels are read-only metadata, independent of a player's session.
    l.func_wrap(
        "obsidian",
        "practice_name",
        |mut c: Caller<'_, Host>, category: i32, index: i32, ptr: i32, cap: i32| -> i32 {
            if !c.data_mut().budget() || ptr < 0 || cap < 0 {
                return -1;
            }
            let name = match category {
                0 => obsidian_practice::MAPS.get(index as usize).copied(),
                1 => obsidian_practice::Kit::ALL
                    .get(index as usize)
                    .map(|kit| kit.name()),
                _ => None,
            };
            let Some(name) = name.filter(|s| s.len() <= cap as usize) else {
                return -1;
            };
            let Some(memory) = c.get_export("memory").and_then(|e| e.into_memory()) else {
                return -1;
            };
            if memory.write(&mut c, ptr as usize, name.as_bytes()).is_err() {
                return -1;
            }
            name.len() as i32
        },
    )?;
    l.func_wrap(
        "obsidian",
        "args",
        |mut c: Caller<'_, Host>, ptr: i32, cap: i32| -> i32 {
            if !c.data_mut().budget() || ptr < 0 || (cap as usize) < c.data().args.len() || cap < 0
            {
                return -1;
            }
            let Some(m) = c.get_export("memory").and_then(|e| e.into_memory()) else {
                return -1;
            };
            let s = c.data().args.clone();
            if m.write(&mut c, ptr as usize, s.as_bytes()).is_err() {
                return -1;
            }
            s.len() as i32
        },
    )?;
    l.func_wrap(
        "obsidian",
        "ui",
        |mut c: Caller<'_, Host>, kind: i32, ptr: i32, len: i32| -> i32 {
            let text = if kind == 9 && len == 0 {
                if !c.data_mut().budget() {
                    return 0;
                }
                String::new()
            } else {
                let Some(text) = string(&mut c, ptr, len, 160) else {
                    return 0;
                };
                text
            };
            let h = c.data_mut();
            if h.actor <= 0
                || h.ui.len() >= 16
                || !(1..=9).contains(&kind)
                || (h.practice_event && kind > 5)
                || text.chars().any(|ch| ch.is_control() && ch != '\n')
            {
                return 0;
            }
            h.ui.push(Ui {
                actor: h.actor,
                kind,
                text,
            });
            1
        },
    )?;
    l.func_wrap(
        "obsidian",
        "after",
        |mut c: Caller<'_, Host>, delay: i32, token: i32| -> i32 {
            let h = c.data_mut();
            if !h.budget() || !(1..=72_000).contains(&delay) || h.timers.len() >= 32 {
                return 0;
            }
            h.timers.push((delay as u32, h.actor, token));
            1
        },
    )?;
    for (name, config) in [("config", true), ("get", false)] {
        l.func_wrap(
            "obsidian",
            name,
            move |mut c: Caller<'_, Host>, ptr: i32, len: i32, fallback: i32| -> i32 {
                let Some(key) = string(&mut c, ptr, len, 32) else {
                    return fallback;
                };
                let map = if config {
                    &c.data().config
                } else {
                    &c.data().data
                };
                *map.get(&key).unwrap_or(&fallback)
            },
        )?;
    }
    l.func_wrap(
        "obsidian",
        "put",
        |mut c: Caller<'_, Host>, ptr: i32, len: i32, value: i32| -> i32 {
            let Some(key) = string(&mut c, ptr, len, 32) else {
                return 0;
            };
            let h = c.data_mut();
            if !valid_key(&key) || (h.data.len() >= 64 && !h.data.contains_key(&key)) {
                return 0;
            }
            h.dirty |= h.data.insert(key, value) != Some(value);
            1
        },
    )?;
    Ok(l)
}

struct Plugin {
    name: String,
    store: Store<Host>,
    function: TypedFunc<(i32, i32, i32, i32), i32>,
}

impl Plugin {
    #[cfg(test)]
    fn new(name: String, data: &[u8]) -> Result<Self, wasmi::Error> {
        Self::instantiate(name, data, Host::default())
    }
    fn instantiate(name: String, data: &[u8], mut host: Host) -> Result<Self, wasmi::Error> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, data)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(2 * 1024 * 1024)
            .table_elements(1024)
            .instances(1)
            .memories(1)
            .tables(1)
            .trap_on_grow_failure(true)
            .build();
        host.limits = limits;
        let mut store = Store::new(&engine, host);
        store.limiter(|h| &mut h.limits);
        store.set_fuel(FUEL)?;
        let instance = linker(&engine)?
            .instantiate(&mut store, &module)?
            .start(&mut store)?;
        let function = instance.get_typed_func(&store, "obsidian_event")?;
        store.data_mut().running = true;
        Ok(Self {
            name,
            store,
            function,
        })
    }

    fn call(&mut self, args: (i32, i32, i32, i32)) -> Result<i32, wasmi::Error> {
        let h = self.store.data_mut();
        h.actor = args.1;
        h.practice_event = matches!(args.0, 18..=20);
        h.admin = args.0 == 10 && args.3 != 0;
        h.calls = 0;
        if !matches!(args.0, 10 | 14) {
            h.args.clear()
        }
        self.store.set_fuel(FUEL)?;
        self.function.call(&mut self.store, args)
    }
    fn dispatch(&mut self, args: (i32, i32, i32, i32)) -> Result<i32, wasmi::Error> {
        if args.0 == 5 {
            let h = self.store.data_mut();
            h.ticks += 1;
            if h.ticks == 100 {
                h.ticks = 0;
                if let Err(e) = h.flush() {
                    eprintln!("Plugin data {}: {e}", self.name)
                }
            }
            let mut due = Vec::new();
            self.store
                .data_mut()
                .timers
                .retain_mut(|(ticks, actor, token)| {
                    *ticks = ticks.saturating_sub(1);
                    if *ticks == 0 && due.len() < 4 {
                        due.push((*actor, *token));
                        false
                    } else {
                        true
                    }
                });
            for (actor, token) in due {
                self.call((11, actor, token, 0))?;
            }
        }
        let result = self.call(args)?;
        if args.0 == 2 {
            self.store.data_mut().timers.retain(|t| t.1 != args.1)
        }
        Ok(result)
    }
}

#[derive(Default)]
pub struct Plugins(Vec<Plugin>);

impl Plugins {
    pub fn load() -> Result<Self, String> {
        Self::from_dir(Path::new("plugins")).map_err(|e| format!("plugins: {e}"))
    }

    fn from_dir(dir: &Path) -> io::Result<Self> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_file()
                && matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("wat" | "wasm")
                )
            {
                if paths.len() == MAX_PLUGINS {
                    return Err(io::Error::other("maximum 16 plugins"));
                }
                paths.push(path);
            }
        }
        paths.sort();
        let mut plugins = Self::default();
        let mut commands = BTreeSet::new();
        for path in paths {
            let mut data = Vec::new();
            fs::File::open(&path)?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > MAX_BYTES {
                return Err(io::Error::other(format!(
                    "{} exceeds 512 KiB",
                    path.display()
                )));
            }
            let host = Host::for_path(&path)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
            let plugin = Plugin::instantiate(path.display().to_string(), &data, host)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
            for cmd in plugin.store.data().commands.keys() {
                if !commands.insert(cmd.clone()) {
                    return Err(io::Error::other(format!("duplicate command {cmd}")));
                }
            }
            plugins.0.push(plugin);
        }
        Ok(plugins)
    }

    pub fn names(&self) -> Vec<String> {
        self.0
            .iter()
            .map(|p| {
                Path::new(&p.name)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }
    pub fn chat(&mut self, actor: i32, text: &str) -> bool {
        if text.len() > 1024 {
            return true;
        }
        for p in &mut self.0 {
            p.store.data_mut().args = text.to_owned()
        }
        let veto = self.event(14, actor, 0, text.len() as i32) & 1 != 0;
        for p in &mut self.0 {
            p.store.data_mut().args.clear()
        }
        veto
    }
    pub fn commands(&self, admin: bool) -> Vec<String> {
        self.0
            .iter()
            .flat_map(|p| p.store.data().commands.iter())
            .filter(|(_, (_, restricted))| admin || !*restricted)
            .map(|(name, _)| name.clone())
            .collect()
    }
    pub fn command(&mut self, actor: i32, admin: bool, input: &str) -> bool {
        let (cmd, args) = input
            .trim()
            .split_once(char::is_whitespace)
            .unwrap_or((input.trim(), ""));
        let mut handled = false;
        self.0.retain_mut(|p| {
            let Some(&(token, restricted)) = p.store.data().commands.get(cmd) else {
                return true;
            };
            if (restricted && !admin) || args.len() > 256 {
                return true;
            }
            handled = true;
            p.store.data_mut().args = args.to_owned();
            if let Err(e) = p.call((10, actor, token, i32::from(admin))) {
                eprintln!("Disabled {}: {e}", p.name);
                return false;
            }
            true
        });
        handled
    }
    pub fn drain_ui(&mut self) -> Vec<Ui> {
        let mut ui = Vec::new();
        for p in &mut self.0 {
            ui.append(&mut p.store.data_mut().ui)
        }
        ui
    }
    pub fn flush(&mut self) -> io::Result<()> {
        for p in &mut self.0 {
            p.store.data_mut().flush()?
        }
        Ok(())
    }
    /// Combine actions in sorted file
    /// order, filtering effects irrelevant to the event. Veto overrides actions.
    pub fn event(&mut self, kind: i32, actor: i32, target: i32, value: i32) -> i32 {
        let mask = match kind {
            1 => 1 | 2,
            2 => 16 | 32,
            3 | 6..=9 | 12 | 14 | 15 | 17 => 1,
            4 => 4 | 8,
            5 | 13 | 16 | 18..=20 => 0,
            _ => return 0,
        };
        let mut flags = 0;
        self.0
            .retain_mut(|p| match p.dispatch((kind, actor, target, value)) {
                Ok(result) => {
                    flags |= result & mask;
                    true
                }
                Err(e) => {
                    eprintln!("Disabled {}: {e}", p.name);
                    false
                }
            });
        if flags & 1 != 0 { 1 } else { flags }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(body: &str) -> Plugin {
        Plugin::new("test".into(),format!(r#"(module (func (export "obsidian_event") (param i32 i32 i32 i32) (result i32) {body}))"#).as_bytes()).unwrap()
    }

    #[test]
    fn practice_events_only_notify_the_actor() {
        let plugin=Plugin::new("practice".into(),br#"(module
            (import "obsidian" "practice_name" (func $name (param i32 i32 i32 i32) (result i32)))
            (import "obsidian" "ui" (func $ui (param i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "Win")
            (func (export "obsidian_event") (param $kind i32) (param $actor i32) (param $target i32) (param $value i32) (result i32)
                (if (call $ui (i32.const 7) (i32.const 0) (i32.const 3)) (then unreachable))
                (if (i32.eq (local.get $kind) (i32.const 18)) (then
                    (drop (call $ui (i32.const 2) (i32.const 16)
                        (call $name (i32.const 1) (local.get $value) (i32.const 16) (i32.const 32))))))
                (if (i32.eq (local.get $kind) (i32.const 19)) (then
                    (if (i32.and (i32.eq (local.get $target) (local.get $actor)) (local.get $value)) (then
                        (drop (call $ui (i32.const 3) (i32.const 0) (i32.const 3)))))))
                (if (i32.eq (local.get $kind) (i32.const 20)) (then
                    (drop (call $ui (i32.const 1) (i32.const 16)
                        (call $name (i32.const 0) (local.get $value) (i32.const 16) (i32.const 32))))))
                i32.const -1))"#).unwrap();
        let mut plugins = Plugins(vec![plugin]);
        assert_eq!(plugins.event(18, 42, 0, 1), 0);
        assert_eq!(plugins.event(19, 42, 42, 1), 0);
        assert_eq!(plugins.event(20, 77, 42, 0), 0);
        let ui = plugins.drain_ui();
        assert_eq!(
            ui.iter()
                .map(|e| (e.actor, e.kind, e.text.as_str()))
                .collect::<Vec<_>>(),
            [(42, 2, "nodebuff"), (42, 3, "Win"), (77, 1, "Citadel")]
        );
        plugins.event(20, 77, 42, -1);
        assert!(plugins.drain_ui().is_empty());
        assert_eq!(plugins.names().len(), 1);
    }

    #[test]
    fn commands_timers_and_data() {
        let plugin = Plugin::new(
            "welcome".into(),
            include_bytes!("../plugins/welcome.wat.example"),
        )
        .unwrap();
        let mut plugins = Plugins(vec![plugin]);
        assert_eq!(plugins.commands(false), ["welcome"]);
        assert_eq!(plugins.commands(true), ["staffdemo", "welcome"]);
        assert!(!plugins.command(1, false, "staffdemo"));
        assert!(plugins.command(1, true, "staffdemo"));
        assert_eq!(plugins.drain_ui()[0].kind, 3);
        assert!(plugins.command(2, false, "welcome Hello"));
        let ui = plugins.drain_ui();
        assert_eq!(ui[0].actor, 2);
        assert_eq!(ui[0].text, "Hello");
        assert_eq!(plugins.0[0].store.data().data["uses"], 1);
        plugins.event(1, 3, 0, 0);
        plugins.event(1, 4, 0, 0);
        plugins.event(2, 4, 0, 0);
        for i in 1..=20 {
            plugins.event(5, 0, 0, i);
        }
        let ui = plugins.drain_ui();
        assert_eq!(ui.len(), 1);
        assert_eq!(ui[0].actor, 3);
        assert_eq!(ui[0].kind, 2);
    }
    #[test]
    fn storage_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "obsidian-plugin-test-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("welcome.wat");
        fs::write(&path, include_bytes!("../plugins/welcome.wat.example")).unwrap();
        fs::write(dir.join("welcome.wat.toml"), "delay = 2").unwrap();
        let mut plugins = Plugins::from_dir(&dir).unwrap();
        plugins.command(1, false, "welcome");
        plugins.flush().unwrap();
        let mut reloaded = Plugins::from_dir(&dir).unwrap();
        assert_eq!(reloaded.0[0].store.data().data["uses"], 1);
        reloaded.event(1, 4, 0, 0);
        reloaded.event(5, 0, 0, 1);
        assert!(reloaded.drain_ui().is_empty());
        reloaded.event(5, 0, 0, 2);
        assert_eq!(reloaded.drain_ui().len(), 1);
        for f in ["welcome.wat", "welcome.wat.toml", "welcome.wat.data.json"] {
            fs::remove_file(dir.join(f)).unwrap()
        }
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn optional_duel() {
        let mut plugins = Plugins::default();
        assert_eq!(plugins.event(1, 1, 0, 0), 0);
        plugins.0.push(
            Plugin::new("duel".into(), include_bytes!("../plugins/duel.wat.example")).unwrap(),
        );
        assert_eq!(plugins.event(1, 1, 0, 0), 2);
        assert_eq!(plugins.event(1, 2, 0, 1), 2);
        assert_eq!(plugins.event(1, 3, 0, 2), 1);
        assert_eq!(plugins.event(3, 1, 2, 800), 0);
        assert_eq!(plugins.event(4, 1, 2, 0), 12);
        assert_eq!(plugins.event(2, 1, 0, 0), 48);
    }

    #[test]
    fn isolates_traps_and_runaway_code() {
        let mut plugins = Plugins(vec![
            module("unreachable"),
            module("(loop br 0) i32.const 0"),
            module("i32.const 2"),
        ]);
        assert_eq!(plugins.event(1, 1, 0, 0), 2);
        assert_eq!(plugins.0.len(), 1);
        plugins.0.push(module("i32.const 1"));
        assert_eq!(plugins.event(1, 1, 0, 0), 1);
        assert_eq!(plugins.event(4, 1, 0, 0), 0);
    }

    #[test]
    fn rejects_missing_abi_and_excess_memory() {
        assert!(Plugin::new("bad".into(), b"(module)").is_err());
        let data = br#"(module (memory 33) (func (export "obsidian_event") (param i32 i32 i32 i32) (result i32) i32.const 0))"#;
        assert!(Plugin::new("huge".into(), data).is_err());
    }
}
