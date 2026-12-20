use obsidian_combat::Config;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::net::IpAddr;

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
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default = "default_view")]
    pub view_distance: i32,
    #[serde(default)]
    pub operators: Vec<String>,
    #[serde(default)]
    pub local_admin: bool,
    pub port: u16,
    #[serde(default)]
    pub network: Network,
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
    pub fn rules(&self, name: &str) -> (bool, f64, &Config) {
        let w = self.instances.get(name);
        (
            self.pvp && w.and_then(|w| w.pvp).unwrap_or(true),
            w.and_then(|w| w.reach).unwrap_or(self.reach),
            w.and_then(|w| w.combat.as_ref()).unwrap_or(&self.combat),
        )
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
        let cfg =
            Self::parse(&std::fs::read_to_string("obsidian.toml").map_err(|e| e.to_string())?)?;
        if cfg.local_admin && std::env::var_os("OBSIDIAN_VELOCITY_SECRET").is_some() {
            return Err("Use local_admin=false with Velocity".into());
        }
        Ok(cfg)
    }
    fn parse(s: &str) -> Result<Self, String> {
        let cfg: Self = toml::from_str(s).map_err(|e| e.to_string())?;
        let n = &cfg.network;
        if !n.online_mode && !n.bind.is_loopback() {
            return Err("Offline mode requires a loopback address".into());
        }
        if !(2..=12).contains(&cfg.view_distance)
            || !(1..=64).contains(&n.max_players)
            || !(-1..=65536).contains(&n.compression)
            || !(30..=2000).contains(&n.packets_per_second)
            || n.motd.len() > 256
            || cfg.port == 0
        {
            return Err("Invalid network limits".into());
        }
        cfg.populate(&mut crate::world::Worlds::default())?;
        Self::validate(cfg.combat, cfg.reach)?;
        for name in cfg.instances.keys() {
            let (_, reach, c) = cfg.rules(name);
            Self::validate(*c, reach)?;
        }
        Ok(cfg)
    }
    fn validate(c: Config, reach: f64) -> Result<(), String> {
        if ![
            c.horizontal,
            c.vertical,
            c.vertical_limit,
            c.sprint_horizontal,
            c.sprint_vertical,
        ]
        .into_iter()
        .all(|n| (0.0..=2.0).contains(&n))
            || !(1.0..=10.0).contains(&c.friction)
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
    fn instances() {
        let cfg=Settings::parse("port=25565\n[combat]\n[instances.spawn]\nradius=32\npvp=false\n[instances.spawn.combat]\nhorizontal=0.25").unwrap();
        assert!(cfg.rules("world").0);
        assert!(!cfg.rules("spawn").0);
        assert_eq!(cfg.rules("spawn").2.horizontal, 0.25);
        assert!(Settings::parse("port=25565\n[combat]\n[instances.spawn]\nradius=0").is_err());
    }
    #[test]
    fn safe_defaults() {
        let cfg = Settings::parse("port=25565\n[combat]").unwrap();
        assert!(cfg.network.bind.is_loopback());
        assert_eq!(cfg.network.max_players, 16);
    }
    #[test]
    fn validation() {
        for setting in [
            "bind='0.0.0.0'",
            "bind='::'",
            "max_players=0",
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
