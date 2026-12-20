//! Deterministic PvP calculations. The server validates hits and applies armor,
//! potions, velocity synchronization and sprint reset.

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub damage_scale: f32,
    pub critical_multiplier: f32,
    pub sharpness_per_level: f32,
    pub horizontal: f64,
    pub vertical: f64,
    pub vertical_limit: f64,
    pub friction: f64,
    pub friction_horizontal: Option<f64>,
    pub friction_vertical: Option<f64>,
    pub air_horizontal: Option<f64>,
    pub air_vertical: Option<f64>,
    pub attacker_slowdown: f64,
    pub sprint_reset: bool,
    pub sprint_horizontal: f64,
    pub sprint_vertical: f64,
    pub hurt_resistance_ticks: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            damage_scale: 1.0,
            critical_multiplier: 1.5,
            sharpness_per_level: 1.25,
            horizontal: 0.34,
            vertical: 0.34,
            vertical_limit: 0.34,
            friction: 2.0,
            friction_horizontal: None,
            friction_vertical: None,
            air_horizontal: None,
            air_vertical: None,
            attacker_slowdown: 0.6,
            sprint_reset: true,
            sprint_horizontal: 0.20,
            sprint_vertical: 0.02,
            hurt_resistance_ticks: 10,
        }
    }
}

/// Practice presets layered over the world configuration. Classic and
/// BuildUHC deliberately use the world's legacy values. NoDebuff's small
/// air-only reduction is a tuning choice, not a measured vanilla constant.
pub fn profile(kit: &str, mut base: Config) -> Config {
    let name = kit.trim();
    if name.eq_ignore_ascii_case("combo") {
        base.hurt_resistance_ticks = 5;
        base.horizontal = 0.32;
        base.vertical = 0.30;
        base.vertical_limit = 0.30;
    } else if name.eq_ignore_ascii_case("nodebuff") && base.vertical == Config::default().vertical {
        base.air_vertical.get_or_insert(0.30);
    }
    base
}

impl Config {
    /// Missing air values follow the configured ground profile.
    pub fn for_target(mut self, ground: bool) -> Self {
        if !ground {
            self.horizontal = self.air_horizontal.unwrap_or(self.horizontal);
            self.vertical = self.air_vertical.unwrap_or(self.vertical);
        }
        self
    }
    /// Full hit damage in health points, before mitigation. New materials
    /// are mapped onto legacy tiers. Unrecognized items count as fists.
    pub fn damage(&self, item: &str, critical: bool, sharpness: u8) -> f32 {
        let name = item.strip_prefix("minecraft:").unwrap_or(item);
        let (material, tool) = name.split_once('_').unwrap_or(("", ""));
        let tier = match material {
            "wooden" | "golden" => Some(0.0),
            "stone" | "copper" => Some(1.0),
            "iron" => Some(2.0),
            "diamond" | "netherite" => Some(3.0),
            _ => None,
        };
        let base = match (tier, tool) {
            (Some(t), "sword") => 5.0 + t,
            (Some(t), "axe") => 4.0 + t,
            (Some(t), "pickaxe") => 3.0 + t,
            (Some(t), "shovel") => 2.0 + t,
            _ => 1.0,
        };
        let multiplier = if critical {
            self.critical_multiplier
        } else {
            1.0
        };
        (base * multiplier + self.sharpness_per_level * f32::from(sharpness)) * self.damage_scale
    }

    /// Velocity in blocks per tick. Direction points from attacker to target
    /// on the XZ plane. Supply facing direction when players overlap.
    pub fn knockback(
        &self,
        velocity: [f64; 3],
        direction: [f64; 2],
        sprinting: bool,
        enchantment: u8,
    ) -> [f64; 3] {
        self.directed_knockback(velocity, direction, direction, sprinting, enchantment)
    }

