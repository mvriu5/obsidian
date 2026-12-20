use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Access {
    enabled: bool,
    whitelist: BTreeSet<String>,
    banned: BTreeSet<String>,
}
fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}
impl Access {
    pub(super) fn load() -> Result<Self, String> {
        let mut a: Self = match fs::read_to_string("access.toml") {
            Ok(s) => toml::from_str(&s).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.to_string()),
        };
        for set in [&mut a.whitelist, &mut a.banned] {
            if !set.iter().all(|n| valid_player(n)) {
                return Err("Invalid access list entry".into());
            }
            *set = set.iter().map(|n| n.to_ascii_lowercase()).collect();
        }
        Ok(a)
    }
    pub(super) fn allowed(&self, name: &str) -> bool {
        let key = name.to_ascii_lowercase();
        !self.banned.contains(&key) && (!self.enabled || self.whitelist.contains(&key))
    }
    pub(super) fn change(&mut self, cmd: &[&str]) -> Result<(), String> {
        let mut a = self.clone();
        match cmd {
            ["whitelist", mode @ ("on" | "off")] => a.enabled = *mode == "on",
            ["whitelist", op @ ("add" | "remove"), name] if valid_player(name) => {
                let key = name.to_ascii_lowercase();
                if *op == "add" {
                    a.whitelist.insert(key);
                } else {
                    a.whitelist.remove(&key);
                }
            }
            [op @ ("ban" | "unban"), name] if valid_player(name) => {
                let key = name.to_ascii_lowercase();
                if *op == "ban" {
                    a.banned.insert(key);
                } else {
                    a.banned.remove(&key);
                }
            }
            _ => return Err("whitelist on|off|add NAME|remove NAME, ban NAME, unban NAME".into()),
        }
        atomic(
            Path::new("access.toml"),
            toml::to_string(&a).map_err(|e| e.to_string())?.as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        *self = a;
        Ok(())
    }
}
fn valid_player(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Separate unverified identities from the online/proxy account namespace.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    uuid: [u8; 16],
    xp: i32,
    hp: f32,
    food: i32,
    saturation: f32,
    exhaustion: f32,
    inventory: crate::inventory::SavedInventory,
}
const MAX_PROFILE: usize = 512 * 1024;
type Profiles = Vec<(PathBuf, Vec<u8>)>;

fn player_path(uuid: [u8; 16], name: &str, verified: bool) -> PathBuf {
    let id = u128::from_be_bytes(uuid);
    let file = if verified {
        format!("{id:032x}.json")
    } else {
        format!("local-{id:032x}-{}.json", name.to_ascii_lowercase())
    };
    Path::new("worlds/players").join(file)
}
fn verified(cfg: &Settings) -> bool {
    cfg.network.online_mode || std::env::var_os("OBSIDIAN_VELOCITY_SECRET").is_some()
}
pub(super) fn load_player(a: &mut Player, cfg: &Settings) -> Result<bool, String> {
    let path = player_path(a.uuid, &a.name, verified(cfg));
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_PROFILE as u64 {
        return Err("Player file too large".into());
    }
    let s: Profile =
        serde_json::from_reader(io::BufReader::new(file)).map_err(|e| e.to_string())?;
    if s.version != 1
        || s.uuid != a.uuid
        || !(0..=10_000_000).contains(&s.xp)
        || !(s.hp > 0. && s.hp <= 20.)
        || !(0..=20).contains(&s.food)
        || !(0.0..=20.).contains(&s.saturation)
        || !(0.0..=40.).contains(&s.exhaustion)
    {
        return Err("Invalid player data".into());
    }
    a.inventory = Inventory::restore(s.inventory)?;
    a.xp = s.xp;
    a.hp = s.hp;
    a.items.food = s.food;
    a.items.saturation = s.saturation;
    a.items.exhaustion = s.exhaustion;
    Ok(true)
}
fn profiles(players: &[Player], cfg: &Settings) -> Result<Profiles, String> {
    let online = verified(cfg);
    players
        .iter()
        .map(|a| {
            let dead = a.dead || a.hp <= 0.;
            let s = Profile {
                version: 1,
                uuid: a.uuid,
                xp: if dead { 0 } else { a.xp },
                hp: if dead { 20. } else { a.hp },
                food: if dead { 20 } else { a.items.food },
                saturation: if dead { 5. } else { a.items.saturation },
                exhaustion: if dead {
                    0.
                } else {
                    a.items.exhaustion.min(40.)
                },
                inventory: a.inventory.snapshot()?,
            };
            let data = serde_json::to_vec(&s).map_err(|e| e.to_string())?;
            if data.len() > MAX_PROFILE {
                return Err("Player snapshot too large".into());
            }
            Ok((player_path(a.uuid, &a.name, online), data))
        })
        .collect()
}
fn store_profiles(batch: Profiles) -> Result<(), String> {
    let mut errors = Vec::new();
    for (path, data) in batch {
        if let Err(e) = atomic(&path, &data) {
            errors.push(format!("{}: {e}", path.display()))
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(", "))
    }
}
impl Runtime {
    pub(super) fn save_leaving(&mut self, a: &Player) -> Result<(), String> {
        // Never allow an older periodic snapshot to finish after a disconnect.
        if let Err(e) = self.writer.wait() {
            eprintln!("Previous save failed: {e}")
        }
        store_profiles(profiles(std::slice::from_ref(a), &self.cfg)?)
    }
}
#[test]
fn separate_player_namespaces() {
    let id = [1; 16];
    assert_ne!(
        player_path(id, "Alex", true),
        player_path(id, "Alex", false)
    );
    assert_ne!(
        player_path(id, "Alex", false),
        player_path(id, "Steve", false)
    );
    assert_eq!(
        player_path(id, "Alex", true),
        player_path(id, "Steve", true)
    );
}

