//! Explicit grants and transitive denials for core staff and plugin capabilities.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Policy {
    roles: BTreeMap<String, Role>,
    players: BTreeMap<String, Vec<String>>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Role {
    inherits: Vec<String>,
    allow: Vec<String>,
    deny: Vec<String>,
}
#[derive(Default)]
struct Effective {
    allow: BTreeSet<String>,
    deny: BTreeSet<String>,
}
impl Effective {
    fn merge(&mut self, other: &Self) {
        self.allow.extend(other.allow.iter().cloned());
        self.deny.extend(other.deny.iter().cloned());
    }
}

fn valid_node(node: &str) -> bool {
    matches!(
        node,
        "staff"
            | "performance"
            | "worlds"
            | "entities"
            | "plugins"
            | "debug"
            | "reload"
            | "combat"
            | "hitbox"
    ) || (node.starts_with("plugin.")
        && node.len() <= 128
        && node.split('.').count() >= 3
        && node.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        }))
}

fn expand(
    name: &str,
    policy: &Policy,
    stack: &mut BTreeSet<String>,
    cache: &mut BTreeMap<String, Effective>,
) -> Result<(), String> {
    if cache.contains_key(name) {
        return Ok(());
    }
    if !stack.insert(name.to_owned()) {
        return Err(format!("Zyklische Vererbung in Rolle {name}"));
    }
    let role = policy
        .roles
        .get(name)
        .ok_or_else(|| format!("Unbekannte Rolle {name}"))?;
    let mut grants = Effective::default();
    for parent in &role.inherits {
        expand(parent, policy, stack, cache)?;
        grants.merge(&cache[parent]);
    }
    for node in role.allow.iter().chain(&role.deny) {
        if !valid_node(node) {
            return Err(format!("Ungültiges Recht {node} in Rolle {name}"));
        }
    }
    grants.allow.extend(role.allow.iter().cloned());
    grants.deny.extend(role.deny.iter().cloned());
    stack.remove(name);
    cache.insert(name.to_owned(), grants);
    Ok(())
}

#[derive(Default)]
pub(crate) struct Permissions(BTreeMap<String, Vec<String>>);
impl Permissions {
    pub(crate) fn load() -> Result<Self, String> {
        match std::fs::read_to_string("permissions.toml") {
            Ok(raw) => Self::parse(&raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.len() > 256 * 1024 {
            return Err("permissions.toml zu groß".into());
        }
        let policy: Policy = toml::from_str(raw).map_err(|e| format!("permissions.toml: {e}"))?;
        if policy.roles.len() > 64 {
            return Err("Maximal 64 Rollen".into());
        }
        let mut resolved = BTreeMap::new();
        for name in policy.roles.keys() {
            if name.is_empty()
                || name.len() > 48
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                return Err("Ungültiger Rollenname".into());
            }
            expand(name, &policy, &mut BTreeSet::new(), &mut resolved)?;
        }
        let mut users = BTreeMap::new();
        let mut total = 0;
        for (name, roles) in policy.players {
            if !(1..=16).contains(&name.len())
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err("Ungültiger Spielername".into());
            }
            let mut grants = Effective::default();
            for role in roles {
                grants.merge(
                    resolved
                        .get(&role)
                        .ok_or_else(|| format!("Unbekannte Rolle {role} für {name}"))?,
                );
            }
            let allowed: Vec<_> = grants.allow.difference(&grants.deny).cloned().collect();
            total += allowed.len();
            if total > 65536 {
                return Err("Zu viele effektive Berechtigungen".into());
            }
            if users.insert(name.to_ascii_lowercase(), allowed).is_some() {
                return Err(format!("Mehrdeutige Rollenzuordnung für {name}"));
            }
        }
        Ok(Self(users))
    }
    pub(crate) fn nodes(&self, name: &str) -> &[String] {
        if self.0.is_empty() {
            return &[];
        }
        self.0
            .get(&name.to_ascii_lowercase())
            .map_or(&[], Vec::as_slice)
    }
    pub(crate) fn allows(&self, name: &str, node: &str) -> bool {
        self.nodes(name)
            .binary_search_by(|v| v.as_str().cmp(node))
            .is_ok()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diamonds_and_multiple_assignments_deny_first() {
        let acl = Permissions::parse(
            r#"
[roles.base]
allow=["performance","staff","plugin.arena.view"]
[roles.a]
inherits=["base"]
deny=["performance"]
[roles.b]
inherits=["base"]
allow=["worlds"]
[roles.mod]
inherits=["a","b"]
allow=["performance"]
[players]
Alex=["mod","b"]
"#,
        )
        .unwrap();
        assert_eq!(acl.nodes("alex"), ["plugin.arena.view", "staff", "worlds"]);
        assert!(!acl.allows("Alex", "performance"));
        assert!(!acl.allows("Steve", "staff"));
    }
    #[test]
    fn broken_policy_is_rejected_as_a_unit() {
        for doc in [
            "[roles.a]\ninherits=['a']",
            "[roles.a]\ninherits=['b']\n[roles.b]\ninherits=['a']",
            "[players]\nAlex=['xyz']",
            "[roles.a]\nallow=['*']",
            "[players]\nAlex=[]\nalex=[]",
            "[roles.a]\nallow=['plugin..read']",
            "[roles.a]\ndeny=['admin']",
        ] {
            assert!(Permissions::parse(doc).is_err());
        }
    }
}
