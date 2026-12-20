//! Clientbound commands, Java protocol 779. The server independently checks
//! permissions and numeric ranges when it receives a command.
use crate::wire::{Packet, string, var};

const PUBLIC: &[&str] = &[
    "stats",
    "ping",
    "help",
    "version",
    "report",
    "report <args>",
];
const ADMIN: &[&str] = &[
    "staff",
    "staff <args>",
    "reports",
    "reports <args>",
    "performance",
    "worlds",
    "entities",
    "plugins",
    "debug movement",
    "debug damage",
    "debug packets",
    "reload",
    "rollback",
    "alerts",
    "combat",
    "combat profile legacy",
    "combat profile default",
    "combat knockback horizontal <value>",
    "combat knockback vertical <value>",
    "combat knockback sprint <value>",
    "combat knockback air_horizontal <value>",
    "combat knockback air_vertical <value>",
    "combat knockback vertical_limit <value>",
    "combat knockback sprint_vertical <value>",
    "combat knockback friction_horizontal <value>",
    "combat knockback friction_vertical <value>",
    "combat knockback attacker_slowdown <value>",
    "combat knockback sprint_reset true",
    "combat knockback sprint_reset false",
    "combat reach <value>",
    "combat debug",
    "hitbox debug",
];

#[derive(Default)]
struct Node<'a> {
    name: &'a str,
    executable: bool,
    children: Vec<usize>,
}

pub(crate) fn direct(name: &str, practice: bool) -> bool {
    PUBLIC.contains(&name) || (practice && crate::arena::practice::COMMANDS.contains(&name))
}
pub(crate) fn reserved(name: &str) -> bool {
    direct(name, true)
        || ADMIN
            .iter()
            .any(|path| path.split_ascii_whitespace().next() == Some(name))
}
pub fn tree(admin: bool, plugin: &[String], grants: &[String]) -> Packet {
    let mut nodes = vec![Node::default()];
    let extra = ADMIN.iter().filter(|path| {
        let permission = match path.split_ascii_whitespace().next().unwrap() {
            "reports" | "alerts" => "staff",
            "rollback" => "reload",
            other => other,
        };
        admin || grants.iter().any(|g| g == permission)
    });
    let args: Vec<_> = plugin.iter().map(|name| format!("{name} <args>")).collect();
    for (prefix, path) in PUBLIC
        .iter()
        .chain(extra)
        .copied()
        .chain(plugin.iter().map(String::as_str))
        .chain(args.iter().map(String::as_str))
        .map(|path| (Some("obsidian"), path))
        .chain(
            PUBLIC
                .iter()
                .copied()
                .chain(plugin.iter().map(String::as_str))
                .chain(args.iter().map(String::as_str))
                .filter(|path| direct(path.split_ascii_whitespace().next().unwrap_or(""), true))
                .map(|path| (None, path)),
        )
    {
        let mut current = 0;
        for name in prefix.into_iter().chain(path.split_ascii_whitespace()) {
            current = match nodes[current]
                .children
                .iter()
                .copied()
                .find(|&i| nodes[i].name == name)
            {
                Some(i) => i,
                None => {
                    let i = nodes.len();
                    nodes.push(Node {
                        name,
                        ..Node::default()
                    });
                    nodes[current].children.push(i);
                    i
                }
            };
        }
        nodes[current].executable = true;
    }
    let mut data = Vec::new();
    var(&mut data, nodes.len() as i32);
    for node in nodes {
        let kind = match node.name {
            "" => 0,
            token if token.starts_with('<') => 2,
            _ => 1,
        };
        data.push(kind | if node.executable { 4 } else { 0 });
        var(&mut data, node.children.len() as i32);
        for child in node.children {
            var(&mut data, child as i32);
        }
        if kind == 0 {
            continue;
        }
        string(&mut data, node.name.trim_matches(['<', '>']));
        if node.name == "<value>" {
            data.extend([11, 0]);
        } else if node.name == "<args>" {
            var(&mut data, 20);
        }
    }
    var(&mut data, 0);
    (17, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{bytes, int, text};

    #[test]
    fn role_paths_and_nested_plugin_suggestions() {
        let (_, packet) = tree(
            false,
            &["stage".into(), "stage open".into()],
            &["reload".into()],
        );
        let has = |word: &[u8]| packet.windows(word.len()).any(|w| w == word);
        assert!(has(b"open") && has(b"rollback"));
        assert!(!has(b"combat"));
        assert!(reserved("rollback") && reserved("reports") && reserved("duel"));
        assert!(!reserved("stage"));
    }

    #[test]
    fn advertised_paths_respect_permissions_and_optional_arguments() {
        for admin in [false, true] {
            let (id, packet) = tree(admin, &["welcome".into(), "duel".into()], &[]);
            assert_eq!(id, 17);
            let mut r = packet.as_slice();
            let count = int(&mut r).unwrap() as usize;
            let mut paths = vec![String::new(); count];
            let mut executable = Vec::new();
            for i in 0..count {
                let [flags] = bytes(&mut r).unwrap();
                let children: Vec<_> = (0..int(&mut r).unwrap())
                    .map(|_| int(&mut r).unwrap() as usize)
                    .collect();
                if i == 0 {
                    assert_eq!(flags, 0);
                    assert!(children.contains(&1));
                } else {
                    let mut name = text(&mut r, 64).unwrap();
                    if flags & 3 == 2 {
                        match int(&mut r).unwrap() {
                            11 => assert_eq!(bytes::<1>(&mut r).unwrap(), [0]),
                            20 => assert_eq!(name, "args"),
                            _ => panic!("unexpected argument type"),
                        }
                        name = format!("<{name}>");
                    }
                    paths[i].push_str(&name);
                    if flags & 4 != 0 {
                        executable.push(paths[i].clone());
                    }
                }
                for child in children {
                    assert!(child > i && child < count);
                    if i != 0 {
                        paths[child] = format!("{} ", paths[i]);
                    }
                }
            }
            assert_eq!(r, [0]);
            let mut expected = PUBLIC
                .iter()
                .chain(if admin { ADMIN } else { &[] })
                .map(|s| format!("obsidian {s}"))
                .collect::<Vec<_>>();
            expected.extend([
                "obsidian welcome".to_owned(),
                "obsidian welcome <args>".to_owned(),
            ]);
            expected.extend(PUBLIC.iter().map(|n| n.to_string()));
            expected.extend(
                [
                    "duel",
                    "duel <args>",
                    "obsidian duel",
                    "obsidian duel <args>",
                ]
                .map(str::to_string),
            );
            expected.sort();
            executable.sort();
            assert_eq!(executable, expected);
        }
    }
}