type Cells = Vec<([i32; 3], i32)>;
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    #[serde(default)]
    void: BTreeSet<String>,
    blocks: BTreeMap<String, Cells>,
    spawns: BTreeMap<String, [f64; 3]>,
    borders: BTreeMap<String, f64>,
}
const FILE: &str = "worlds/obsidian.json";
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > 128 * 1024 * 1024 {
        return Err("File too large".into());
    }
    serde_json::from_reader(io::BufReader::new(
        fs::File::open(path).map_err(|e| e.to_string())?,
    ))
    .map_err(|e| e.to_string())
}
impl Runtime {
    pub(super) fn restore(&mut self) -> Result<(), String> {
        fs::create_dir_all("worlds/players").map_err(|e| e.to_string())?;
        let path = Path::new(FILE);
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(());
        }
        let saved: Save = read(path)?;
        for (name, radius) in saved.borders {
            if !self.worlds.contains(&name) && !self.worlds.create(&name) {
                return Err("Invalid saved world".into());
            }
            if !self.cfg.instances.contains_key(&name) && !self.worlds.set_border(&name, radius) {
                return Err("Invalid saved border".into());
            }
        }
        for name in saved.void {
            if !self.cfg.instances.contains_key(&name) && self.worlds.set_void(&name, true) {
                self.blocks.set_void(&name, true)
            }
        }
        for (name, cells) in saved.blocks {
            if self.worlds.contains(&name) {
                self.blocks.restore(&name, &cells)?;
            }
        }
        self.spawns = saved
            .spawns
            .into_iter()
            .filter(|(w, p)| self.worlds.inside(w, *p))
            .collect();
        Ok(())
    }
    fn snapshot(&self) -> Save {
        let mut save = Save {
            spawns: self.spawns.clone(),
            ..Default::default()
        };
        for w in self.worlds.names() {
            save.blocks.insert(w.into(), self.blocks.snapshot(w));
            if !self.cfg.instances.contains_key(w) {
                save.borders.insert(w.into(), self.worlds.radius(w));
                if self.worlds.is_void(w) {
                    save.void.insert(w.into());
                }
            }
        }
        save
    }
    pub(super) fn persist(&mut self, players: &[Player]) -> Result<(), String> {
        let plugins = self.plugins.flush().map_err(|e| e.to_string());
        if let Err(e) = self.writer.wait() {
            eprintln!("Previous save failed: {e}")
        };
        let accounts = profiles(players, &self.cfg).and_then(store_profiles);
        store(&self.snapshot())?;
        accounts.and(plugins)
    }
    pub(super) fn autosave(&mut self, players: &[Player]) {
        if self.writer.0.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        if let Err(e) = self.writer.wait() {
            eprintln!("Autosave: {e}")
        }
        let save = self.snapshot();
        let accounts = profiles(players, &self.cfg);
        self.writer.0 = Some(std::thread::spawn(move || {
            store(&save).and(accounts.and_then(store_profiles))
        }));
    }
    pub(super) fn spawn_point(&self, w: &str, default: [f64; 3]) -> [f64; 3] {
        let mut p = self.spawns.get(w).copied().unwrap_or(default);
        if !self.worlds.inside(w, p) {
            p = [0.5, 64., 0.5]
        }
        while self.blocks.collides(w, p) && p[1] < 320. {
            p[1] = (p[1] + 1.).floor()
        }
        p
    }
}
fn store(save: &Save) -> Result<(), String> {
    let bytes = serde_json::to_vec(save).map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("Snapshot exceeds 128 MiB".into());
    }
    atomic(Path::new(FILE), &bytes).map_err(|e| e.to_string())
}
#[derive(Default)]
pub(super) struct Writer(Option<std::thread::JoinHandle<Result<(), String>>>);
impl Writer {
    fn wait(&mut self) -> Result<(), String> {
        if let Some(t) = self.0.take() {
            t.join().map_err(|_| "Save thread failed".to_string())??
        }
        Ok(())
    }
}
fn template(name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || name.len() > 48
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid template name".into());
    }
    Ok(PathBuf::from(format!("worlds/template-{name}.json")))
}
pub(super) fn manage(
    args: &[&str],
    players: &mut [Player],
    rt: &mut Runtime,
) -> Result<String, String> {
    match args {
        ["save"] => {
            rt.persist(players)?;
            return Ok("Saved worlds and plugins, player profiles".into());
        }
        ["ban" | "unban" | "whitelist", ..] => {
            rt.access.change(args)?;
            for p in players.iter_mut().filter(|p| !rt.access.allowed(&p.name)) {
                p.emit(message(33, "Access revoked"));
                p.closed = true
            }
            return Ok("Access updated".into());
        }
        ["spawn", world, x, y, z] if rt.worlds.contains(world) => {
            let parse = |v: &str| {
                v.parse::<f64>()
                    .map_err(|_| "Invalid coordinate".to_owned())
            };
            let p = [parse(x)?, parse(y)?, parse(z)?];
            if !rt.worlds.inside(world, p) || rt.blocks.collides(world, p) {
                return Err("Invalid spawn".into());
            }
            rt.spawns.insert(world.to_string(), p);
            for a in players.iter_mut().filter(|a| a.world == *world) {
                a.home = p
            }
            return Ok("Spawn set".into());
        }
        ["template", world, name] if rt.worlds.contains(world) => {
            let path = template(name)?;
            let cells = rt.blocks.snapshot(world);
            atomic(
                &path,
                &serde_json::to_vec(&cells).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            return Ok("Template saved".into());
        }
        _ => (),
    }
    let Some(&world) = args.get(1) else {
        return Err("Specify world".into());
    };
    if !rt.worlds.contains(world) {
        return Err("Unknown world".into());
    }
    let cells: Cells = match args {
        ["reset", _, name] => read(&template(name)?)?,
        ["import" | "export", _, x, z] => {
            let rx = x.parse::<i32>().map_err(|_| "Bad region X")?;
            let rz = z.parse::<i32>().map_err(|_| "Bad region Z")?;
            if rx.unsigned_abs() > 58593 || rz.unsigned_abs() > 58593 {
                return Err("Region outside world".into());
            }
            let path = PathBuf::from(format!("worlds/r.{rx}.{rz}.mca"));
            if args[0] == "export" {
                crate::anvil::write_region(&path, rx, rz, &rt.blocks.snapshot(world))
                    .map_err(|e| e.to_string())?;
                return Ok("Region exported".into());
            }
            let mut cells = rt.blocks.snapshot(world);
            cells.retain(|([x, _, z], _)| x.div_euclid(512) != rx || z.div_euclid(512) != rz);
            cells.extend(crate::anvil::read_region(&path).map_err(|e| e.to_string())?);
            cells
        }
        _ => return Err("reset WORLD TEMPLATE | import/export WORLD RX RZ".into()),
    };
    if players.iter().any(|a| a.world == world) {
        return Err("Move players out first".into());
    }
    let mut check = Blocks::default();
    check.restore(world, &cells)?;
    let backup = template("before-reset")?;
    atomic(
        &backup,
        &serde_json::to_vec(&rt.blocks.snapshot(world)).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    rt.blocks.restore(world, &cells)?;
    rt.projectiles.remove_world(world);
    Ok(format!("World updated: {} blocks", cells.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deny_overrides_allow() {
        let mut a = Access {
            enabled: true,
            ..Default::default()
        };
        a.whitelist.insert("alex".into());
        assert!(a.allowed("Alex"));
        a.banned.insert("alex".into());
        assert!(!a.allowed("Alex"));
        assert!(!a.allowed("Steve"));
    }
    #[test]
    fn safe_names() {
        assert!(template("../foo").is_err());
        assert!(template("duel-2").is_ok());
    }
}
