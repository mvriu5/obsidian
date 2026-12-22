//! Practice menus are projections. Real stacks and the real cursor never enter a menu transaction.
use super::*;
use crate::stack::{Item, Stack};
use obsidian_practice::{Kit, MAPS};

#[path = "practice_ui/account.rs"]
mod account;
#[path = "practice_ui/report.rs"]
mod report;
pub(super) use report::{Report, Side};

#[derive(Default)]
pub(super) struct Panel {
    queued: bool,
    window: i32,
    state: i32,
    screen: Option<Screen>,
    draft: Option<Draft>,
    last_use: Option<u64>,
}

struct Draft {
    kit: Kit,
    order: Vec<usize>,
    selected: Option<usize>,
    state: i32,
}

impl Draft {
    fn new(kit: Kit, order: Option<Vec<usize>>) -> Self {
        let order = order
            .filter(|v| {
                let mut used = [false; 36];
                v.len() == 36
                    && v.iter()
                        .all(|&s| s < 36 && !std::mem::replace(&mut used[s], true))
            })
            .unwrap_or_else(|| (0..36).collect());
        Self {
            kit,
            order,
            selected: None,
            state: 0,
        }
    }

    // The cursor is a view onto a single vacant source. Every completed
    // click leaves a permutation, even if movement interrupts a swap.
    fn inventory(&self) -> Inventory {
        let mut inv = Inventory::practice_kit(self.kit);
        inv.apply_layout(&self.order);
        if let Some(slot) = self.selected {
            let stack = std::mem::take(&mut inv.player_slots_mut()[slot]);
            *inv.cursor_mut() = stack;
        }
        inv
    }
    fn sync(&self) -> Vec<Packet> {
        let mut inv = self.inventory();
        inv.after_swap(self.state.wrapping_sub(1));
        inv.resync()
    }
    fn click(&mut self, mut data: &[u8]) -> io::Result<()> {
        let state = int(&mut data)?;
        let slot = i16::from_be_bytes(bytes(&mut data)?);
        let [button] = bytes(&mut data)?;
        let mode = int(&mut data)?;
        crate::inventory::validate_predictions(data, 46)?;
        if state != self.state || !(9..45).contains(&slot) {
            return Ok(());
        }
        let slot = slot as usize - 9;
        let inv = self.inventory();
        let storage = inv.player_slots();
        let empty = storage[slot].is_empty();
        match mode {
            0 if button <= 1 => {
                if let Some(from) = self.selected {
                    self.order.swap(from, slot);
                    if empty {
                        self.selected = None;
                    }
                } else if !empty {
                    self.selected = Some(slot)
                } else {
                    return Ok(());
                }
            }
            1 if button <= 1 && self.selected.is_none() && !empty => {
                let mut range = if slot < 27 { 27..36 } else { 0..27 };
                let Some(to) = range.find(|&to| storage[to].is_empty()) else {
                    return Ok(());
                };
                self.order.swap(slot, to);
            }
            2 if button < 9 && self.selected.is_none() => {
                self.order.swap(slot, 27 + button as usize)
            }
            _ => return Ok(()),
        }
        self.state = (self.state + 1) & 0x7fff;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Picker {
    Add,
    Duel,
    Watch,
    Party,
}
#[derive(Clone, Copy)]
enum Page {
    Home,
    Result,
    Inspect(usize),
    Friends(bool, usize),
    Profile,
    Settings,
    Queue(bool),
    Party(&'static str),
    People(Picker, usize),
    Duel(i32),
    Vote,
    Top,
    Kits,
    Editor(Kit),
}
#[derive(Clone)]
enum Action {
    Idle,
    Contact(String, bool),
    Update(String, Page),
    Go(Page),
    Run(String),
    Target(i32, String),
}
use Action::{Go, Idle, Run, Target};

struct Screen {
    title: String,
    entries: Vec<(Stack, Action)>,
}

fn icon(item: &str, label: &str) -> Stack {
    let tint = match item {
        "red_concrete" | "red_dye" | "barrier" => "§c",
        "lime_concrete" | "lime_dye" | "lime_stained_glass_pane" => "§a",
        "gold_ingot" | "golden_apple" | "totem_of_undying" | "diamond_sword" => "§6",
        "nether_star" | "ender_pearl" | "writable_book" | "enchanted_golden_apple" => "§d",
        "paper" | "book" | "map" | "clock" | "arrow" => "§e",
        "gray_stained_glass_pane" | "light_gray_stained_glass_pane" => "§7",
        _ => "§b",
    };
    Stack::new(Item::from_name(item).unwrap_or(Item::Stone), 1).with_name(&format!("{tint}{label}"))
}

impl Screen {
    fn new(title: &str, rows: usize) -> Self {
        let mut screen = Self {
            title: format!("§5§l◆ §8{title}"),
            entries: vec![(Stack::default(), Idle); rows * 9],
        };
        let row = (rows - 1) * 9;
        screen.entries[row..].fill((icon("gray_stained_glass_pane", " "), Idle));
        screen.button(row, "arrow", "Hauptmenü", Go(Page::Home));
        screen.button(row + 8, "barrier", "Schließen", Run(String::new()));
        screen
    }
    fn button(&mut self, slot: usize, item: &str, label: &str, action: Action) {
        self.entries[slot] = (icon(item, label), action);
    }

    fn content(&self, panel: &Panel, inventory: &Inventory) -> Packet {
        let mut data = vec![];
        var(&mut data, panel.window);
        var(&mut data, panel.state);
        var(&mut data, (self.entries.len() + 36) as i32);
        for (stack, _) in &self.entries {
            stack.encode(&mut data)
        }
        for stack in inventory.player_slots() {
            stack.encode(&mut data)
        }
        Stack::default().encode(&mut data);
        (19, data)
    }
}

fn lobby(a: &Player, rt: &Runtime) -> bool {
    rt.cfg.practice.enabled
        && rt.cfg.lobby()
        && a.world == "lobby"
        && a.before_match.is_none()
        && !a.dead
        && a.container.is_none()
        && !a.inventory.is_open()
        && a.menu == 0
}

fn buttons(queued: bool) -> [(&'static str, &'static str, Action); 9] {
    let mut slots = std::array::from_fn(|_| ("", "", Idle));
    if queued {
        slots[4] = ("red_dye", "Warteschlange verlassen", Run("leave".into()));
    } else {
        slots[0] = ("iron_sword", "Unranked", Go(Page::Queue(false)));
        slots[1] = ("diamond_sword", "Ranked", Go(Page::Queue(true)));
        slots[4] = ("compass", "Zuschauen", Go(Page::People(Picker::Watch, 0)));
        slots[7] = ("chest", "Kit-Editor", Go(Page::Kits));
        slots[8] = ("player_head", "Mein Profil", Go(Page::Profile));
    }
    slots
}

/// Send the inventory as the player currently sees it.
pub(super) fn resync(a: &mut Player, rt: &Runtime) {
    a.batch(projection(a, rt).resync());
}

fn projection(a: &Player, rt: &Runtime) -> Inventory {
    let mut inv = a.inventory.clone();
    if lobby(a, rt) {
        for (slot, (item, label, _)) in inv.player_slots_mut()[27..]
            .iter_mut()
            .zip(buttons(rt.practice.queued(a.id)))
        {
            *slot = if item.is_empty() {
                Stack::default()
            } else {
                icon(item, label)
            };
        }
    }
    inv
}

pub(super) fn update_queue(a: &mut Player, rt: &Runtime, queued: bool) {
    if lobby(a, rt) && a.panel.queued != queued {
        if queued {
            clear(a);
        }
        refresh(a, rt);
    }
}
pub(super) fn refresh(a: &mut Player, rt: &Runtime) {
    a.panel.queued = rt.practice.queued(a.id);
    if a.panel.queued && a.panel.screen.is_some() {
        clear(a);
    }
    if let Some(draft) = &a.panel.draft {
        a.batch(draft.sync());
    } else if let Some(screen) = &a.panel.screen {
        a.emit(screen.content(&a.panel, &projection(a, rt)));
    } else if lobby(a, rt) {
        a.batch(projection(a, rt).resync());
    }
}

pub(super) fn opened(a: &Player) -> bool {
    a.panel.screen.is_some() || editing(a)
}

pub(super) fn editing(a: &Player) -> bool {
    a.panel.draft.is_some()
}

pub(super) fn moved(a: &mut Player, rt: &mut Runtime) {
    let Some(draft) = a.panel.draft.as_ref() else {
        return;
    };
    if !a.closed && a.ready && lobby(a, rt) {
        let saved = rt
            .ratings
            .as_ref()
            .ok_or_else(|| "Keine Datenbank verfügbar.".to_owned())
            .and_then(|db| db.save_layout(&a.key(), draft.kit, &draft.order));
        match saved {
            Ok(()) => a.chat(&format!("{} • Kit-Layout gespeichert.", draft.kit.name())),
            Err(err) => a.chat(&format!("Kit-Layout nicht gespeichert • {err}")),
        }
    }
    clear(a);
    refresh(a, rt);
}

pub(super) fn clear(a: &mut Player) {
    if a.panel.screen.take().is_some() {
        a.emit(ui::close(a.panel.window));
    }
    if let Some(draft) = a.panel.draft.take() {
        a.inventory.after_swap(draft.state);
    }
}

fn person(players: &[Player], id: i32) -> Option<&Player> {
    players
        .iter()
        .find(|p| p.id == id && p.ready && !p.dead && !p.closed)
}

fn grid_slot(index: usize) -> usize {
    10 + (index / 7) * 9 + index % 7
}

fn kit_icon(kit: Kit) -> &'static str {
    match kit.name() {
        "classic" => "fishing_rod",
        "nodebuff" => "splash_potion",
        "combo" => "golden_apple",
        "builduhc" => "lava_bucket",
        "boxing" => "red_concrete",
        "sumo" => "slime_ball",
        "gapple" => "enchanted_golden_apple",
        "soup" => "mushroom_stew",
        "bedfight" | "bed_fight" => "red_bed",
        "fireballfight" | "fireball_fight" => "fire_charge",
        "pearlfight" | "pearl_fight" => "ender_pearl",
        "archer" => "bow",
        "bridge" => "blue_terracotta",
        "stickfight" | "stick_fight" => "stick",
        _ => "diamond_sword",
    }
}

fn page(players: &[Player], i: usize, rt: &Runtime, which: Page) -> Option<Screen> {
    let a = &players[i];
    let screen = match which {
        Page::Result => report::result(a.report.as_ref()),
        Page::Inspect(index) => match a.report.as_ref() {
            Some(r) => r.inspect(index),
            None => report::result(None),
        },
        Page::Profile => account::profile(a, rt),
        Page::Settings => account::settings(a),
        Page::Friends(incoming, page) => account::friends(a, players, incoming, page),
        Page::Home => {
            let mut s = Screen::new("Obsidian • Practice", 6);
            let hotbar = buttons(false);
            // Keep matchmaking, party and account actions on separate rows.
            for (slot, index) in [(10, 0), (11, 1), (12, 4), (15, 7), (16, 8)] {
                let (item, label, action) = &hotbar[index];
                s.button(slot, item, label, action.clone());
            }
            s.button(13, "nether_star", "Practice • Übersicht", Idle);
            for j in 0..9 {
                let item = match j {
                    0 | 8 => "purple_stained_glass_pane",
                    3 | 5 => "magenta_stained_glass_pane",
                    4 => "amethyst_shard",
                    _ => "black_stained_glass_pane",
                };
                s.button(
                    j,
                    item,
                    if j == 4 { "Obsidian Practice" } else { " " },
                    Idle,
                );
            }
            for slot in [9, 17, 18, 26, 27, 35, 36, 44] {
                s.button(slot, "black_stained_glass_pane", " ", Idle);
            }
            s.button(19, "totem_of_undying", "Revanche", Run("rematch".into()));
            s.button(
                29,
                "cake",
                "Zur Party einladen",
                Go(Page::People(Picker::Party, 0)),
            );
            s.button(21, "map", "Karte wählen", Go(Page::Vote));
            s.button(
                22,
                if a.hidden { "lime_dye" } else { "gray_dye" },
                if a.hidden {
                    "Spieler anzeigen"
                } else {
                    "Spieler ausblenden"
                },
                Run("hide".into()),
            );
            s.button(23, "clock", "Letzte Kämpfe", Run("history".into()));
            s.button(24, "gold_ingot", "Rangliste", Go(Page::Top));
            s.button(25, "red_dye", "Verlassen", Run("leave".into()));
            s.button(45, "nether_star", "Practice", Idle);
            s.button(33, "name_tag", "Meine Saison", Run("season".into()));
            s.button(37, "writable_book", "Letzter Kampf", Go(Page::Result));
            s.button(39, "player_head", "Freunde", Go(Page::Friends(false, 0)));
            s.button(41, "comparator", "Einstellungen", Go(Page::Settings));
            s.button(
                43,
                "paper",
                "Freundschaftsanfragen",
                Go(Page::Friends(true, 0)),
            );
            s.button(
                28,
                "lime_concrete",
                "Party-Einladung annehmen",
                Run("party accept".into()),
            );
            s.button(30, "shield", "Party • 2v2", Go(Page::Party("2v2")));
            s.button(31, "iron_axe", "Party • Split", Go(Page::Party("split")));
            s.button(32, "blaze_powder", "Party • FFA", Go(Page::Party("ffa")));
            s.button(
                34,
                "red_concrete",
                "Party verlassen",
                Run("party leave".into()),
            );
            s
        }
        Page::Queue(_) | Page::Party(_) | Page::Duel(_) | Page::Kits | Page::Top => {
            let title = match which {
                Page::Queue(true) => "Ranked".into(),
                Page::Queue(false) => "Unranked".into(),
                Page::Party(mode) => format!("Party • {mode}"),
                Page::Duel(id) => format!("Duell • {}", person(players, id)?.name),
                Page::Top => "Rangliste".into(),
                _ => "Kit-Editor".into(),
            };
            let mut s = Screen::new(&title, 4);
            for slot in 0..9 {
                s.button(
                    slot,
                    if matches!(slot, 0 | 8) {
                        "purple_stained_glass_pane"
                    } else {
                        "black_stained_glass_pane"
                    },
                    " ",
                    Idle,
                );
            }
            s.button(4, "compass", "Kit wählen", Idle);
            for (slot, item) in [
                (9, "cyan_stained_glass_pane"),
                (17, "cyan_stained_glass_pane"),
                (18, "purple_stained_glass_pane"),
                (26, "purple_stained_glass_pane"),
            ] {
                s.button(slot, item, " ", Idle);
            }
            for (index, kit) in Kit::ALL.into_iter().enumerate() {
                let name = kit.name();
                let mut label = format!("{kit:?}");
                let action = match which {
                    Page::Queue(ranked) => {
                        let (waiting, playing) = rt.practice.counts(kit, ranked);
                        label = format!("{kit:?} §8• §f{waiting} §7Q §b{playing} §7PvP");
                        let cmd = if ranked { "queue ranked" } else { "queue" };
                        Run(format!("{cmd} {name}"))
                    }
                    Page::Duel(id) => {
                        Target(id, format!("duel {} {name}", person(players, id)?.name))
                    }
                    Page::Top => Run(format!("top {name}")),
                    Page::Party(mode) => Run(format!("party {mode} {name}")),
                    _ => Go(Page::Editor(kit)),
                };
                s.button(grid_slot(index), kit_icon(kit), &label, action);
            }
            s.button(31, "map", "Karte wählen", Go(Page::Vote));
            s
        }
        Page::People(mode, page) => {
            let mut s = Screen::new(
                match mode {
                    Picker::Add => "Freund hinzufügen",
                    Picker::Duel => "Duell • Gegner",
                    Picker::Watch => "Zuschauen",
                    Picker::Party => "Party • Einladen",
                },
                6,
            );
            let mut list = players
                .iter()
                .filter(|p| {
                    p.id != a.id
                        && p.ready
                        && !p.closed
                        && !p.dead
                        && (matches!(mode, Picker::Add)
                            || matches!(mode, Picker::Watch) == rt.practice.arena(p.id).is_some())
                })
                .collect::<Vec<_>>();
            list.sort_by_key(|p| p.name.to_ascii_lowercase());
            let start = page * 45;
            for (index, p) in list.iter().skip(start).take(45).enumerate() {
                let action = match mode {
                    Picker::Add => Target(p.id, format!("friend add {}", p.name)),
                    Picker::Duel => Go(Page::Duel(p.id)),
                    Picker::Watch => Target(p.id, format!("spectate {}", p.name)),
                    Picker::Party => Target(p.id, format!("party invite {}", p.name)),
                };
                s.button(index, "player_head", &p.name, action);
            }
            if list.is_empty() {
                s.button(22, "paper", "Keine Spieler verfügbar", Idle);
            }
            if page > 0 {
                s.button(48, "arrow", "Zurück", Go(Page::People(mode, page - 1)))
            }
            if list.len() > start + 45 {
                s.button(50, "arrow", "Weiter", Go(Page::People(mode, page + 1)))
            }
            s
        }
        Page::Vote => {
            let mut s = Screen::new("Karte wählen", 4);
            for (index, name) in MAPS.iter().enumerate() {
                let item = [
                    "stone_bricks",
                    "sandstone",
                    "packed_ice",
                    "cherry_sapling",
                    "magma_block",
                    "moss_block",
                    "oak_planks",
                    "cherry_leaves",
                    "dark_prismarine",
                    "amethyst_block",
                ][index];
                s.button(grid_slot(index), item, name, Run(format!("vote {name}")));
            }
            s
        }
        Page::Editor(_) => return None,
    };
    Some(screen)
}

fn show(players: &mut [Player], i: usize, rt: &Runtime, which: Page) {
    let a = &mut players[i];
    if let Page::Editor(kit) = which {
        clear(a);
        if !lobby(a, rt) || rt.practice.queued(a.id) || !a.inventory.cursor().is_empty() {
            a.chat("Starte den Kit-Editor außerhalb der Warteschlange in der Lobby.");
            return refresh(a, rt);
        }
        let Some(db) = rt.ratings.as_ref() else {
            a.chat("Kit-Editor derzeit nicht verfügbar.");
            return refresh(a, rt);
        };
        let mut draft = Draft::new(kit, db.load_layout(&a.key(), kit));
        draft.state = (a.inventory.state_id() + 1) & 0x7fff;
        a.panel.draft = Some(draft);
        a.cancel_use();
        a.chat(&format!(
            "{} • Öffne dein Inventar mit E und sortiere ganze Stapel. Bewege dich zum Speichern.",
            kit.name()
        ));
        return refresh(a, rt);
    }
    let Some(screen) = page(players, i, rt, which) else {
        clear(&mut players[i]);
        players[i].chat("Spieler nicht mehr verfügbar.");
        refresh(&mut players[i], rt);
        return;
    };
    display(&mut players[i], rt, screen);
}

fn display(a: &mut Player, rt: &Runtime, screen: Screen) {
    a.panel.window = match a.panel.window {
        80..=118 => a.panel.window + 1,
        _ => 80,
    };
    let empty = vec![Stack::default(); screen.entries.len()];
    a.emit(ui::gui(a.panel.window, &screen.title, &empty).remove(0));
    a.panel.state = (a.panel.state + 1) & 0x7fff;
    a.panel.screen = Some(screen);
    refresh(a, rt);
}

pub(super) fn open(players: &mut [Player], i: usize, rt: &mut Runtime, line: &str) {
    let a = &mut players[i];
    if !rt.cfg.lobby() || a.world != "lobby" || a.before_match.is_some() {
        a.chat("Öffne das Practice-Menü in der Lobby.");
        return;
    }
    if a.dead
        || !a.ready
        || a.closed
        || a.container.is_some()
        || a.inventory.is_open()
        || a.menu != 0
        || !a.inventory.cursor().is_empty()
    {
        a.chat("Schließe zuerst dein Inventar.");
        return;
    }
    if rt.practice.queued(a.id) {
        a.chat("Warteschlange · /leave zum Verlassen");
        return refresh(a, rt);
    }
    let which = match line.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["result"] | ["menu", "result"] => Page::Result,
        ["menu", "profile"] => Page::Profile,
        ["menu", "friends"] => Page::Friends(false, 0),
        ["menu", "settings"] => Page::Settings,
        ["editor"] => Page::Kits,
        ["editor", name] => match Kit::parse(name) {
            Some(kit) => Page::Editor(kit),
            None => Page::Kits,
        },
        ["challenge" | "duel", name] => {
            let id = a.id;
            let Some(p) = players.iter().find(|p| {
                p.id != id && p.name.eq_ignore_ascii_case(name) && p.ready && !p.closed && !p.dead
            }) else {
                players[i].chat("Spieler nicht verfügbar.");
                return;
            };
            Page::Duel(p.id)
        }
        ["challenge"] => Page::People(Picker::Duel, 0),
        _ => Page::Home,
    };
    show(players, i, rt, which);
}

fn activate(players: &mut [Player], i: usize, rt: &mut Runtime, action: Action) {
    let actor = players[i].id;
    let cmd = match action {
        Action::Contact(name, incoming) => {
            let screen = account::contact(players, &name, incoming);
            return display(&mut players[i], rt, screen);
        }
        Action::Update(line, next) => {
            practice::command(players, rt, actor, &line);
            if let Some(idx) = players
                .iter()
                .position(|a| a.id == actor && lobby(a, rt) && !a.closed)
            {
                show(players, idx, rt, next)
            }
            return;
        }
        Go(which) => return show(players, i, rt, which),
        Idle => return refresh(&mut players[i], rt),
        Run(cmd) => cmd,
        Target(id, cmd) => {
            if person(players, id).is_none() {
                players[i].chat("Spieler nicht mehr verfügbar.");
                String::new()
            } else {
                cmd
            }
        }
    };
    clear(&mut players[i]);
    if !cmd.is_empty() {
        practice::command(players, rt, actor, &cmd)
    }
    if let Some(a) = players.iter_mut().find(|a| a.id == actor) {
        if lobby(a, rt) {
            refresh(a, rt)
        } else if !a.inventory.is_open() && a.container.is_none() {
            a.batch(a.inventory.resync())
        }
    }
}

fn read_click(mut r: &[u8], panel: &Panel) -> io::Result<Action> {
    let Some(screen) = &panel.screen else {
        return Ok(Idle);
    };
    let state = int(&mut r)?;
    let slot = i16::from_be_bytes(bytes(&mut r)?);
    let button = bytes::<1>(&mut r)?[0];
    let mode = int(&mut r)?;
    crate::inventory::validate_predictions(r, screen.entries.len() + 36)?;
    if state != panel.state || button > 1 || mode != 0 {
        return Ok(Idle);
    }
    Ok(screen
        .entries
        .get(slot as usize)
        .map(|(_, a)| a.clone())
        .unwrap_or(Idle))
}

fn use_sequence(kind: i32, mut r: &[u8]) -> io::Result<(i32, i32)> {
    let hand = int(&mut r)?;
    if kind == 66 {
        bytes::<8>(&mut r)?;
        if !(0..=5).contains(&int(&mut r)?) {
            return Err(invalid());
        }
        for _ in 0..3 {
            if !(-0.001..=1.001).contains(&f32::from_be_bytes(bytes(&mut r)?)) {
                return Err(invalid());
            }
        }
        if bytes::<2>(&mut r)?.iter().any(|&v| v > 1) {
            return Err(invalid());
        }
    }
    let seq = int(&mut r)?;
    if kind == 67 {
        for _ in 0..2 {
            if !f32::from_be_bytes(bytes(&mut r)?).is_finite() {
                return Err(invalid());
            }
        }
    }
    if seq < 0 || !r.is_empty() || !(0..=1).contains(&hand) {
        return Err(invalid());
    }
    Ok((hand, seq))
}

fn primary_interaction(mut r: &[u8]) -> io::Result<bool> {
    let hand = int(&mut r)?;
    let [header] = bytes(&mut r)?;
    if header != 0 {
        bytes::<5>(&mut r)?;
        if header & 4 != 0 {
            int(&mut r)?;
        }
    }
    if !matches!(hand, 0 | 1) || bytes::<1>(&mut r)?[0] > 1 || !r.is_empty() {
        return Err(invalid());
    }
    Ok(hand == 0)
}

pub(super) fn input(
    players: &mut [Player],
    i: usize,
    rt: &mut Runtime,
    kind: i32,
    mut body: &[u8],
) -> io::Result<bool> {
    let a = &mut players[i];
    if !rt.cfg.practice.enabled || !a.ready || a.dead || a.closed {
        return Ok(false);
    }
    let overlay = lobby(a, rt);
    if let Some(draft) = a.panel.draft.as_mut() {
        match kind {
            18 | 19 => {
                let window = int(&mut body)?;
                if window == 0 {
                    if kind == 18 {
                        draft.click(body)?
                    } else if !body.is_empty() {
                        return Err(invalid());
                    } else if draft.selected.take().is_some() {
                        draft.state = (draft.state + 1) & 0x7fff;
                    }
                }
                refresh(a, rt);
            }
            1 | 26 | 46 => (),
            54 => {
                let slot = i16::from_be_bytes(bytes(&mut body)?);
                if !body.is_empty() {
                    return Err(invalid());
                }
                a.inventory.select(slot)?;
            }
            41 | 66 | 67 => {
                let seq = if kind == 41 {
                    int(&mut body)?;
                    bytes::<9>(&mut body)?;
                    int(&mut body)?
                } else {
                    use_sequence(kind, body)?.1
                };
                if seq < 0 || (kind == 41 && !body.is_empty()) {
                    return Err(invalid());
                }
                if seq > 0 {
                    let mut ack = Vec::new();
                    var(&mut ack, seq);
                    a.emit((5, ack));
                }
                refresh(a, rt);
            }
            _ => return Ok(false),
        }
        return Ok(true);
    }
    let opened = opened(a);
    if matches!(kind, 18 | 19) {
        let window = int(&mut body)?;
        if (80..120).contains(&window) {
            if !opened || window != a.panel.window {
                return Ok(true);
            }
            if kind == 19 {
                if !body.is_empty() {
                    return Err(invalid());
                }
                a.panel.screen = None;

                if overlay {
                    refresh(a, rt)
                } else {
                    a.batch(a.inventory.resync())
                }
            } else {
                let action = read_click(body, &a.panel)?;
                activate(players, i, rt, action);
            }
            return Ok(true);
        }
        if opened || (overlay && window == 0 && a.inventory.cursor().is_empty()) {
            refresh(a, rt);
            return Ok(true);
        }
        return Ok(false);
    }
    if opened && matches!(kind, 1 | 26 | 41 | 54 | 66 | 67) {
        a.refuse_action(kind, body);
        return Ok(true);
    }
    if !overlay || !a.inventory.cursor().is_empty() {
        return Ok(false);
    }
    if kind == 54 {
        let slot = i16::from_be_bytes(bytes(&mut body)?);
        if !body.is_empty() || !(0..=8).contains(&slot) {
            return Err(invalid());
        }
        if rt.plugins.event(9, a.id, kind, i32::from(slot)) & 1 != 0 {
            a.emit((108, vec![a.inventory.selected_slot()]));
        } else if i16::from(a.inventory.selected_slot()) != slot {
            a.cancel_use();
            rt.blocks.cancel(a.id);
            a.inventory.select(slot)?;
            let equipment = a.inventory.full_equipment(a.id);
            let (left, right) = players.split_at_mut(i);
            let (a, rest) = right.split_first_mut().unwrap();
            a.broadcast(left, vec![equipment.clone()]);
            a.broadcast(rest, vec![equipment]);
        }
        return Ok(true);
    }
    if kind == 41 {
        let op = int(&mut body)?;
        if matches!(op, 4 | 5 | 8) || (matches!(op, 6 | 7) && a.inventory.held(0).is_empty()) {
            bytes::<9>(&mut body)?;
            let sequence = int(&mut body)?;
            if sequence < 0 || !body.is_empty() {
                return Err(invalid());
            }
            if sequence > 0 {
                let mut ack = Vec::new();
                var(&mut ack, sequence);
                a.emit((5, ack));
            }
            refresh(a, rt);
            return Ok(true);
        }
    }
    if a.pending {
        return Ok(false);
    }
    if kind == 26 {
        let target = int(&mut body)?;
        let actor = a.id;
        let pos = a.pos;
        let visible = !a.hidden;
        if let Some(p) = person(players, target).filter(|p| p.id != actor && lobby(p, rt)) {
            let range = pos
                .into_iter()
                .zip(p.pos)
                .map(|(x, y)| (x - y).powi(2))
                .sum::<f64>();
            if visible && !rt.practice.queued(actor) && range <= 16.0 && primary_interaction(body)?
            {
                show(players, i, rt, Page::Duel(target));
            }
            return Ok(true);
        }
        return Ok(false);
    }
    if matches!(kind, 66 | 67) {
        let (hand, seq) = use_sequence(kind, body)?;
        let mut ack = Vec::new();
        var(&mut ack, seq);
        a.emit((5, ack));
        let tick = rt.practice_time;
        if hand == 0 && a.panel.last_use.is_none_or(|t| tick.saturating_sub(t) >= 3) {
            a.panel.last_use = Some(tick);
            let slot = a.inventory.selected_slot() as usize;
            let action = buttons(rt.practice.queued(a.id))[slot].2.clone();
            activate(players, i, rt, action)
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kit_grid_leaves_footer_free() {
        let slots: Vec<_> = (0..14).map(grid_slot).collect();
        assert_eq!(
            slots,
            [10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25]
        );
        for (index, kit) in Kit::ALL.into_iter().enumerate() {
            assert!(grid_slot(index) < 27);
            assert!(Item::from_name(kit_icon(kit)).is_some());
        }
    }

    #[test]
    fn theme_icons_exist_and_navigation_keeps_color() {
        for item in [
            "amethyst_shard",
            "purple_stained_glass_pane",
            "magenta_stained_glass_pane",
            "black_stained_glass_pane",
            "cyan_stained_glass_pane",
            "name_tag",
        ] {
            assert!(Item::from_name(item).is_some(), "{item}");
        }
        assert_eq!(
            icon("diamond_sword", "Ranked").custom_name(),
            Some("§6Ranked")
        );
        assert_eq!(
            icon("iron_sword", "Unranked").custom_name(),
            Some("§bUnranked")
        );
    }
    #[test]
    fn editor_trades_indices_only() {
        let mut draft = Draft::new(Kit::Classic, Some(vec![0; 36]));
        assert_eq!(draft.order, (0..36).collect::<Vec<_>>());
        draft.click(&[0, 0, 36, 0, 0, 0, 0]).unwrap();
        assert!(!draft.inventory().cursor().is_empty());
        draft.click(&[0, 0, 9, 0, 0, 0, 0]).unwrap();
        assert_eq!(draft.selected, Some(27));
        draft.click(&[1, 0, 9, 0, 0, 0, 0]).unwrap();
        assert_eq!((draft.order[0], draft.order[27]), (27, 0));
        assert_eq!(draft.selected, Some(27));
        draft.click(&[2, 0, 36, 0, 0, 0, 0]).unwrap();
        assert_eq!(draft.selected, None);
        let mut inv = Inventory::practice_kit(Kit::Classic);
        let sword = inv.player_slots()[27];
        assert!(inv.apply_layout(&draft.order));
        assert_eq!(inv.player_slots()[0], sword);
    }

    #[test]
    fn lobby_actions_are_separated_from_queue_exit() {
        let labels = |queued| {
            buttons(queued)
                .into_iter()
                .filter(|(item, _, _)| !item.is_empty())
                .map(|(_, label, _)| label)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(false),
            [
                "Unranked",
                "Ranked",
                "Zuschauen",
                "Kit-Editor",
                "Mein Profil"
            ]
        );
        assert_eq!(labels(true), ["Warteschlange verlassen"]);
        assert!(matches!(&buttons(true)[4].2,Run(line) if line=="leave"));
    }

    #[test]
    fn editor_forbids_armor_crafting_offhand_drops_and_keeps_interrupted_swaps() {
        let mut draft = Draft::new(Kit::Classic, None);
        let original = draft.inventory();
        for (slot, button, mode) in [(0, 0, 0), (5, 0, 0), (45, 0, 0), (37, 40, 2), (36, 0, 4)] {
            draft.click(&[0, 0, slot, button, mode, 0, 0]).unwrap();
        }
        assert_eq!(draft.state, 0);
        draft.click(&[0, 0, 36, 1, 2, 0, 0]).unwrap();
        draft.click(&[1, 0, 36, 0, 1, 0, 0]).unwrap();
        draft.click(&[2, 0, 37, 0, 0, 0, 0]).unwrap();
        assert!(draft.selected.is_some());
        let restored = Draft::new(draft.kit, Some(draft.order)).inventory();
        assert!(restored.cursor().is_empty());
        assert_eq!(restored.armor_slots(), original.armor_slots());
        assert_eq!(restored.player_slots()[1], original.player_slots()[28]);
        assert_eq!(restored.player_slots()[28], original.player_slots()[27]);
    }

    #[test]
    fn menu_actions_require_matching_revision_slot_and_mode() {
        let mut screen = Screen::new("Test", 3);
        screen.button(10, "iron_sword", "Test", Run("profile".into()));
        let panel = Panel {
            window: 80,
            state: 3,
            screen: Some(screen),
            ..Default::default()
        };
        let click = [3, 0, 10, 0, 0, 0, 0];
        assert!(matches!(read_click(&click,&panel).unwrap(),Run(c) if c=="profile"));
        for (index, value) in [(0, 2), (2, 29), (3, 2), (4, 1), (4, 2), (4, 4), (4, 5)] {
            let mut bad = click;
            bad[index] = value;
            assert!(matches!(read_click(&bad, &panel).unwrap(), Idle));
        }
        assert!(read_click(&click[..6], &panel).is_err());
    }

    #[test]
    fn interaction_checks_variable_vector_and_hand() {
        assert!(primary_interaction(&[0, 0, 1]).unwrap());
        assert!(!primary_interaction(&[1, 1, 0, 0, 0, 0, 0, 0]).unwrap());
        assert!(primary_interaction(&[0, 4, 0, 0, 0, 0, 0, 1, 0]).unwrap());
        assert!(primary_interaction(&[0, 4, 0, 0, 0, 0, 0, 1]).is_err());
        assert!(primary_interaction(&[0, 0, 0, 1]).is_err());
    }
}
