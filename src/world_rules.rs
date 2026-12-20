use super::Settings;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Weather {
    #[default]
    Clear,
    Rain,
    Thunder,
}
impl Weather {
    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Thunder => "thunder",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorldRules {
    pub pvp: bool,
    pub hunger: bool,
    pub fall_damage: bool,
    pub damage: bool,
    pub environment_damage: bool,
    pub natural_regeneration: bool,
    pub block_breaking: bool,
    pub block_placing: bool,
    pub item_dropping: bool,
    pub player_collision: bool,
    pub weather: Weather,
    pub time: i64,
    pub daylight_cycle: bool,
    pub physics: bool,
    pub view_distance: i32,
    pub auto_restore: bool,
}
impl Default for WorldRules {
    fn default() -> Self {
        Self {
            pvp: true,
            hunger: true,
            fall_damage: true,
            damage: true,
            environment_damage: true,
            natural_regeneration: true,
            block_breaking: true,
            block_placing: true,
            item_dropping: true,
            player_collision: true,
            weather: Weather::Clear,
            time: 6000,
            daylight_cycle: true,
            physics: true,
            view_distance: 0,
            auto_restore: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub min: [i32; 3],
    pub max: [i32; 3],
}
impl Region {
    pub fn contains(self, cell: [i32; 3]) -> bool {
        (0..3).all(|i| (self.min[i]..=self.max[i]).contains(&cell[i]))
    }
}

impl Settings {
    pub fn world_rules(&self, world: &str) -> WorldRules {
        let mut rules = self.worlds.get(world).copied().unwrap_or_default();
        if rules.view_distance == 0 {
            rules.view_distance = self.view_distance;
        }
        rules.pvp &= self.pvp
            && self
                .instances
                .get(world)
                .and_then(|i| i.pvp)
                .unwrap_or(true);
        if world == "spawn" {
            rules.block_breaking = false;
            rules.block_placing = false;
        }
        if self.lobby() && world == "lobby" {
            rules.hunger = false;
            rules.damage = false;
            rules.item_dropping = false;
            rules.block_breaking = false;
            rules.block_placing = false;
            rules.player_collision = false;
            if !self.worlds.contains_key(world) {
                rules.daylight_cycle = false;
                rules.physics = false;
            }
        }
        rules.pvp &= rules.damage;
        rules.fall_damage &= rules.damage;
        rules.environment_damage &= rules.damage;
        rules
    }
    pub fn protected(&self, world: &str, cell: [i32; 3]) -> bool {
        self.regions
            .get(world)
            .is_some_and(|v| v.iter().any(|r| r.contains(cell)))
    }
    pub fn region_rules(&self) -> BTreeMap<String, Vec<Region>> {
        self.regions.clone()
    }
    pub(super) fn validate_world_rules(&self) -> Result<(), String> {
        for (world, r) in &self.worlds {
            if !(0..24000).contains(&r.time)
                || !(r.view_distance == 0 || (2..=12).contains(&r.view_distance))
            {
                return Err(format!("Invalid time or view_distance for {world}"));
            }
        }
        for (world, list) in &self.regions {
            if list.len() > 128 || list.iter().any(|r| !r.contains(r.max)) {
                return Err(format!(
                    "Invalid region bounds or too many regions for {world}"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lobby_protects_vitals_and_inherits_view() {
        let cfg=Settings::parse("port=25565\nview_distance=6\n[combat]\n[practice]\nenabled=true\nlobby=true\n[worlds.lobby]\nweather='rain'").unwrap();
        let r = cfg.world_rules("lobby");
        assert!(
            !r.damage
                && !r.hunger
                && !r.pvp
                && !r.player_collision
                && !r.fall_damage
                && !r.item_dropping
        );
        assert_eq!(r.view_distance, 6);
        assert_eq!(r.weather, Weather::Rain);
        assert!(cfg.world_rules("practice1").hunger);
    }
    #[test]
    fn rules_and_inclusive_regions() {
        let cfg=Settings::parse("port=25565\n[combat]\n[worlds.hub]\ndamage=false\nview_distance=4\n[[regions.hub]]\nmin=[-5,64,-5]\nmax=[5,99,5]").unwrap();
        assert!(cfg.protected("hub", [5, 99, -5]));
        assert!(!cfg.protected("hub", [6, 99, -5]));
        assert!(!cfg.world_rules("hub").pvp);
        assert!(Settings::parse("port=25565\n[combat]\n[worlds.hub]\ntime=24000").is_err());
    }
}
