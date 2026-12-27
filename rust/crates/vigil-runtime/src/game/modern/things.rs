//! Items and blocks of a modern game as the numbers that 1.8.9 had for them, which the checks know (`vigil_detection::types::mc`).
//!
//! What 1.8.9 did not have gets the number of a thing that behaves the same for the checks: solid, passable, liquid, usable, thrown.

/// No item, or none that Vigil can name.
pub const NOTHING: i32 = -1;
/// An item that is no block, no weapon and nothing to use (an iron shovel).
const SOME_ITEM: i32 = 256;
const STONE: i32 = 1;
/// 1.8.9 has none. The number is that of an iron pickaxe, which means nothing to the checks.
pub const TOTEM: i32 = 257;
/// 1.8.9 has no end crystal in anybody's hand. The number is that of an iron axe, which means nothing to the checks either.
pub const CRYSTAL: i32 = 258;
/// Both halves of a bed of any color.
pub const BED: i32 = 26;
/// A plant that nobody bumps into.
const PASSABLE: i32 = 31;

/// The same; the check for it knows the number.
const MACE: i32 = vigil_detection::body::MACE;
const AXE: i32 = vigil_detection::body::AXE;
const SPEAR: i32 = vigil_detection::body::SPEAR;
const ANCHOR: i32 = vigil_detection::body::ANCHOR;
const GLOWSTONE: i32 = vigil_detection::body::GLOWSTONE;