    /// Base push follows the line between the bodies. Sprint and weapon
    /// bonuses follow the attacker's horizontal look vector instead.
    pub fn directed_knockback(
        &self,
        velocity: [f64; 3],
        direction: [f64; 2],
        facing: [f64; 2],
        sprinting: bool,
        enchantment: u8,
    ) -> [f64; 3] {
        let [dx, dz] = direction;
        let distance = dx.hypot(dz);
        if !distance.is_finite() || distance < 1e-8 {
            return velocity;
        }
        let levels = f64::from(enchantment) + f64::from(u8::from(sprinting));
        let length = facing[0].hypot(facing[1]);
        let [fx, fz] = if length.is_finite() && length >= 1e-8 {
            facing.map(|n| n / length)
        } else {
            [dx / distance, dz / distance]
        };
        let bonus = self.sprint_horizontal * levels;
        let [x, y, z] = velocity;
        let friction = self.friction_horizontal.unwrap_or(self.friction).max(1.0);
        let v_friction = self.friction_vertical.unwrap_or(self.friction).max(1.0);
        let vertical = (y / v_friction + self.vertical).min(self.vertical_limit);
        [
            x / friction + dx / distance * self.horizontal + fx * bonus,
            vertical
                + if levels > 0.0 {
                    self.sprint_vertical
                } else {
                    0.0
                },
            z / friction + dz / distance * self.horizontal + fz * bonus,
        ]
    }
}

/// One window per victim, shared across attackers. Reset on respawn.
/// Skip this if the host already applies its own hurt resistance.
#[derive(Debug, Default, Clone, Copy)]
pub struct HurtResistance {
    previous: Option<Window>,
}

#[derive(Debug, Clone, Copy)]
struct Window {
    start: u64,
    duration: u64,
    latest: u64,
    peak: f32,
}

impl HurtResistance {
    /// During immunity, apply only the difference from a stronger hit.
    /// The replacement does not extend the original window.
    pub fn apply(&mut self, config: &Config, tick: u64, damage: f32) -> Option<f32> {
        self.apply_ms(config, tick.saturating_mul(50), damage)
    }

    pub fn apply_ms(&mut self, config: &Config, now: u64, damage: f32) -> Option<f32> {
        self.hit_ms(config, now, damage).map(|(amount, _)| amount)
    }

