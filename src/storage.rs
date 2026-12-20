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
pub(super) fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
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
    #[serde(default)]
    location: Option<Location>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    world: String,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
}

fn safe_location(worlds: &Worlds, blocks: &Blocks, world: &str, pos: [f64; 3]) -> bool {
    use crate::blocks::Medium;
    if !worlds.inside(world, pos) || blocks.collides(world, pos) {
        return false;
    }
    let [x, y, z] = pos;
    if !blocks.collides(world, [x, y - 1e-5, z]) {
        return false;
    }
    for bx in (x - 0.3).floor() as i32..=(x + 0.3).floor() as i32 {
        for by in y.floor() as i32..=(y + 1.8).floor() as i32 {
            for bz in (z - 0.3).floor() as i32..=(z + 0.3).floor() as i32 {
                if matches!(
                    blocks.medium(world, [bx, by, bz]),
                    Medium::Lava | Medium::Fire
                ) {
                    return false;
                }
            }
        }
    }
    true
}

impl Location {
    fn snapshot(a: &Player) -> Option<Self> {
        if a.dead
            || a.hp <= 0.
            || !a.pos.iter().all(|n| n.is_finite())
            || !a.yaw.is_finite()
            || !(-90.0..=90.0).contains(&a.pitch)
        {
            return None;
        }
        Some(Self {
            world: a.world.clone(),
            pos: a.pos,
            yaw: a.yaw,
            pitch: a.pitch,
        })
    }
    fn restore(self, a: &mut Player, worlds: &Worlds, blocks: &Blocks, home: [f64; 3]) {
        // A missing instance must never translate saved coordinates to a different world.
        if !safe_location(worlds, blocks, &self.world, home) {
            return;
        }
        a.world = self.world;
        a.home = home;
        a.ground = true;
        if self.yaw.is_finite()
            && (-90.0..=90.0).contains(&self.pitch)
            && safe_location(worlds, blocks, &a.world, self.pos)
        {
            a.pos = self.pos;
            a.yaw = self.yaw;
            a.pitch = self.pitch;
        } else {
            a.pos = home;
        }
    }
}

