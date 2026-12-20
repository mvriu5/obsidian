use super::*;
use crate::stack::{Item, Stack};
use std::sync::atomic::AtomicUsize;
static MEMORY: AtomicUsize = AtomicUsize::new(0);

pub fn startup() {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let _ = std::fs::create_dir_all("crash-reports");
        let _ = std::fs::write(
            format!("crash-reports/{time}.txt"),
            format!(
                "Obsidian {} | players={} packets={}\n{}\n{info}\n{}",
                env!("CARGO_PKG_VERSION"),
                ONLINE.load(Relaxed),
                PACKETS.load(Relaxed),
                crate::safety::diagnostic(),
                std::backtrace::Backtrace::force_capture()
            ),
        );
        old(info);
    }));
    #[cfg(windows)]
    std::thread::spawn(|| {
        use std::os::windows::process::CommandExt;
        let Some(root) = std::env::var_os("SystemRoot") else {
            return;
        };
        let tool = std::path::PathBuf::from(root).join("System32/tasklist.exe");
        while !STOP.load(Relaxed) {
            if let Ok(result) = std::process::Command::new(&tool)
                .creation_flags(0x08000000)
                .args([
                    "/NH",
                    "/FO",
                    "CSV",
                    "/FI",
                    &format!("PID eq {}", std::process::id()),
                ])
                .output()
                && let Some(field) = String::from_utf8_lossy(&result.stdout)
                    .split("\",\"")
                    .nth(4)
                && let Ok(kb) = field
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect::<String>()
                    .parse::<usize>()
            {
                MEMORY.store(kb / 1024, Relaxed);
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}
impl Metrics {
    pub(super) fn report(&self) -> String {
        let mem = MEMORY.load(Relaxed);
        format!(
            "TPS {:.2} | MSPT {:.3} | peak loop {:.2} ms | queue {:.2} ms | tick late {:.2} ms | RAM {} | {} players | {} packets",
            self.tps,
            self.mspt,
            self.peak,
            self.queue_ms,
            self.tick_late_ms,
            if mem == 0 {
                "n/a".to_string()
            } else {
                format!("{mem} MiB")
            },
            ONLINE.load(Relaxed),
            PACKETS.load(Relaxed)
        )
    }
}
#[derive(Default)]
pub(super) struct Diagnostics {
    plugin_world: String,
    npc_pos: Option<[f64; 3]>,
    npc_token: i32,
    menu_token: i32,
    hologram: bool,
    custom_tab: bool,
    movement: bool,
    damage: bool,
    packets: bool,
    pub(super) corrections: u64,
    next: u64,
    bytes: usize,
    count: usize,
    last: i32,
    death_sent: bool,
}
impl Diagnostics {
    pub(super) fn packet(&mut self, kind: i32, size: usize) {
        self.count += 1;
        self.bytes += size;
        self.last = kind;
    }
    pub(super) fn toggle(&mut self, key: &str) -> String {
        let enabled = match key {
            "movement" => &mut self.movement,
            "damage" => &mut self.damage,
            "packets" => &mut self.packets,
            _ => return "movement | damage | packets".into(),
        };
        *enabled = !*enabled;
        format!("Debug {key}: {enabled}")
    }
}
const MENU: i32 = 72;
const NPC: i32 = 990_000_000;
const HOLOGRAM: i32 = NPC + 1;
fn hologram(text: &str, pos: [f64; 3]) -> Vec<Packet> {
    let mut add = Vec::new();
    var(&mut add, HOLOGRAM);
    add.extend(*b"Obsidian-Visual2");
    var(&mut add, 137); // Java 779 text_display
    add.extend(pos.into_iter().flat_map(f64::to_be_bytes));
    add.extend([0; 5]);
    let mut data = Vec::new();
    var(&mut data, HOLOGRAM);
    // Display billboard CENTER (byte), then TextDisplay component (network NBT).
    data.extend([15, 0, 3, 23, 5]);
    data.extend(ui::actionbar(text).1);
    data.push(255);
    vec![(1, add), (102, data)]
}
pub(super) fn npc_click(a: &Player, target: i32, rt: &mut Runtime) -> bool {
    if target != NPC {
        return false;
    }
    if a.npc
        && a.ready
        && !a.pending
        && !a.closed
        && !a.dead
        && !a.spectating
        && a.menu == 0
        && let Some([x, y, z]) = a.diagnostics.npc_pos
    {
        let eye = [a.pos[0], a.pos[1] + 1.62, a.pos[2]];
        let dest = [x, y + 1.4, z];
        if (x - eye[0]).hypot(z - eye[2]).hypot(dest[1] - eye[1]) <= 3.5
            && rt.blocks.clear(&a.world, eye, dest)
        {
            rt.plugins.event(22, a.id, NPC, a.diagnostics.npc_token);
        }
    }
    true
}
const PROFILE: [u8; 16] = *b"Obsidian-Visual1";
fn xp_level(total: i32) -> (i32, f32) {
    let mut remaining = total;
    let mut level = 0;
    loop {
        let next = match level {
            0..=15 => 2 * level + 7,
            16..=30 => 5 * level - 38,
            _ => 9 * level - 158,
        };
        if remaining < next {
            return (level, remaining as f32 / next as f32);
        }
        remaining -= next;
        level += 1;
    }
}
impl Player {
    pub(super) fn gain(&mut self, n: i32) {
        let old = xp_level(self.xp).0;
        self.xp = self.xp.saturating_add(n).clamp(0, 10_000_000);
        let (level, progress) = xp_level(self.xp);
        if level > old {
            self.emit(ui::sound(self.pos, ui::Sound::LevelUp));
        }
        self.emit(ui::xp(progress, level, self.xp));
    }
    pub(super) fn take_damage(&mut self, damage: f32) {
        let lost = self.items.absorb(damage);
        self.hp = (self.hp - lost).max(0.);
        if self.diagnostics.damage {
            self.chat(&format!(
                "Damage {damage:.2} | absorbed {:.2} | {:.2} HP",
                damage - lost,
                self.hp
            ))
        }
    }
    pub(super) fn die(&mut self, reason: &str) {
        if self.dead {
            return;
        }
        self.cancel_use();
        self.hp = 0.;
        self.dead = true;
        self.diagnostics.death_sent = false;
        if self.before_match.is_some() {
            return;
        }
        self.emit(self.vitals());
        self.emit(ui::death(self.id, reason));
    }
    pub(super) fn clear_ui(&mut self) {
        self.diagnostics.npc_pos = None;
        if std::mem::take(&mut self.diagnostics.hologram) {
            self.remove_hologram();
        }
        if std::mem::take(&mut self.diagnostics.custom_tab) {
            self.emit(ui::tab("", ""));
        }
        if self.npc {
            self.batch(p::remove(NPC, PROFILE));
            self.npc = false
        }
        if self.menu != 0 {
            self.emit(ui::close(MENU));
            self.menu = 0;
            self.menu_frames.clear();
        }
        self.batch(ui::scoreboard("", &[]));
        self.batch(ui::bossbar("", 0.));
    }
    pub(super) fn special_input(
        &mut self,
        others: &mut [Player],
        kind: i32,
        mut r: &[u8],
        now: u64,
        rt: &mut Runtime,
    ) -> io::Result<bool> {
        if self.dead && self.before_match.is_some() && kind == 12 {
            return Ok(true);
        }
        if self.dead && kind == 12 && int(&mut r)? == 0 && r.is_empty() {
            if !self.diagnostics.death_sent {
                self.cancel_use();
                self.close_workbench(rt);
                rt.plugins.event(16, self.id, 0, 0);
                rt.blocks.cancel(self.id);
                self.diagnostics.death_sent = true;
            }
            self.clear_ui();
            self.emit(ui::respawn());
            self.emit(ui::border(rt.worlds.radius(&self.world)));
            self.chunks = Default::default();
            self.home = rt.spawn_point(&self.world, self.home);
            self.reset();
            self.xp = 0;
            self.gain(0);
            self.batch(self.inventory.resync());
            self.emit(visuals::speed(self.id, false, false));
            self.broadcast(others, self.movement());
            rt.plugins.event(13, self.id, 0, 0);
            return Ok(true);
        }
        if kind == 9 && self.ready {
            let line = text(&mut r, 1024)?;
            if line.trim().is_empty()
                || line.chars().count() > 256
                || line.chars().any(|c| c.is_control() || c == '§')
                || r.len() < 22
                || r.len() > 1024
            {
                return Err(invalid());
            }
            if self.last_chat.is_none_or(|t| now.saturating_sub(t) >= 300) {
                self.last_chat = Some(now);
                if let Some(reason) = rt.moderation.mute(self) {
                    self.chat(&reason);
                    return Ok(true);
                }
                if !rt.plugins.chat(self.id, &line) {
                    let packet = ui::player_chat(social::tag(self.social), &self.name, &line);
                    self.emit(packet.clone());
                    self.broadcast(others, vec![packet]);
                }
            }
            return Ok(true);
        }
        if self.dead && !matches!(kind, 0 | 28 | 44) {
            return Ok(true);
        }
        if matches!(kind, 18 | 19) && int(&mut r)? == MENU {
            if self.menu > 0 {
                if kind == 18 {
                    let _state = int(&mut r)?;
                    let slot = i16::from_be_bytes(bytes(&mut r)?);
                    if slot >= 0
                        && (slot as usize) < self.menu
                        && rt.plugins.event(
                            17,
                            self.id,
                            self.diagnostics.menu_token,
                            i32::from(slot),
                        ) & 1
                            != 0
                    {
                        self.batch(self.menu_frames.clone());
                        return Ok(true);
                    }
                    self.emit(ui::close(MENU));
                }
                self.menu = 0;
                self.menu_frames.clear();
                self.batch(self.inventory.resync());
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn remove_hologram(&mut self) {
        let mut b = vec![1];
        var(&mut b, HOLOGRAM);
        self.emit((79, b));
    }
    fn plugin_ui(&mut self, kind: i32, token: i32, content: &str, rt: &mut Runtime) {
        let mut fields = content.split('|');
        let title = fields.next().unwrap_or("");
        match kind {
            1 => self.emit(ui::chat(content)),
            2 => self.emit(ui::actionbar(content)),
            3 => self.batch(ui::title(title, fields.next().unwrap_or(""))),
            4 => self.batch(ui::scoreboard(
                title,
                &fields.take(15).map(String::from).collect::<Vec<_>>(),
            )),
            5 => self.batch(ui::bossbar(
                title,
                fields.next().and_then(|n| n.parse().ok()).unwrap_or(1.),
            )),
            6 => {
                if practice_ui::opened(self) {
                    return;
                }
                self.close_workbench(rt);
                self.diagnostics.menu_token = if token == 0 { MENU } else { token };
                let items = fields
                    .take(54)
                    .map(|name| {
                        let (name, label) = name.split_once('=').unwrap_or((name, ""));
                        Item::from_name(name)
                            .map(|i| Stack::new(i, 1).with_name(label))
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>();
                self.menu = items.len().max(1);
                self.menu_frames = ui::gui(MENU, title, &items);
                self.batch(self.menu_frames.clone());
            }
            7 => {
                if let Some(item) = Item::from_name(title) {
                    let mut stack = Stack::new(item, 1);
                    if let Some(name) = fields.next() {
                        stack = stack.with_name(name)
                    }
                    if self.inventory.insert(stack).is_empty() {
                        self.batch(self.inventory.resync())
                    } else {
                        self.chat("Inventory full")
                    }
                }
            }
            8 => {
                if let Ok(points) = title.parse() {
                    self.gain(points)
                }
            }
            9 => {
                self.diagnostics.npc_token = token;
                self.diagnostics.npc_pos = None;
                if self.npc {
                    self.batch(p::remove(NPC, PROFILE));
                    self.npc = false
                }
                if (1..=16).contains(&title.len())
                    && title
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    && let Ok(xyz) = fields.map(str::parse::<f64>).collect::<Result<Vec<_>, _>>()
                    && let Ok(pos) = <[f64; 3]>::try_from(xyz)
                    && rt.worlds.inside(&self.world, pos)
                {
                    self.batch(p::spawn_with(NPC, PROFILE, title, pos, &[]));
                    self.diagnostics.npc_pos = Some(pos);
                    self.npc = true;
                }
            }
            10 => {
                self.diagnostics.custom_tab = !content.is_empty();
                self.emit(ui::tab(title, fields.next().unwrap_or("")));
            }
            11 => {
                if std::mem::take(&mut self.diagnostics.hologram) {
                    self.remove_hologram();
                }
                if !title.is_empty()
                    && let Ok(xyz) = fields.map(str::parse::<f64>).collect::<Result<Vec<_>, _>>()
                    && let Ok(pos) = <[f64; 3]>::try_from(xyz)
                    && rt.worlds.inside(&self.world, pos)
                {
                    self.batch(hologram(title, pos));
                    self.diagnostics.hologram = true;
                }
            }
            12 => {
                let effect = match title {
                    "spark" => ui::Effect::Spark,
                    "portal" => ui::Effect::Portal,
                    "smoke" => ui::Effect::Smoke,
                    "heal" => ui::Effect::Heal,
                    "cloud" => ui::Effect::Cloud,
                    "critical" => ui::Effect::Critical,
                    _ => return,
                };
                let pos = if fields.clone().next().is_none() {
                    self.pos
                } else if let Ok(v) = fields.map(str::parse::<f64>).collect::<Result<Vec<_>, _>>()
                    && let Ok(pos) = <[f64; 3]>::try_from(v)
                    && rt.worlds.inside(&self.world, pos)
                {
                    pos
                } else {
                    return;
                };
                self.emit(ui::particles(pos, effect));
            }
            _ => (),
        }
    }
}
pub(super) fn tick(players: &mut [Player], rt: &mut Runtime, now: u64) {
    rt.plugins
        .sync_viewers(players.iter().filter(|a| !a.closed).map(|a| {
            (
                a.id,
                a.world.as_str(),
                a.admin,
                a.hidden,
                crate::plugins::Entity {
                    name: a.name.clone(),
                    pos: a.pos,
                    angles: [a.yaw, a.pitch],
                    hp: a.hp,
                    flags: i32::from(a.sneak)
                        | (i32::from(a.sprint) << 1)
                        | (i32::from(a.ground) << 2)
                        | (i32::from(a.dead) << 3)
                        | (i32::from(a.spectating) << 4),
                    radius: rt.worlds.radius(&a.world),
                    void: rt.worlds.is_void(&a.world),
                    replay: rt.replays.id_for(a.id),
                    grants: rt.permissions.nodes(&a.name).to_vec(),
                    hidden: a.hidden,
                },
            )
        }));
    let deaths: Vec<_> = players
        .iter()
        .filter(|a| a.dead && !a.diagnostics.death_sent)
        .map(|a| (a.world.clone(), a.pos))
        .collect();
    for a in players.iter_mut() {
        if a.ready && !a.closed && a.diagnostics.plugin_world != a.world {
            a.diagnostics.plugin_world.clone_from(&a.world);
            rt.plugins
                .event(21, a.id, 0, i32::from(rt.worlds.is_void(&a.world)));
        }
        for (world, pos) in &deaths {
            if *world == a.world {
                a.emit(ui::sound(*pos, ui::Sound::Death));
                a.emit(ui::particles(*pos, ui::Effect::Death));
            }
        }
        if a.dead && !a.diagnostics.death_sent {
            a.close_workbench(rt);
            a.diagnostics.death_sent = true;
            rt.plugins.event(16, a.id, 0, 0);
            rt.blocks.cancel(a.id);
        }
        let d = &mut a.diagnostics;
        if now >= d.next {
            d.next = now + 1000;
            let mut lines = Vec::new();
            if d.movement {
                lines.push(format!(
                    "XYZ {:.2}/{:.2}/{:.2} grounded={} corrections={}",
                    a.pos[0], a.pos[1], a.pos[2], a.ground, d.corrections
                ))
            }
            if d.packets {
                lines.push(format!(
                    "{} packets, {} bytes, last {:#x}",
                    d.count, d.bytes, d.last
                ))
            }
            d.count = 0;
            d.bytes = 0;
            if !lines.is_empty() {
                a.emit(ui::actionbar(&lines.join(" | ")))
            }
        }
    }
    for effect in rt.plugins.drain_ui() {
        if let Some(a) = players
            .iter_mut()
            .find(|p| p.id == effect.actor && !p.closed)
        {
            if matches!(effect.kind, 6..=8) && (a.before_match.is_some() || a.spectating || a.dead)
            {
                continue;
            }
            a.plugin_ui(effect.kind, effect.token, &effect.text, rt);
            if effect.kind == 7 {
                let id = a.id;
                let w = a.world.clone();
                let gear = a.inventory.full_equipment(id);
                for other in players.iter_mut().filter(|b| b.id != id && b.world == w) {
                    other.emit(gear.clone())
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_display_uses_java_779_metadata() {
        let packets = hologram("PvP", [1., 65., 3.]);
        let mut add = packets[0].1.as_slice();
        assert_eq!(int(&mut add).unwrap(), HOLOGRAM);
        let _ = bytes::<16>(&mut add).unwrap();
        assert_eq!(int(&mut add).unwrap(), 137);
        let mut meta = packets[1].1.as_slice();
        assert_eq!(int(&mut meta).unwrap(), HOLOGRAM);
        assert_eq!(meta, [15, 0, 3, 23, 5, 8, 0, 3, b'P', b'v', b'P', 255]);
    }
    #[test]
    fn xp_thresholds() {
        assert_eq!(xp_level(7), (1, 0.));
        assert_eq!(xp_level(352), (16, 0.));
        assert_eq!(xp_level(1395), (30, 0.));
    }
}