    /// Returns (unmitigated damage, new hit). A stronger replacement in the
    /// same window deals its difference without a second knockback impulse.
    pub fn hit_ms(&mut self, config: &Config, now: u64, damage: f32) -> Option<(f32, bool)> {
        if !damage.is_finite() || damage <= 0.0 {
            return None;
        }
        // Freeze the duration on the first hit. A profile reload must not
        // reopen an expired immunity window or shorten one already in play.
        if let Some(window) = &mut self.previous {
            if now < window.latest {
                return None;
            }
            if now - window.start < window.duration {
                if damage <= window.peak {
                    return None;
                }
                window.latest = now;
                let extra = damage - window.peak;
                window.peak = damage;
                return Some((extra, false));
            }
        }
        self.previous = Some(Window {
            start: now,
            duration: config.hurt_resistance_ticks.saturating_mul(50),
            latest: now,
            peak: damage,
        });
        Some((damage, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kit_presets_preserve_world_overrides() {
        let c = Config {
            horizontal: 0.31,
            vertical: 0.38,
            air_vertical: Some(0.28),
            sprint_reset: false,
            hurt_resistance_ticks: 8,
            ..Config::default()
        };
        for name in ["classic", "BuildUHC", "NoDebuff", "unknown"] {
            let tuned = profile(name, c);
            assert_eq!(tuned.horizontal, 0.31);
            assert_eq!(tuned.vertical, 0.38);
            assert_eq!(tuned.for_target(false).vertical, 0.28);
            assert_eq!(tuned.hurt_resistance_ticks, 8);
        }
        let tuned = profile("Combo", c);
        assert_eq!(
            (tuned.horizontal, tuned.vertical, tuned.vertical_limit),
            (0.32, 0.3, 0.3)
        );
        assert_eq!(tuned.hurt_resistance_ticks, 5);
        assert!(!tuned.sprint_reset);
        assert_eq!(tuned.air_vertical, Some(0.28));
        let pots = profile("nodebuff", Config::default());
        assert_eq!(pots.for_target(true).vertical, 0.34);
        assert_eq!(pots.for_target(false).vertical, 0.30);
    }

    #[test]
    fn latency_offset_does_not_change_hit_windows() {
        for (name, window) in [
            ("classic", 500),
            ("combo", 250),
            ("nodebuff", 500),
            ("builduhc", 500),
        ] {
            let c = profile(name, Config::default());
            for ping in [10, 30, 60, 100, 150] {
                let mut h = HurtResistance::default();
                let start = 1000 + ping;
                assert_eq!(h.hit_ms(&c, start, 8.), Some((8., true)));
                assert_eq!(h.hit_ms(&c, start + window - 1, 8.), None);
                assert_eq!(h.hit_ms(&c, start + window, 8.), Some((8., true)));
            }
        }
    }

    #[test]
    fn angled_sprint_adds_facing_push() {
        let c = Config::default();
        let v = c.directed_knockback([0.; 3], [3., 4.], [0., 2.], true, 0);
        for (got, expected) in v.into_iter().zip([0.204, 0.36, 0.472]) {
            assert!((got - expected).abs() < 1e-9);
        }
    }
    #[test]
    fn air_and_ground_friction_are_independent() {
        let c = Config {
            air_horizontal: Some(0.25),
            air_vertical: Some(0.15),
            friction_horizontal: Some(4.),
            friction_vertical: Some(2.),
            ..Config::default()
        };
        let v = c
            .for_target(false)
            .knockback([1., 0.2, 0.], [1., 0.], false, 0);
        assert_eq!(v, [0.5, 0.25, 0.]);
        assert_eq!(c.for_target(true).horizontal, 0.34);
    }
    #[test]
    fn tiers_and_fallback() {
        let c = Config::default();
        for (item, expected) in [
            ("minecraft:diamond_sword", 8.0),
            ("netherite_sword", 8.0),
            ("iron_axe", 6.0),
            ("stone_pickaxe", 4.0),
            ("golden_shovel", 2.0),
            ("stick", 1.0),
            ("iron_hoe", 1.0),
        ] {
            assert_eq!(c.damage(item, false, 0), expected);
        }
    }

    #[test]
    fn sharpness_added_after_critical() {
        let c = Config::default();
        assert_eq!(c.damage("diamond_sword", true, 2), 14.5);
    }

    #[test]
    fn velocity_damped_then_capped() {
        let c = Config::default();
        let result = c.knockback([0.2, 0.6, -0.5], [4.0, 0.0], false, 0);
        assert_eq!(result, [0.1 + 0.34, 0.34, -0.25]);
    }

    #[test]
    fn sprint_and_enchantment_stack_horizontally() {
        let c = Config::default();
        assert_eq!(
            c.knockback([0.0; 3], [0.0, -2.0], true, 1),
            [0.0, 0.34 + 0.02, -(0.34 + 0.4)]
        );
        assert_eq!(c.knockback([0.0; 3], [0.0; 2], true, 1), [0.0; 3]);
    }

    #[test]
    fn replacement_does_not_extend_window() {
        let c = Config::default();
        let mut h = HurtResistance::default();
        assert_eq!(h.apply(&c, 50, 5.0), Some(5.0));
        assert_eq!(h.apply(&c, 50, 5.0), None);
        assert_eq!(h.apply(&c, 55, 8.0), Some(3.0));
        assert_eq!(h.apply(&c, 59, 7.0), None);
        assert_eq!(h.apply(&c, 60, 7.0), Some(7.0));
    }

    #[test]
    fn in_flight_window_survives_tuning_and_stale_replacements() {
        let legacy = Config::default();
        let combo = profile("combo", legacy);
        let mut h = HurtResistance::default();
        assert_eq!(h.hit_ms(&legacy, 100, 4.), Some((4., true)));
        assert_eq!(h.hit_ms(&combo, 400, 6.), Some((2., false)));
        assert_eq!(h.hit_ms(&legacy, 390, 9.), None);
        assert_eq!(h.hit_ms(&combo, 500, 7.), Some((1., false)));
        assert_eq!(h.hit_ms(&combo, 600, 4.), Some((4., true)));
        assert_eq!(h.hit_ms(&legacy, 850, 4.), Some((4., true)));
    }

    #[test]
    fn replacement_is_not_a_second_impulse_and_expires_at_exact_boundary() {
        let config = Config::default();
        let mut h = HurtResistance::default();
        assert_eq!(h.hit_ms(&config, 49, 5.), Some((5., true)));
        assert_eq!(h.hit_ms(&config, 548, 8.), Some((3., false)));
        assert_eq!(h.hit_ms(&config, 549, 1.), Some((1., true)));
        assert_eq!(h.hit_ms(&config, 548, 9.), None);
    }

    #[test]
    fn bad_damage_ignored_and_immunity_can_be_disabled() {
        let c = Config {
            hurt_resistance_ticks: 0,
            ..Default::default()
        };
        let mut h = HurtResistance::default();
        assert_eq!(h.apply(&c, 1, f32::NAN), None);
        assert_eq!(h.apply(&c, 1, 1.0), Some(1.0));
        assert_eq!(h.apply(&c, 1, 1.0), Some(1.0));
    }
}
