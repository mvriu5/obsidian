//! Personal menus dispatch the same commands as chat, including eligibility checks.
use super::*;

pub(super) fn profile(a: &Player, rt: &Runtime) -> Screen {
    let mut s = Screen::new(&format!("Profil • {}", a.name), 5);
    let key = a.key();
    if let Some(db) = rt.ratings.as_ref() {
        for (i, kit) in Kit::ALL.into_iter().enumerate() {
            let name = kit.name();
            let elo = db.elo(&key, kit);
            s.button(
                grid_slot(i),
                kit_icon(kit),
                &format!("{name} • {elo} Elo • Rangliste"),
                Run(format!("top {name}")),
            );
        }
    } else {
        s.button(13, "paper", "Wertungen nicht verfügbar", Idle);
    }
    s.button(31, "paper", "Entwicklung • 30 Tage", Run("trend".into()));
    s.button(30, "book", "Alle Statistiken", Run("profile".into()));
    s.button(32, "clock", "Verlauf", Run("history".into()));
    s.button(38, "player_head", "Freunde", Go(Page::Friends(false, 0)));
    s.button(40, "writable_book", "Letzter Kampf", Go(Page::Result));
    s.button(42, "comparator", "Einstellungen", Go(Page::Settings));
    s
}

pub(super) fn settings(a: &Player) -> Screen {
    let mut s = Screen::new("Einstellungen", 5);
    let prefs = &a.social;
    for (i, (field, title, enabled)) in [
        ("particles", "Partikel", prefs.particles),
        ("scoreboard", "Scoreboard", prefs.scoreboard),
        ("requests", "Anfragen", prefs.requests),
        ("portals", "Portale", prefs.portals),
        ("messages", "Privatnachrichten", prefs.messages),
        ("hide", "Spieler sichtbar", !a.hidden),
    ]
    .into_iter()
    .enumerate()
    {
        let (icon, state, next) = if enabled {
            ("lime_dye", "an", "off")
        } else {
            ("gray_dye", "aus", "on")
        };
        let line = if field == "hide" {
            "hide".to_owned()
        } else {
            format!("settings {field} {next}")
        };
        s.button(
            10 + i,
            icon,
            &format!("{title} • {state}"),
            Action::Update(line, Page::Settings),
        );
    }
    for (i, (name, title, icon)) in [
        ("none", "Ohne", "barrier"),
        ("hearts", "Herzen", "red_dye"),
        ("portal", "Portal", "ender_pearl"),
        ("spark", "Funken", "firework_star"),
        ("cloud", "Wolke", "feather"),
    ]
    .into_iter()
    .enumerate()
    {
        let status = if prefs.effect == name {
            " • aktiv"
        } else {
            ""
        };
        s.button(
            29 + i,
            icon,
            &format!("Effekt • {title}{status}"),
            Action::Update(format!("effect {name}"), Page::Settings),
        );
    }
    for (i, (name, label, item)) in [
        ("none", "Ohne", "barrier"),
        ("star", "Stern", "nether_star"),
        ("moon", "Mond", "clock"),
        ("gem", "Kristall", "amethyst_shard"),
        ("heart", "Herz", "apple"),
    ]
    .into_iter()
    .enumerate()
    {
        let state = if name == prefs.badge {
            " • aktiv"
        } else {
            ""
        };
        s.button(
            20 + i,
            item,
            &format!("Namensschild • {label}{state}"),
            Action::Update(format!("tag {name}"), Page::Settings),
        );
    }
    s.button(40, "book", "Mein Profil", Go(Page::Profile));
    s
}

pub(super) fn friends(a: &Player, players: &[Player], incoming: bool, page: usize) -> Screen {
    let list = if incoming {
        social::invites(a)
    } else {
        social::friends(a)
    };
    let title = if incoming { "Anfragen" } else { "Freunde" };
    let mut s = Screen::new(&format!("{title} • {}", list.len()), 6);
    let page = page.min(list.len().saturating_sub(1) / 45);
    let start = page * 45;
    for (i, name) in list.iter().skip(start).take(45).enumerate() {
        let online = players
            .iter()
            .any(|p| p.ready && !p.closed && p.name.eq_ignore_ascii_case(name));
        let status = if online { "online" } else { "offline" };
        s.button(
            i,
            if online { "player_head" } else { "gray_dye" },
            &format!("{name} • {status}"),
            Action::Contact(name.to_owned(), incoming),
        );
    }
    if list.is_empty() {
        s.button(
            22,
            "paper",
            if incoming {
                "Keine offenen Anfragen"
            } else {
                "Noch keine Freunde"
            },
            Idle,
        );
    }
    if page > 0 {
        s.button(46, "arrow", "Zurück", Go(Page::Friends(incoming, page - 1)))
    }
    if start + 45 < list.len() {
        s.button(52, "arrow", "Weiter", Go(Page::Friends(incoming, page + 1)))
    }
    s.button(
        48,
        "lime_dye",
        "Freund hinzufügen",
        Go(Page::People(Picker::Add, 0)),
    );
    s.button(
        50,
        if incoming { "player_head" } else { "paper" },
        if incoming { "Freunde" } else { "Anfragen" },
        Go(Page::Friends(!incoming, 0)),
    );
    s
}

pub(super) fn contact(players: &[Player], name: &str, incoming: bool) -> Screen {
    let mut s = Screen::new(name, 4);
    s.button(27, "arrow", "Zurück", Go(Page::Friends(incoming, 0)));
    s.button(13, "player_head", name, Idle);
    if incoming {
        s.button(
            11,
            "lime_dye",
            "Annehmen",
            Action::Update(format!("friend accept {name}"), Page::Friends(true, 0)),
        );
        s.button(
            15,
            "red_dye",
            "Ablehnen",
            Action::Update(format!("friend deny {name}"), Page::Friends(true, 0)),
        );
    } else {
        if let Some(p) = players
            .iter()
            .find(|p| p.ready && !p.closed && p.name.eq_ignore_ascii_case(name))
        {
            s.button(11, "iron_sword", "Duell", Go(Page::Duel(p.id)));
            s.button(
                15,
                "cake",
                "Zur Party einladen",
                Target(p.id, format!("party invite {name}")),
            );
        }
        s.button(
            31,
            "red_dye",
            "Freund entfernen",
            Action::Update(format!("friend remove {name}"), Page::Friends(false, 0)),
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn friend_actions_use_the_displayed_name() {
        let screen = contact(&[], "Alex", true);
        assert!(matches!(&screen.entries[11].1,Action::Update(cmd,_) if cmd=="friend accept Alex"));
        assert!(matches!(&screen.entries[15].1,Action::Update(cmd,_) if cmd=="friend deny Alex"));
        let screen = contact(&[], "Alex", false);
        assert!(matches!(screen.entries[11].1, Idle));
        assert!(matches!(&screen.entries[31].1,Action::Update(cmd,_) if cmd=="friend remove Alex"));
    }
}
