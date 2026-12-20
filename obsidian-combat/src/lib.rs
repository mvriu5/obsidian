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
            horizontal: 0.4,
            vertical: 0.4,
            vertical_limit: 0.4,
            friction: 2.0,
            friction_horizontal: None,
            friction_vertical: None,
            air_horizontal: None,
            air_vertical: None,
            attacker_slowdown: 0.6,
            sprint_reset: true,
            sprint_horizontal: 0.5,
            sprint_vertical: 0.1,
            hurt_resistance_ticks: 10,
        }
    }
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

/// Java input bits. A consumed sprint needs a new forward edge. Repeated
/// packets with sprint held (including a strafe change) cannot rearm it.
/// W+S cancels forward motion and releasing S counts as a fresh forward edge.
pub fn sprint_input(flags: u8, was_forward: bool, sprinting: bool, eligible: bool) -> (bool, bool) {
    let forward = flags & 3 == 1;
    let start = !was_forward && flags & 64 != 0;
    (
        forward,
        forward && flags & 32 == 0 && eligible && (sprinting || start),
    )
}

/// One reciprocal swing may arrive up to one tick after the first lethal hit.
/// The caller consumes the option before invoking this, even for an invalid target.
pub fn trade_allowed(trade: Option<(i32, u64)>, target: i32, now: u64) -> bool {
    trade.is_some_and(|(source, at)| {
        source == target && now.checked_sub(at).is_some_and(|elapsed| elapsed < 50)
    })
}

/// Blocking must never increase a weak hit. Attack damage is still subject to
/// the same invulnerability window, armor and potion modifiers.
pub fn block_damage(raw: f32) -> f32 {
    ((raw + 1.) * 0.5).min(raw).max(0.)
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
    fn legacy_combo_with_w_tap_s_tap_block_and_replacement() {
        const W: u8 = 1 | 64;
        let c = Config::default();
        let damage = c.damage("diamond_sword", false, 0);
        let mut victim = HurtResistance::default();
        let input = |flags, (forward, sprint)| sprint_input(flags, forward, sprint, true);
        let mut state = input(W, (false, false));
        let push = |sprint| c.knockback([0.; 3], [1., 0.], sprint, 0);
        assert_eq!(victim.hit_ms(&c, 1000, damage), Some((8., true)));
        assert_eq!(push(state.1), [0.9, 0.5, 0.]);
        state.1 = false; // first sprint was consumed
        state = input(W | 4, state);
        assert_eq!(push(state.1), [0.4, 0.4, 0.]);
        state = input(W, input(64, state));
        assert_eq!(victim.hit_ms(&c, 1499, damage), None);
        assert_eq!(
            victim.hit_ms(&c, 1500, block_damage(damage)),
            Some((4.5, true))
        );
        assert_eq!(push(state.1), [0.9, 0.5, 0.]);
        state.1 = false;
        state = input(W, input(W | 2, state));
        assert_eq!(victim.hit_ms(&c, 1600, damage), Some((3.5, false)));
        assert_eq!(victim.hit_ms(&c, 2000, damage), Some((8., true)));
        assert_eq!(push(state.1), [0.9, 0.5, 0.]);
        for flags in [4, 2, W | 32, W | 2] {
            assert!(!input(flags, state).1);
        }
        assert!(!sprint_input(W, false, false, false).1);
        assert!(!sprint_input(W, true, true, false).1);
    }

    #[test]
    fn trade_window_spans_tick_boundary_but_rejects_stale_swing() {
        let hit = Some((42, 99));
        assert!(trade_allowed(hit, 42, 100));
        assert!(trade_allowed(hit, 42, 148));
        assert!(!trade_allowed(hit, 42, 149));
        assert!(!trade_allowed(hit, 42, 98));
        assert!(!trade_allowed(hit, 43, 99));
        assert!(!trade_allowed(None, 42, 99));
    }

    #[test]
    fn blockhit_never_amplifies_a_scaled_hit() {
        assert_eq!(block_damage(0.25), 0.25);
        assert_eq!(block_damage(8.), 4.5);
        assert_eq!(block_damage(0.), 0.);
    }

    #[test]
    fn latency_offset_does_not_change_hit_windows() {
        {
            let c = Config::default();
            let window = 500;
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
        for (got, expected) in v.into_iter().zip([0.24, 0.5, 0.82]) {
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
        assert_eq!(c.for_target(true).horizontal, 0.4);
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
        assert_eq!(result, [0.1 + 0.4, 0.4, -0.25]);
    }

    #[test]
    fn sprint_and_enchantment_stack_horizontally() {
        let c = Config::default();
        assert_eq!(
            c.knockback([0.0; 3], [0.0, -2.0], true, 1),
            [0.0, 0.4 + 0.1, -(0.4 + 1.0)]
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
        let combo = Config {
            hurt_resistance_ticks: 5,
            ..legacy
        };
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