/// The part of a registered name behind "minecraft:".
fn plain(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// The item registered as `name`; `is_block`: placing it makes a block.
pub fn item(name: &str, is_block: bool) -> i32 {
    match plain(name) {
        "air" => NOTHING,
        "iron_sword" => 267,
        "wooden_sword" => 268,
        "stone_sword" | "copper_sword" => 272,
        "diamond_sword" | "netherite_sword" => 276,
        "golden_sword" => 283,
        "bow" | "crossbow" | "trident" => 261,
        "fishing_rod" => 346,
        "snowball" | "wind_charge" => 332,
        "egg" | "blue_egg" | "brown_egg" => 344,
        "ender_pearl" => 368,
        "potion" | "ominous_bottle" | "honey_bottle" => 373,
        "totem_of_undying" => TOTEM,
        "mace" => MACE,
        "end_crystal" => CRYSTAL,
        "respawn_anchor" => ANCHOR,
        "glowstone" => GLOWSTONE,
        name if name.ends_with("_spear") => SPEAR,
        "wooden_axe" | "stone_axe" | "copper_axe" | "iron_axe" | "golden_axe" | "diamond_axe" | "netherite_axe" => AXE,
        "milk_bucket" => 335,
        "golden_apple" | "enchanted_golden_apple" => 322,
        "bread" => 297,
        "cooked_beef" | "cooked_mutton" | "cooked_rabbit" => 364,
        "cooked_porkchop" => 320,
        "cooked_chicken" | "cooked_cod" | "cooked_salmon" => 366,
        "baked_potato" => 393,
        "mushroom_stew" | "rabbit_stew" | "beetroot_soup" | "suspicious_stew" => 282,
        "carrot" | "golden_carrot" => 391,
        "apple" | "cookie" | "melon_slice" | "pumpkin_pie" | "beetroot" | "potato" | "poisonous_potato" | "beef"
        | "porkchop" | "chicken" | "mutton" | "rabbit" | "cod" | "salmon" | "tropical_fish" | "pufferfish"
        | "rotten_flesh" | "spider_eye" | "dried_kelp" | "chorus_fruit" => 260,
        // Their items place a plant, and are eaten as well.
        "sweet_berries" | "glow_berries" => 260,
        _ if is_block => STONE,
        _ => SOME_ITEM,
    }
}

/// The block registered as `name`; `solid`: it stops who walks into it.
pub fn block(name: &str, solid: bool) -> i32 {
    let name = plain(name);
    match name {
        "air" | "cave_air" | "void_air" => 0,
        "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" => 9,
        "lava" => 11,
        "ice" | "frosted_ice" => 79,
        "packed_ice" | "blue_ice" => 174,
        "slime_block" => 165,
        "soul_sand" | "honey_block" => 88,
        // Both hold who is inside.
        "cobweb" | "powder_snow" => 30,
        "ladder" | "scaffolding" => 65,
        "vine"
        | "cave_vines"
        | "cave_vines_plant"
        | "weeping_vines"
        | "weeping_vines_plant"
        | "twisting_vines"
        | "twisting_vines_plant" => 106,
        // Solid as well since 26.3 asks for that word instead of for what stops somebody.
        "bamboo_sapling" => PASSABLE,
        // The game counts these as solid, and nobody bumps into them.
        _ if ["_sign", "_banner", "_pressure_plate"].iter().any(|end| name.ends_with(end)) => PASSABLE,
        _ if name.ends_with("_bed") => BED,
        _ if !solid => PASSABLE,
        _ if name.ends_with("_slab") => 44,
        _ if name.ends_with("_stairs") => 53,
        _ => STONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_detection::types::mc;

    #[test]
    fn items_are_what_the_checks_take_them_for() {
        for sword in ["wooden", "stone", "copper", "iron", "golden", "diamond", "netherite"] {
            assert!(mc::is_sword(item(&format!("minecraft:{sword}_sword"), false)), "{sword}");
        }
        for ranged in ["bow", "crossbow", "trident", "snowball", "wind_charge", "egg", "ender_pearl", "fishing_rod"] {
            assert!(mc::is_ranged(item(ranged, false)), "{ranged}");
        }
        for food in ["golden_apple", "cooked_mutton", "potion", "milk_bucket", "dried_kelp", "suspicious_stew", "bow"] {
            assert!(mc::is_consumable_or_usable(item(food, false)), "{food}");
        }
        // A carrot is planted, and berries too: they are eaten far more often than they are a bridge.
        assert!(!mc::is_block_item(item("minecraft:sweet_berries", true)) && !mc::is_block_item(item("carrot", true)));
        assert!(mc::is_block_item(item("minecraft:white_wool", true)));
        assert!([ANCHOR, GLOWSTONE].iter().all(|id| mc::is_block_item(*id)));
        for other in ["minecraft:iron_axe", "minecraft:wooden_spear", "minecraft:mace", "some_mod:thing"] {
            let id = item(other, false);
            assert!(
                !mc::is_sword(id) && !mc::is_block_item(id) && !mc::is_ranged(id) && !mc::is_consumable_or_usable(id)
            );
            assert_ne!(id, NOTHING);
        }
        assert_eq!(item("minecraft:air", true), NOTHING);
    }

    #[test]
    fn blocks_are_what_the_checks_take_them_for() {
        for solid in [
            "red_bed",
            "white_wool",
            "end_stone",
            "deepslate",
            "oak_stairs",
            "oak_slab",
            "blue_ice",
            "honey_block",
            "ice",
        ] {
            assert!(mc::is_solidish(block(&format!("minecraft:{solid}"), true)), "{solid}");
        }
        for passable in ["short_grass", "torch", "oak_wall_sign", "cobweb", "air", "water", "ladder", "powder_snow"] {
            assert!(!mc::is_solidish(block(passable, passable.ends_with("sign"))), "{passable}");
        }
        assert!(!mc::is_solidish(block("bamboo_sapling", true)) && mc::is_solidish(block("bamboo", true)));
        assert!(
            mc::is_stair_or_slab(block("cut_copper_stairs", true))
                && mc::is_stair_or_slab(block("mud_brick_slab", true))
        );
        assert!(mc::is_ice(block("blue_ice", true)) && mc::is_ice(block("frosted_ice", true)));
        assert!(mc::is_liquid(block("kelp", false)) && mc::is_liquid(block("lava", false)));
        assert!(mc::is_climbable(block("twisting_vines", false)) && mc::is_web(block("cobweb", false)));
        assert!(mc::is_slime(block("slime_block", true)) && mc::is_soul_sand(block("soul_sand", true)));
    }
}