/// The respawn compass refers to home. Chunk streaming and the initial
/// teleport must instead refer to the restored position, even many chunks away.
pub(super) fn join_packets(a: &Player, max: usize, online: bool) -> Vec<Packet> {
    let [x, y, z] = a.home;
    let mut frames = join::packets(a.id, x, z, y, max, online);
    for (id, body) in &mut frames {
        match *id {
            0x61 => {
                body.clear();
                for v in [a.pos[0], a.pos[2]] {
                    var(body, (v.floor() as i32).div_euclid(16))
                }
            }
            0x4a => *body = join::correction(a.pos, a.ticket, a.yaw, a.pitch).1,
            _ => (),
        }
    }
    frames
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
pub(super) fn verified(cfg: &Settings) -> bool {
    cfg.network.online_mode || std::env::var_os("OBSIDIAN_VELOCITY_SECRET").is_some()
}
pub(super) fn managed(cfg: &Settings, world: &str) -> bool {
    reserved(cfg, world) || (cfg.lobby() && world == "lobby")
}
pub(super) fn reserved(cfg: &Settings, world: &str) -> bool {
    cfg.practice.enabled && crate::settings::PRACTICE_WORLDS.contains(&world)
}
pub(super) fn load_player(a: &mut Player, rt: &Runtime) -> Result<bool, String> {
    // Validate the default destination too, including old and deceased profiles.
    // A configured spawn may now hang over a void or intersect a changed block.
    if !safe_location(&rt.worlds, &rt.blocks, &a.world, a.home) {
        let fallback = [a.original_home, [8.5, 64., 8.5], [0.5, 64., 0.5]]
            .into_iter()
            .map(|[x, _, z]| {
                let mut y = 64.;
                while y < 320. && rt.blocks.collides(&a.world, [x, y, z]) {
                    y += 1.
                }
                [x, y, z]
            })
            .find(|&p| safe_location(&rt.worlds, &rt.blocks, &a.world, p))
            .ok_or("No safe spawn in default world")?;
        a.home = fallback;
        a.pos = fallback;
    }
    let path = player_path(a.uuid, &a.name, verified(&rt.cfg));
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
    if !matches!(s.version, 1 | 2)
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
    if !rt.cfg.lobby()
        && s.version == 2
        && let Some(location) = s.location
        && !reserved(&rt.cfg, &location.world)
    {
        let home = rt.spawn_point(&location.world, a.original_home);
        location.restore(a, &rt.worlds, &rt.blocks, home);
    }
    Ok(true)
}
fn profiles(players: &[Player], cfg: &Settings) -> Result<Profiles, String> {
    let online = verified(cfg);
    players
        .iter()
        .map(|a| {
            // Disconnect, shutdown and periodic saves all use the same pre-match profile.
            let a = a.before_match.as_deref().unwrap_or(a);
            if reserved(cfg, &a.world) {
                return Err("Missing original player state during Practice".into());
            }
            let dead = a.dead || a.hp <= 0.;
            let s = Profile {
                version: 2,
                location: Location::snapshot(a),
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
        recover(Path::new(".")).map_err(|e| e.to_string())?;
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
        if recover(Path::new(".")).map_err(|e| e.to_string())? {
            crate::console::log("SAVE", "Interrupted checkpoint completed");
        }
        self.containers = containers::Store::load().map_err(|e| e.to_string())?;
        let path = Path::new(FILE);
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(());
        }
        let saved: Save = read(path)?;
        // Never overwrite an existing operator-created world with a generated arena.
        if let Some(name) = saved
            .blocks
            .keys()
            .chain(saved.borders.keys())
            .chain(saved.spawns.keys())
            .chain(saved.void.iter())
            .find(|name| managed(&self.cfg, name))
        {
            return Err(format!(
                "Saved world {name} conflicts with Practice. Disable Practice before moving this world."
            ));
        }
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
            spawns: self
                .spawns
                .iter()
                .filter(|(w, _)| !managed(&self.cfg, w))
                .map(|(w, p)| (w.clone(), *p))
                .collect(),
            ..Default::default()
        };
        for w in self.worlds.names() {
            if managed(&self.cfg, w) {
                continue;
            }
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
    fn persistent_containers(&self) -> containers::Store {
        let mut store = self.containers.clone();
        if self.cfg.practice.enabled {
            if self.cfg.lobby() {
                store.remove("lobby");
            }
            for name in crate::settings::PRACTICE_WORLDS {
                store.remove(name);
            }
        }
        store
    }
    pub(super) fn restore_empty_worlds(&mut self, players: &[Player], initial: bool) {
        if !initial && !self.cfg.worlds.values().any(|r| r.auto_restore) {
            return;
        }
        let mut occupied = std::collections::BTreeSet::new();
        for p in players {
            for a in std::iter::once(p).chain(p.before_match.as_deref()) {
                if self.cfg.world_rules(&a.world).auto_restore {
                    occupied.insert(a.world.clone());
                }
            }
        }
        let previous = std::mem::replace(&mut self.occupied, occupied);
        let candidates = if initial {
            self.worlds.names().map(str::to_owned).collect()
        } else {
            previous
        };
        for name in candidates {
            if !self.worlds.contains(&name)
                || managed(&self.cfg, &name)
                || self.occupied.contains(&name)
                || !self.cfg.world_rules(&name).auto_restore
            {
                continue;
            }
            let result = template(&name)
                .and_then(|path| read::<Cells>(&path))
                .and_then(|cells| self.blocks.restore(&name, &cells));
            match result {
                Ok(()) => {
                    self.containers.remove(&name);
                    self.projectiles.remove_world(&name);
                    self.chunk_cache.release(&name);
                    crate::console::log("WORLD", &format!("{name} restored"));
                }
                Err(e) => crate::console::log(
                    "WORLD",
                    &format!("{name} retained, template unavailable: {e}"),
                ),
            }
        }
    }
    pub(super) fn request_backup(&mut self, players: &[Player]) -> Result<String, String> {
        self.backup.poll();
        if self.backup.busy() {
            return Err("Sicherung läuft bereits.".into());
        }
        let save = self.snapshot();
        let containers = self.persistent_containers();
        let accounts = profiles(players, &self.cfg)?;
        self.backup.start(move || {
            let mut files = std::collections::BTreeMap::from_iter(accounts);
            files.insert(
                FILE.into(),
                serde_json::to_vec(&save).map_err(|e| e.to_string())?,
            );
            files.insert(
                "worlds/containers.json".into(),
                containers.encode().map_err(|e| e.to_string())?,
            );
            backups::background(files)
        })
    }
    pub(super) fn persist(&mut self, players: &[Player]) -> Result<(), String> {
        let database = self.ratings.as_ref().map(|db| db.flush()).transpose();
        let plugins = self.plugins.flush().map_err(|e| e.to_string());
        if let Err(e) = self.writer.wait() {
            eprintln!("Previous save failed: {e}")
        };
        checkpoint(
            &self.snapshot(),
            self.persistent_containers(),
            profiles(players, &self.cfg)?,
        )?;
        database?;
        plugins
    }
    pub(super) fn autosave(&mut self, players: &[Player]) {
        if self.writer.0.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        if let Err(e) = self.writer.wait() {
            eprintln!("Autosave: {e}")
        }
        let save = self.snapshot();
        let containers = self.persistent_containers();
        let accounts = profiles(players, &self.cfg);
        self.writer.0 = Some(std::thread::spawn(move || {
            checkpoint(&save, containers, accounts?)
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
// Fsync all members before publishing a commit marker. If interrupted after
// publication, restart finishes the remaining renames before loading any member.
fn recover(root: &Path) -> io::Result<bool> {
    let marker = root.join("worlds/checkpoint.commit");
    if !marker.try_exists()? {
        return Ok(false);
    }
    let entries: Vec<PathBuf> = serde_json::from_slice(&fs::read(&marker)?)?;
    for rel in &entries {
        let valid = rel == Path::new(FILE)
            || rel == Path::new("worlds/containers.json")
            || (rel.parent() == Some(Path::new("worlds/players"))
                && rel.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
                    s.strip_suffix(".json").is_some_and(|t| {
                        !t.is_empty()
                            && t.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    })
                }));
        if !valid {
            return Err(io::Error::other("invalid checkpoint member"));
        }
    }
    for rel in entries {
        let path = root.join(rel);
        let stage = path.with_extension("pending");
        if stage.try_exists()? {
            fs::rename(stage, path)?;
        } else if !path.is_file() {
            return Err(io::Error::other("missing checkpoint member"));
        }
    }
    fs::remove_file(marker)?;
    Ok(true)
}
fn commit(root: &Path, entries: Profiles) -> io::Result<()> {
    recover(root)?;
    let mut list = Vec::new();
    for (path, data) in entries {
        let stage = root.join(&path).with_extension("pending");
        atomic(&stage, &data)?;
        list.push(path);
    }
    atomic(
        &root.join("worlds/checkpoint.commit"),
        &serde_json::to_vec(&list)?,
    )?;
    recover(root)?;
    Ok(())
}
#[test]
fn interrupted_save_rolls_forward_only_published_members() {
    let dir = std::env::temp_dir().join(format!("obs-check-{}", rand::random::<u64>()));
    fs::create_dir_all(dir.join("worlds")).unwrap();
    let p = dir.join(FILE);
    fs::write(&p, b"old").unwrap();
    fs::write(p.with_extension("pending"), b"new").unwrap();
    assert!(!recover(&dir).unwrap());
    assert_eq!(fs::read(&p).unwrap(), b"old");
    fs::write(
        dir.join("worlds/checkpoint.commit"),
        br#"["worlds/obsidian.json","worlds/containers.json"]"#,
    )
    .unwrap();
    fs::write(dir.join("worlds/containers.json"), b"done").unwrap();
    assert!(recover(&dir).unwrap());
    assert!(!recover(&dir).unwrap());
    assert_eq!(fs::read(&p).unwrap(), b"new");
    fs::remove_dir_all(dir).unwrap();
}
fn checkpoint(
    save: &Save,
    containers: containers::Store,
    mut accounts: Profiles,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(save).map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("Snapshot exceeds 128 MiB".into());
    }
    accounts.push((FILE.into(), bytes));
    accounts.push((
        "worlds/containers.json".into(),
        containers.encode().map_err(|e| e.to_string())?,
    ));
    commit(Path::new("."), accounts).map_err(|e| e.to_string())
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
        [_, world, ..] if managed(&rt.cfg, world) => {
            return Err("Practice arenas are managed by the plugin".into());
        }
        ["clone", source, dest] => {
            if !rt.worlds.contains(source) || managed(&rt.cfg, dest) || !rt.worlds.create(dest) {
                return Err("Invalid source or destination".into());
            }
            if let Err(e) = rt.blocks.copy_world(source, dest) {
                rt.worlds.remove(dest);
                return Err(e);
            }
            rt.worlds.set_void(dest, rt.worlds.is_void(source));
            rt.worlds.set_border(dest, rt.worlds.radius(source));
            rt.containers.clone_world(source, dest);
            if let Some(p) = rt.spawns.get(*source).copied() {
                rt.spawns.insert(dest.to_string(), p);
            }
            return Ok(format!("Cloned {source} as {dest}"));
        }
        ["spawn" | "reset" | "import" | "schematic", world, ..]
            if players
                .iter()
                .any(|a| a.before_match.as_deref().is_some_and(|p| p.world == *world)) =>
        {
            return Err("A Practice player will return to this world".into());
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
    let mut imported_region = None;
    let mut schem_cells = None;
    let cells: Cells = match args {
        ["reset", _, name] => read(&template(name)?)?,
        ["schematic", _, name, x, y, z] => {
            template(name)?;
            let origin = [
                x.parse().map_err(|_| "Bad X")?,
                y.parse().map_err(|_| "Bad Y")?,
                z.parse().map_err(|_| "Bad Z")?,
            ];
            let path = PathBuf::from(format!("worlds/{name}.schem"));
            if !fs::symlink_metadata(&path)
                .map_err(|e| e.to_string())?
                .is_file()
            {
                return Err("Expected regular schematic".into());
            }
            let imported =
                crate::anvil::read_schematic(&path, origin).map_err(|e| e.to_string())?;
            if imported.iter().any(|(p, _)| {
                rt.cfg.protected(world, *p) || !rt.worlds.inside(world, p.map(f64::from))
            }) {
                return Err("Schematic exceeds border or protected region".into());
            }
            let mut map: BTreeMap<_, _> = rt.blocks.snapshot(world).into_iter().collect();
            schem_cells = Some(imported.iter().map(|(p, _)| *p).collect());
            map.extend(imported);
            map.into_iter().collect()
        }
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
            imported_region = Some((rx, rz));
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
    rt.chunk_cache.release(world);
    if let Some(cells) = schem_cells {
        rt.containers.remove_cells(world, &cells);
    } else if let Some((rx, rz)) = imported_region {
        rt.containers.remove_region(world, rx, rz);
    } else {
        rt.containers.remove(world);
    }
    rt.projectiles.remove_world(world);
    Ok(format!("World updated: {} blocks", cells.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn player() -> Player {
        let (out, _) = std::sync::mpsc::sync_channel(5);
        Player::new(1, [2; 16], "Alex".into(), out, [1., 64., 1.])
    }
    #[test]
    fn practice_preserves_original_profile_even_on_death() {
        let mut cfg: Settings =
            toml::from_str("port=25565\n[combat]\n[practice]\nenabled=true").unwrap();
        let mut original = player();
        original.hp = 16.;
        original.xp = 12;
        original.items.food = 13;
        original.pos = [7., 64., 4.];
        let expected = profiles(std::slice::from_ref(&original), &cfg).unwrap();
        let mut active = player();
        active.world = "practice1".into();
        active.dead = true;
        active.inventory.sword();
        assert!(profiles(std::slice::from_ref(&active), &cfg).is_err());
        active.before_match = Some(Box::new(original));
        assert_eq!(profiles(&[active], &cfg).unwrap(), expected);
        cfg.practice.enabled = false;
        assert!(!reserved(&cfg, "practice1"));
    }
    #[test]
    fn legacy_profile_still_deserializes() {
        let p = player();
        let data = serde_json::json!({"version":1,"uuid":p.uuid,"xp":12,"hp":18.,
            "food":17,"exhaustion":0.,"saturation":4.,"inventory":p.inventory.snapshot().unwrap()});
        let profile: Profile = serde_json::from_value(data).unwrap();
        assert!(profile.location.is_none());
    }
    #[test]
    fn saved_location_and_rotation_preserve_spawn() {
        let mut worlds = Worlds::default();
        assert!(worlds.create("pit"));
        let mut source = player();
        source.world = "pit".into();
        source.pos = [-17.5, 64., 33.];
        source.yaw = -127.;
        source.pitch = 36.5;
        let home = [3.5, 64., 4.];
        let saved = serde_json::to_vec(&Location::snapshot(&source).unwrap()).unwrap();
        let mut dest = player();
        serde_json::from_slice::<Location>(&saved).unwrap().restore(
            &mut dest,
            &worlds,
            &Blocks::default(),
            home,
        );
        assert_eq!(dest.home, home);
        assert_eq!(dest.world, "pit");
        assert_eq!(dest.pos, source.pos);
        let packets = join_packets(&dest, 8, false);
        let mut center = packets.iter().find(|p| p.0 == 0x61).unwrap().1.as_slice();
        assert_eq!(
            (int(&mut center).unwrap(), int(&mut center).unwrap()),
            (-2, 2)
        );
        assert!(packets.contains(&join::correction(source.pos, 1, source.yaw, source.pitch)));
        source.dead = true;
        assert!(Location::snapshot(&source).is_none());
    }
    #[test]
    fn unsafe_profile_uses_home() {
        let mut worlds = Worlds::default();
        assert!(worlds.create("pit"));
        assert!(worlds.set_border("pit", 16.));
        let mut blocks = Blocks::default();
        blocks.restore("pit", &[([4, 64, 5], 1)]).unwrap();
        let mut dest = player();
        let home = [3., 64., 3.];
        Location {
            world: "removed".into(),
            pos: [2., 64., 2.],
            yaw: 8.,
            pitch: 1.,
        }
        .restore(&mut dest, &worlds, &blocks, home);
        assert_eq!(dest.world, "world");
        for pos in [
            [4.5, 64., 5.5],
            [16., 64., 8.],
            [2., 79., 2.],
            [f64::NAN, 64., 2.],
        ] {
            Location {
                world: "pit".into(),
                pos,
                yaw: 8.,
                pitch: 1.,
            }
            .restore(&mut dest, &worlds, &blocks, home);
            assert_eq!(dest.world, "pit");
            assert_eq!(dest.pos, home);
        }
        worlds.set_void("pit", true);
        blocks.set_void("pit", true);
        assert!(!safe_location(&worlds, &blocks, "pit", [-5., 64., -5.]));
    }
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
