//! The report is captured before a match inventory is replaced. Screens only
//! copy stacks for display and never hand a stack back to the click handler.
use super::*;

#[derive(Clone)]
pub(crate) struct Report {
    pub kit: Kit,
    pub ranked: bool,
    pub seconds: u64,
    pub sides: [Side; 2],
}

#[derive(Clone)]
pub(crate) struct Side {
    pub name: String,
    pub inventory: Inventory,
    pub kills: u32,
    pub hits: u32,
    pub misses: u32,
    pub damage: f32,
    pub longest_combo: u32,
    pub pots: u32,
    pub hearts: f32,
    pub elo: i32,
}

impl Side {
    fn accuracy(&self) -> f64 {
        let swings = f64::from(self.hits) + f64::from(self.misses);
        100. * f64::from(self.hits) / swings.max(1.)
    }
}

impl Report {
    fn footer(&self, s: &mut Screen) {
        let cmd = if self.ranked { "queue ranked" } else { "queue" };
        let name = self.kit.name();
        s.button(
            47,
            "totem_of_undying",
            "Revanche anfragen",
            Run("rematch".into()),
        );
        s.button(
            51,
            kit_icon(self.kit),
            &format!("Erneut suchen • {name}"),
            Run(format!("{cmd} {name}")),
        );
    }

    pub(super) fn overview(&self) -> Screen {
        let mode = if self.ranked { "Ranked" } else { "Unranked" };
        let mut s = Screen::new(&format!("{mode} • {}", self.kit.name()), 6);
        s.button(
            4,
            "clock",
            &format!("Dauer • {}:{:02}", self.seconds / 60, self.seconds % 60),
            Idle,
        );
        for (row, label) in ["Angriffe", "Kampf", "Zustand", "Inventare"]
            .into_iter()
            .enumerate()
        {
            s.button(13 + row * 9, "gray_stained_glass_pane", label, Idle);
        }
        for (index, side) in self.sides.iter().enumerate() {
            let col = 1 + index * 4;
            let name = &side.name;
            let inv = Go(Page::Inspect(index));
            s.button(
                col + 1,
                "player_head",
                &format!("{name} • Inventar öffnen"),
                inv.clone(),
            );
            let stats = [
                ("iron_sword", format!("Treffer • {}", side.hits)),
                ("arrow", format!("Fehlschläge • {}", side.misses)),
                ("target", format!("Genauigkeit • {:.1} %", side.accuracy())),
                ("skeleton_skull", format!("Kills • {}", side.kills)),
                (
                    "blaze_rod",
                    format!("Längste Combo • {}", side.longest_combo),
                ),
                ("diamond_sword", format!("Schaden • {:.1}", side.damage)),
                ("red_dye", format!("Herzen • {:.1}", side.hearts.max(0.))),
                ("splash_potion", format!("Tränke • {}", side.pots)),
                (
                    "iron_chestplate",
                    format!("Rüstung • {} / 20", side.inventory.armor()),
                ),
            ];
            for (j, (item, label)) in stats.into_iter().enumerate() {
                s.button(
                    col + 9 * (1 + j / 3) + j % 3,
                    item,
                    &format!("{name} • {label}"),
                    Idle,
                );
            }
            s.button(
                36 + col,
                "gold_ingot",
                &format!("{name} • Elo {:+}", side.elo),
                Idle,
            );
            s.button(37 + col, "chest", &format!("Inventar • {name}"), inv);
        }
        s.button(49, "book", "Mein Profil", Go(Page::Profile));
        self.footer(&mut s);
        s
    }

    pub(super) fn inspect(&self, index: usize) -> Screen {
        let side = &self.sides[index];
        let other = 1 - index;
        let mut s = Screen::new(&format!("Inventar • {}", side.name), 6);
        for (slot, &stack) in side
            .inventory
            .player_slots()
            .iter()
            .chain(side.inventory.armor_slots())
            .enumerate()
        {
            s.entries[slot] = (stack, Idle);
        }
        s.entries[40] = (side.inventory.held(1), Idle);
        s.entries[41] = (side.inventory.cursor(), Idle);
        s.button(
            43,
            "red_dye",
            &format!("{:.1} Herzen", side.hearts.max(0.)),
            Idle,
        );
        s.button(
            44,
            "splash_potion",
            &format!("Tränke • {}", side.pots),
            Idle,
        );
        s.button(45, "arrow", "Zurück zum Vergleich", Go(Page::Result));
        s.button(
            49,
            "player_head",
            &format!("Zu {}", self.sides[other].name),
            Go(Page::Inspect(other)),
        );
        self.footer(&mut s);
        s
    }
}

pub(super) fn result(report: Option<&Report>) -> Screen {
    if let Some(report) = report {
        return report.overview();
    }
    let mut s = Screen::new("Letzter Kampf", 3);
    s.button(13, "paper", "Noch kein Kampf in dieser Sitzung", Idle);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report {
        let side = Side {
            name: "Alex".into(),
            inventory: Inventory::practice_kit(Kit::Classic),
            kills: 1,
            hits: 3,
            misses: 1,
            damage: 16.5,
            longest_combo: 2,
            pots: 3,
            hearts: 4.,
            elo: 12,
        };
        let mut other = side.clone();
        other.name = "Blake".into();
        other.elo = -12;
        other.inventory = Inventory::default();
        Report {
            kit: Kit::Classic,
            ranked: true,
            seconds: 127,
            sides: [side, other],
        }
    }
    #[test]
    fn report_shows_both_sides_and_preserves_mode() {
        let mut report = report();
        let s = report.overview();
        assert_eq!(s.entries[4].0.custom_name(), Some("§eDauer • 2:07"));
        assert!(s.entries[12].0.custom_name().unwrap().ends_with("75.0 %"));
        assert!(s.entries[41].0.custom_name().unwrap().ends_with("-12"));
        assert!(matches!(s.entries[2].1, Go(Page::Inspect(0))));
        assert!(matches!(s.entries[6].1, Go(Page::Inspect(1))));
        assert!(matches!(&s.entries[51].1,Run(cmd) if cmd=="queue ranked classic"));
        report.ranked = false;
        report.sides[0].hits = 0;
        report.sides[0].misses = 0;
        assert_eq!(report.sides[0].accuracy(), 0.);
        assert!(matches!(&report.overview().entries[51].1,Run(cmd) if cmd=="queue classic"));
    }
    #[test]
    fn inspect_is_read_only_including_armor_hotbar_and_cursor() {
        let mut report = report();
        *report.sides[0].inventory.cursor_mut() = Stack::new(Item::Stone, 12);
        let s = report.inspect(0);
        assert!(s.entries[..42].iter().all(|(_, a)| matches!(a, Idle)));
        assert_eq!(s.entries[27].0, report.sides[0].inventory.held(0));
        assert_eq!(s.entries[36].0, report.sides[0].inventory.armor_slots()[0]);
        assert_eq!(s.entries[41].0.count, 12);
        assert!(matches!(s.entries[49].1, Go(Page::Inspect(1))));
        assert!(
            report.inspect(1).entries[..42]
                .iter()
                .all(|(item, _)| item.is_empty())
        );
    }
}
