//! Java 26.4.1 (779) configuration. The client must acknowledge the exact
//! minecraft:core pack before resolving these wire identifiers locally.
use crate::wire::{string, var};

pub const DIMENSION: i32 = 0;
pub const BIOME: i32 = 42;
#[cfg(test)]
pub const PLAYER_ATTACK: i32 = 34;

// Registry IDs are the zero-based positions in each list. Only identifiers
// travel over the network. All entry definitions remain on the client.
#[rustfmt::skip]
const REGISTRIES: &[(&str, &str)] = &[
    ("worldgen/biome", "badlands bamboo_jungle basalt_deltas beach birch_forest cherry_grove cold_ocean
     crimson_forest dappled_forest dark_forest deep_cold_ocean deep_dark
     deep_frozen_ocean deep_lukewarm_ocean deep_ocean desert dripstone_caves
     end_barrens end_highlands end_midlands eroded_badlands flower_forest forest
     frozen_ocean frozen_peaks frozen_river grove ice_caves ice_spikes jagged_peaks
     jungle lukewarm_ocean lush_caves mangrove_swamp meadow mushroom_fields
     nether_wastes ocean old_growth_birch_forest old_growth_pine_taiga
     old_growth_spruce_taiga pale_garden plains river savanna savanna_plateau
     small_end_islands snowy_beach snowy_plains snowy_slopes snowy_taiga
     soul_sand_valley sparse_jungle stony_peaks stony_shore sulfur_caves
     sunflower_plains swamp taiga the_end the_void warm_ocean warped_forest
     windswept_forest windswept_gravelly_hills windswept_hills windswept_savanna
     wooded_badlands"),
    ("chat_type", "chat emote_command msg_command_incoming msg_command_outgoing say_command
     team_msg_command_incoming team_msg_command_outgoing"),
    ("trim_pattern", "bolt coast dune eye flow host raiser rib sentry shaper silence snout spire tide vex
     ward wayfinder wild"),
    ("trim_material", "amethyst copper diamond emerald gold iron lapis netherite quartz redstone resin"),
    ("wolf_variant", "ashen black chestnut pale rusty snowy spotted striped woods"),
    ("wolf_sound_variant", "angry big classic cute grumpy puglin sad"),
    ("pig_variant", "cold temperate warm"),
    ("pig_sound_variant", "big classic mini"),
    ("frog_variant", "cold temperate warm"),
    ("cat_variant", "all_black black british_shorthair calico jellie persian ragdoll red siamese tabby
     white"),
    ("cat_sound_variant", "classic royal"),
    ("cow_variant", "cold temperate warm"),
    ("cow_sound_variant", "classic moody"),
    ("chicken_variant", "cold temperate warm"),
    ("chicken_sound_variant", "classic picky"),
    ("zombie_nautilus_variant", "temperate warm"),
    ("painting_variant", "alban aztec aztec2 backyard baroque bomb bouquet burning_skull bust cavebird changing
     cotan courbet creebet dennis donkey_kong earth endboss fern fighters finding fire
     graham humble kebab lowmist match meditative orb owlemons passage pigscene plant
     pointer pond pool prairie_ride sea skeleton skull_and_roses stage sunflowers
     sunset tides unpacked void wanderer wasteland water wind wither"),
    ("dimension_type", "overworld overworld_caves the_end the_nether"),
    ("damage_type", "arrow bad_respawn_point cactus campfire cramming dragon_breath drown dry_out
     ender_pearl explosion fall falling_anvil falling_block falling_stalactite
     fireball fireworks fly_into_wall freeze generic generic_kill hot_floor in_fire
     in_wall indirect_magic lava lightning_bolt mace_smash magic mob_attack
     mob_attack_no_aggro mob_projectile on_fire out_of_world outside_border
     player_attack player_explosion sonic_boom spear spit stalagmite starve sting
     sulfur_cube_hot sweet_berry_bush thorns thrown trident unattributed_fireball
     wind_charge wither wither_skull"),
    ("jukebox_song", "11 13 5 blocks bounce cat chirp creator creator_music_box far flurry lava_chicken mall
     mellohi otherside pigstep precipice relic stal strad tears wait ward"),
    ("banner_pattern", "base border bricks circle creeper cross curly_border diagonal_left diagonal_right
     diagonal_up_left diagonal_up_right flow flower globe gradient gradient_up guster
     half_horizontal half_horizontal_bottom half_vertical half_vertical_right mojang
     piglin rhombus skull small_stripes square_bottom_left square_bottom_right
     square_top_left square_top_right straight_cross stripe_bottom stripe_center
     stripe_downleft stripe_downright stripe_left stripe_middle stripe_right
     stripe_top triangle_bottom triangle_top triangles_bottom triangles_top"),
    ("instrument", "admire_goat_horn call_goat_horn dream_goat_horn feel_goat_horn ponder_goat_horn
     seek_goat_horn sing_goat_horn yearn_goat_horn"),
    ("enchantment", "aqua_affinity bane_of_arthropods binding_curse blast_protection breach channeling
     density depth_strider efficiency feather_falling fire_aspect fire_protection
     flame fortune frost_walker impaling infinity knockback looting loyalty
     luck_of_the_sea lunge lure mending multishot piercing power projectile_protection
     protection punch quick_charge respiration riptide sharpness silk_touch smite
     soul_speed sweeping_edge swift_sneak thorns unbreaking vanishing_curse wind_burst"),
    ("timeline", "day early_game moon villager_schedule"),
    ("dialog", "custom_options quick_actions server_links"),
    ("world_clock", "overworld the_end"),
    ("test_environment", "default"),
    ("test_instance", "always_pass"),
    ("sulfur_cube_archetype", "bouncy cold explosive fast_flat fast_sliding high_resistance hot light regular
     slow_bouncy slow_flat slow_sliding sticky"),
    ("decorated_pot_pattern", "angler archer arms_up blade brewer burn danger explorer flow friend guster heart
     heartbreak howl miner mourner plenty prize scrape sheaf shelter skull snort"),
    ("block_transformer", "axe hoe honeycomb shovel"),
    ("worldgen/block_state_provider", "cave_vines_body cave_vines_head flower_flower_forest flower_meadow flower_plain
     mangrove_propagule podzol_beneath_tree soil_beneath_tree"),
    ("block_sound_set", "amethyst_block amethyst_cluster ancient_debris anvil azalea azalea_leaves bamboo
     bamboo_sapling bamboo_wood bamboo_wood_hanging_sign basalt big_dripleaf blue_ice
     bone_block brittle_ice cactus_flower calcite candle cave_vines chain
     cherry_leaves cherry_sapling cherry_wood cherry_wood_hanging_sign
     chiseled_bookshelf chiseled_soulshale cinnabar cobweb copper copper_bulb
     copper_golem_statue copper_grate coral_block creaking_heart crop decorated_pot
     decorated_pot_cracked deepslate deepslate_bricks deepslate_tiles dried_ghast
     dripstone_block fire flowering_azalea froglight frogspawn frosted_ice fungus
     gilded_blackstone glass glow_lichen grass gravel hanging_roots hanging_sign
     hard_crop heavy_core honey_block ice ice_crystal icicle iron ladder lantern
     large_amethyst_bud leaf_litter lily_pad lodestone mangrove_roots
     medium_amethyst_bud metal moss moss_carpet mud mud_bricks muddy_mangrove_roots
     nether_bricks nether_gold_ore nether_ore nether_sprouts nether_wart nether_wood
     nether_wood_hanging_sign netherite_block netherrack nylium packed_ice packed_mud
     pink_petals pointed_dripstone polished_deepslate polished_tuff poplar_leaves
     potent_sulfur powder_snow red_shrub resin resin_bricks rooted_dirt roots sand
     scaffolding sculk sculk_catalyst sculk_sensor sculk_shrieker sculk_vein shelf
     shelf_mushroom shroomlight slime_block small_amethyst_bud small_dripleaf snow
     soul_sand soul_soil spawner sponge spore_blossom stem stone straw_bed sulfur
     sulfur_spike suspicious_gravel suspicious_sand sweet_berry_bush trial_spawner
     tuff tuff_bricks vault vine wart_block weeping_vines wet_grass wet_sponge wood
     wool"),
    ("dispense_behavior", "armor_stand boat bone_meal brush carved_pumpkin chest default default_projectile
     dropper empty_bucket equipment filled_bucket fire_charge firework_rocket
     flint_and_steel glass_bottle glowstone honeycomb minecart potion shears
     shulker_box spawn_egg thrown_potion tnt wind_charge wither_skeleton_skull"),
];

fn key(out: &mut Vec<u8>, name: &str) {
    string(out, &format!("minecraft:{name}"));
}

/// Emit Registry Data followed by Update Tags, excluding Finish Configuration.
pub fn packets() -> Vec<(i32, Vec<u8>)> {
    let mut result = Vec::with_capacity(REGISTRIES.len() + 1);
    for &(registry, entries) in REGISTRIES {
        let mut data = Vec::new();
        key(&mut data, registry);
        let names = entries.split_ascii_whitespace();
        var(&mut data, names.clone().count() as i32);
        for name in names {
            key(&mut data, name);
            data.push(0); // No inline NBT for confirmed pack entries.
        }
        result.push((0x07, data));
    }

    result.push((0x0e, TAGS.clone()));
    result
}

// Protocol 779 uses built-in numeric IDs and the dynamic registry order above.
// Resolve once, before the first client attempts to load the core pack.
type TagMap = std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<i32>>>;
static TAGS: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
    let groups: TagMap =
        serde_json::from_str(include_str!("tags_779.json")).expect("embedded protocol tags");
    let mut data = Vec::new();
    var(&mut data, groups.len() as i32);
    for (registry, tags) in groups {
        key(&mut data, &registry);
        var(&mut data, tags.len() as i32);
        for (tag, ids) in tags {
            key(&mut data, &tag);
            var(&mut data, ids.len() as i32);
            for id in ids {
                var(&mut data, id)
            }
        }
    }
    data
});

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn client_core_pack_dependencies() {
        let tags: TagMap = serde_json::from_str(include_str!("tags_779.json")).unwrap();
        assert!(tags["item"]["enchantable/sharp_weapon"].contains(&1073));
        assert!(!tags["block"]["infiniburn_overworld"].is_empty());
        assert!(!tags["entity_type"]["arrows"].is_empty());
        assert!(tags["item"].contains_key("sulfur_cube_archetype/bouncy"));
        assert_eq!(tags.values().map(|t| t.len()).sum::<usize>(), 807);
    }

    #[test]
    fn play_ids_match_configuration_order() {
        for (registry, id, expected) in [
            ("dimension_type", DIMENSION, "overworld"),
            ("worldgen/biome", BIOME, "plains"),
            ("damage_type", PLAYER_ATTACK, "player_attack"),
            ("timeline", 3, "villager_schedule"),
        ] {
            let entries = REGISTRIES.iter().find(|r| r.0 == registry).unwrap().1;
            assert_eq!(
                entries.split_ascii_whitespace().nth(id as usize),
                Some(expected)
            );
        }
    }

    #[test]
    fn distinct_registries_precede_tags() {
        let frames = packets();
        let mut keys = HashSet::new();
        for (&(name, entries), (id, payload)) in REGISTRIES.iter().zip(&frames) {
            assert!(keys.insert(name));
            let names = entries.split_ascii_whitespace();
            assert_eq!(names.clone().count(), names.collect::<HashSet<_>>().len());
            assert_eq!(*id, 7);
            assert_eq!(payload.last(), Some(&0));
        }
        assert_eq!(keys.len(), 34);
        assert_eq!(frames.len(), 35);
        assert_eq!(frames.last().unwrap().0, 14);
    }
}
