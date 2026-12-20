#[path = "world_rules.rs"]
mod world_rules;
use obsidian_combat::Config;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::net::IpAddr;
pub use world_rules::{Region, WorldRules};

pub const PRACTICE_WORLDS: [&str; 32] = [
    "practice0",
    "practice1",
    "practice2",
    "practice3",
    "practice4",
    "practice5",
    "practice6",
    "practice7",
    "practice8",
    "practice9",
    "practice10",
    "practice11",
    "practice12",
    "practice13",
    "practice14",
    "practice15",
    "practice16",
    "practice17",
    "practice18",
    "practice19",
    "practice20",
    "practice21",
    "practice22",
    "practice23",
    "practice24",
    "practice25",
    "practice26",
    "practice27",
    "practice28",
    "practice29",
    "practice30",
    "practice31",
];

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PracticeSettings {
    pub enabled: bool,
    pub lobby: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    #[serde(default)]
    pub void: bool,
    pub radius: f64,
    pub pvp: Option<bool>,
    pub reach: Option<f64>,
    pub combat: Option<Config>,
}

#[derive(Clone, Deserialize, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Network {
    pub bind: IpAddr,
    pub online_mode: bool,
    pub compression: i32,
    pub max_players: usize,
    pub packets_per_second: usize,
    pub motd: String,
    pub outbound_kib_per_second: usize,
    pub login_queue: usize,
    pub login_wait_seconds: u64,
    pub reconnect_grace_seconds: u64,
    pub adaptive_delivery: bool,
    pub dashboard_port: u16,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            bind: std::net::Ipv4Addr::LOCALHOST.into(),
            online_mode: false,
            compression: 256,
            max_players: 16,
            packets_per_second: 300,
            motd: "Obsidian".into(),
            outbound_kib_per_second: 2048,
            login_queue: 12,
            login_wait_seconds: 8,
            reconnect_grace_seconds: 20,
            adaptive_delivery: true,
            dashboard_port: 8766,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub worlds: BTreeMap<String, WorldRules>,
    #[serde(default)]
    pub regions: BTreeMap<String, Vec<Region>>,
    #[serde(default = "default_view")]
    pub view_distance: i32,
    #[serde(default)]
    pub operators: Vec<String>,
    #[serde(default)]
    pub local_admin: bool,
    pub port: u16,
    #[serde(default)]
    pub network: Network,
    #[serde(default)]
    pub practice: PracticeSettings,
    pub combat: Config,
    #[serde(default = "reach")]
    pub reach: f64,
    #[serde(default = "enabled")]
    pub pvp: bool,
    #[serde(default)]
    pub instances: BTreeMap<String, Instance>,
}
fn default_view() -> i32 {
    3
}
fn reach() -> f64 {
    3.0
}
fn enabled() -> bool {
    true
}
impl Settings {
    pub fn lobby(&self) -> bool {
        self.practice.enabled && self.practice.lobby
    }

    pub fn rules(&self, name: &str) -> (bool, f64, &Config) {
        (self.world_rules(name).pvp, self.reach, &self.combat)
    }
    pub fn populate(&self, worlds: &mut crate::world::Worlds) -> Result<(), String> {
        for (name, w) in &self.instances {
            if !worlds.contains(name) && !worlds.create(name) || !worlds.set_border(name, w.radius)
            {
                return Err(format!("Invalid world or border: {name}"));
            }
            worlds.set_void(name, w.void);
        }
        Ok(())
    }
    pub fn load() -> Result<Self, String> {
        Self::load_from(&std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?)
    }
    pub fn load_from(s: &str) -> Result<Self, String> {
        let cfg = Self::parse(s)?;
        if cfg.local_admin && std::env::var_os("OBSIDIAN_VELOCITY_SECRET").is_some() {
            return Err("Use local_admin=false with Velocity".into());
        }
        Ok(cfg)
    }
    fn parse(s: &str) -> Result<Self, String> {
        // Accept the original flat profile as well as a grouped knockback table.
        fn normalize(t: &mut toml::Table) -> Result<(), String> {
            let Some(c) = t.get_mut("combat").and_then(toml::Value::as_table_mut) else {
                return Ok(());
            };
            if let Some(v) = c.remove("knockback") {
                let toml::Value::Table(kb) = v else {
                    return Err("Expected knockback table".into());
                };
                for (key, value) in kb {
                    if !matches!(
                        key.as_str(),
                        "horizontal"
                            | "vertical"
                            | "vertical_limit"
                            | "friction"
                            | "friction_horizontal"
                            | "friction_vertical"
                            | "sprint_horizontal"
                            | "sprint_vertical"
                            | "air_horizontal"
                            | "air_vertical"
                            | "attacker_slowdown"
                            | "sprint_reset"
                    ) || c.insert(key.clone(), value).is_some()
                    {
                        return Err(format!("Invalid or duplicate knockback setting {key}"));
                    }
                }
            }
            Ok(())
        }
        let mut table = toml::from_str::<toml::Table>(s).map_err(|e| e.to_string())?;
        normalize(&mut table)?;
        if let Some(instances) = table
            .get_mut("instances")
            .and_then(toml::Value::as_table_mut)
        {
            for (_, instance) in instances.iter_mut() {
                if let Some(t) = instance.as_table_mut() {
                    normalize(t)?
                }
            }
        }
        let mut cfg: Self = toml::Value::Table(table)
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        cfg.validate_world_rules()?;
        let n = &cfg.network;
        if !n.online_mode && !n.bind.is_loopback() {
            return Err("Offline mode requires a loopback address".into());
        }
        if !(2..=12).contains(&cfg.view_distance)
            || !(1..=512).contains(&n.max_players)
            || !(-1..=65536).contains(&n.compression)
            || !(30..=2000).contains(&n.packets_per_second)
            || n.motd.len() > 256
            || n.login_queue > 128
            || !(1..=15).contains(&n.login_wait_seconds)
            || n.reconnect_grace_seconds > 120
            || !(64..=65536).contains(&n.outbound_kib_per_second)
            || cfg.port == 0
        {
            return Err("Invalid network limits".into());
        }
        if cfg.practice.enabled {
            let lobby = cfg.lobby().then_some("lobby");
            for name in PRACTICE_WORLDS.into_iter().chain(lobby) {
                if cfg.instances.contains_key(name) {
                    return Err(format!(
                        "World {name} is reserved while Practice is enabled"
                    ));
                }
            }
            // Arenas are created by the match manager only while in use.
            if cfg.lobby() {
                cfg.instances.insert(
                    "lobby".into(),
                    Instance {
                        void: true,
                        radius: 80.,
                        pvp: Some(false),
                        reach: None,
                        combat: None,
                    },
                );
            }
        }
        cfg.populate(&mut crate::world::Worlds::default())?;
        Self::validate(cfg.combat, cfg.reach)?;
        for (name, instance) in &cfg.instances {
            if instance.reach.is_some() || instance.combat.is_some() {
                Self::validate(
                    instance.combat.unwrap_or(cfg.combat),
                    instance.reach.unwrap_or(cfg.reach),
                )?;
                eprintln!("Ignoring instance combat overrides for {name}: global rules apply.");
            }
        }
        Ok(cfg)
    }
    fn validate(c: Config, reach: f64) -> Result<(), String> {
        if ![
            c.horizontal,
            c.air_horizontal.unwrap_or(c.horizontal),
            c.air_vertical.unwrap_or(c.vertical),
            c.vertical,
            c.vertical_limit,
            c.sprint_horizontal,
            c.sprint_vertical,
        ]
        .into_iter()
        .all(|n| (0.0..=2.0).contains(&n))
            || ![
                c.friction,
                c.friction_horizontal.unwrap_or(c.friction),
                c.friction_vertical.unwrap_or(c.friction),
            ]
            .into_iter()
            .all(|v| (1.0..=10.0).contains(&v))
            || !(0.0..=1.0).contains(&c.attacker_slowdown)
            || !(0.1..=5.0).contains(&c.damage_scale)
            || !(1.0..=5.0).contains(&c.critical_multiplier)
            || c.hurt_resistance_ticks > 100
            || !(0.0..=10.).contains(&c.sharpness_per_level)
            || !(1.0..=6.).contains(&reach)
        {
            return Err("Invalid combat settings".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_knockback() {
        let text = "port=25565\n[combat.knockback]\nair_vertical=0.35\nsprint_reset=false\n[instances.duel]\nradius=64\n[instances.duel.combat.knockback]\nfriction_horizontal=3.0";
        let cfg = Settings::parse(text).unwrap();
        assert_eq!(cfg.combat.air_vertical, Some(0.35));
        assert!(!cfg.combat.sprint_reset);
        assert_eq!(cfg.rules("duel").2.friction_horizontal, None);
        assert!(Settings::parse(&text.replace("3.0", "0.0")).is_err());
    }
    #[test]
    fn instances() {
        let cfg=Settings::parse("port=25565\n[combat]\n[instances.spawn]\nradius=32\npvp=false\n[instances.spawn.combat]\nhorizontal=0.25").unwrap();
        assert!(cfg.rules("world").0);
        assert!(!cfg.rules("spawn").0);
        assert_eq!(cfg.rules("spawn").2.horizontal, cfg.combat.horizontal);
        assert!(Settings::parse("port=25565\n[combat]\n[instances.spawn]\nradius=0").is_err());
    }
    #[test]
    fn safe_defaults() {
        let cfg = Settings::parse("port=25565\n[combat]").unwrap();
        assert!(!cfg.practice.enabled);
        assert!(cfg.instances.is_empty());
        assert!(cfg.network.bind.is_loopback());
        assert_eq!(cfg.network.max_players, 16);
    }
    #[test]
    fn practice_names_are_reserved_without_allocating_idle_worlds() {
        let cfg = Settings::parse("port=25565\n[combat]\n[practice]\nenabled=true").unwrap();
        assert!(cfg.practice.enabled);
        assert!(!cfg.lobby());
        assert!(!cfg.instances.contains_key("lobby"));
        let mut worlds = crate::world::Worlds::default();
        cfg.populate(&mut worlds).unwrap();
        cfg.populate(&mut worlds).unwrap();
        for (index, name) in PRACTICE_WORLDS.iter().enumerate() {
            assert_eq!(*name, format!("practice{index}"));
            assert!(!worlds.contains(name));
            assert!(!cfg.instances.contains_key(*name));
            assert!(
                Settings::parse(&format!(
                    "port=25565\n[combat]\n[practice]\nenabled=true\n[instances.{name}]\nradius=48"
                ))
                .is_err()
            );
        }
    }
    #[test]
    fn practice_lobby_requires_both_flags_and_reserves_its_name() {
        let config = "port=25565\n[combat]\n[practice]\nenabled=true\nlobby=true";
        let cfg = Settings::parse(config).unwrap();
        assert!(cfg.lobby());
        let mut worlds = crate::world::Worlds::default();
        cfg.populate(&mut worlds).unwrap();
        assert!(worlds.is_void("lobby"));
        assert_eq!(worlds.radius("lobby"), 80.);
        assert!(!cfg.rules("lobby").0);
        let custom = format!("{config}\n[instances.lobby]\nradius=40");
        assert!(Settings::parse(&custom).is_err());
        for flag in ["enabled", "lobby"] {
            let cfg =
                Settings::parse(&custom.replace(&format!("{flag}=true"), &format!("{flag}=false")))
                    .unwrap();
            assert!(!cfg.lobby());
            assert_eq!(cfg.instances["lobby"].radius, 40.);
        }
    }
    #[test]
    fn practice_reserves_names_only_when_enabled() {
        let config =
            "port=25565\n[combat]\n[instances.practice1]\nradius=32\n[practice]\nenabled=true";
        assert!(Settings::parse(config).is_err());
        let cfg = Settings::parse(&config.replace("true", "false")).unwrap();
        assert_eq!(cfg.instances.len(), 1);
        assert_eq!(cfg.instances["practice1"].radius, 32.);
        assert!(Settings::parse("port=25565\n[combat]\n[practice]\nenable=true").is_err());
    }
    #[test]
    fn validation() {
        assert!(Settings::parse("port=25565\n[network]\nmax_players=512\n[combat]").is_ok());
        for setting in [
            "bind='0.0.0.0'",
            "bind='::'",
            "max_players=0",
            "max_players=513",
            "compression=-2",
            "packets_per_second=0",
        ] {
            assert!(
                Settings::parse(&format!("port=25565\n[network]\n{setting}\n[combat]")).is_err()
            )
        }
        assert!(Settings::parse("port=25565\n[combat]\nfriction=nan").is_err())
    }
}
