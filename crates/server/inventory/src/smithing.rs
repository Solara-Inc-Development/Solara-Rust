//! Vanilla MC `26.3` Smithing Table recipes:
//! - Netherite Upgrades (`netherite_upgrade_smithing_template` + diamond gear + `netherite_ingot`)
//! - Armor Trims (18 `*_armor_trim_smithing_template` + armor + 11 trim materials)

use crate::ItemStack;
use solara_data::generated_items::id as item_id;
use solara_data::{is_trimmable_armor_item, trim_material_from_item, trim_pattern_from_template};

/// Resolves the Netherite upgrade target item ID for a Diamond tool, armor piece, or mount armor.
pub const fn netherite_upgrade_target(base_item_id: u32) -> Option<u32> {
    match base_item_id {
        item_id::DIAMOND_SWORD => Some(item_id::NETHERITE_SWORD),
        item_id::DIAMOND_PICKAXE => Some(item_id::NETHERITE_PICKAXE),
        item_id::DIAMOND_AXE => Some(item_id::NETHERITE_AXE),
        item_id::DIAMOND_SHOVEL => Some(item_id::NETHERITE_SHOVEL),
        item_id::DIAMOND_HOE => Some(item_id::NETHERITE_HOE),
        item_id::DIAMOND_SPEAR => Some(item_id::NETHERITE_SPEAR),
        item_id::DIAMOND_HELMET => Some(item_id::NETHERITE_HELMET),
        item_id::DIAMOND_CHESTPLATE => Some(item_id::NETHERITE_CHESTPLATE),
        item_id::DIAMOND_LEGGINGS => Some(item_id::NETHERITE_LEGGINGS),
        item_id::DIAMOND_BOOTS => Some(item_id::NETHERITE_BOOTS),
        item_id::DIAMOND_HORSE_ARMOR => Some(item_id::NETHERITE_HORSE_ARMOR),
        item_id::DIAMOND_NAUTILUS_ARMOR => Some(item_id::NETHERITE_NAUTILUS_ARMOR),
        _ => None,
    }
}

/// Computes the Smithing Table output stack for `(template, base, addition)`.
/// Preserves damage, repair cost, enchantments, custom name, and armor trims on Netherite upgrades.
pub fn compute_smithing_output(
    template: ItemStack,
    base: ItemStack,
    addition: ItemStack,
) -> Option<ItemStack> {
    if template.is_empty() || base.is_empty() || addition.is_empty() || base.count > 1 {
        return None;
    }

    // 1. Netherite Upgrade Smithing Transform
    if template.item_id == item_id::NETHERITE_UPGRADE_SMITHING_TEMPLATE
        && addition.item_id == item_id::NETHERITE_INGOT
        && let Some(upgraded_id) = netherite_upgrade_target(base.item_id)
    {
        let mut out = base;
        out.item_id = upgraded_id;
        out.count = 1;
        return Some(out);
    }

    // 2. Armor Trim Smithing Application
    if is_trimmable_armor_item(base.item_id)
        && let Some(pat_id) = trim_pattern_from_template(template.item_id)
        && let Some(mat_id) = trim_material_from_item(addition.item_id)
    {
        // Reject identical trim re-application (Vanilla rule)
        if base.trim_opt() == Some((mat_id, pat_id)) {
            return None;
        }
        let mut out = base;
        out.count = 1;
        out.set_trim(Some((mat_id, pat_id)));
        return Some(out);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enchantments::ench_id;

    #[test]
    fn smithing_upgrades_diamond_to_netherite_and_applies_trims() {
        let mut chest = ItemStack::with_damage(item_id::DIAMOND_CHESTPLATE, 1, 42);
        chest.add_enchantment(ench_id::PROTECTION, 4);
        chest.set_custom_name("Aegis");
        chest.set_trim(Some((4, 10))); // gold silence trim

        let upgraded = compute_smithing_output(
            ItemStack::new(item_id::NETHERITE_UPGRADE_SMITHING_TEMPLATE, 1),
            chest,
            ItemStack::new(item_id::NETHERITE_INGOT, 1),
        )
        .expect("netherite upgrade");
        assert_eq!(upgraded.item_id, item_id::NETHERITE_CHESTPLATE);
        assert_eq!(upgraded.damage, 42);
        assert_eq!(upgraded.enchantment_level(ench_id::PROTECTION), 4);
        assert_eq!(upgraded.custom_name_str(), Some("Aegis"));
        assert_eq!(upgraded.trim_opt(), Some((4, 10)));

        // Duplicate identical trim rejected
        let dup = compute_smithing_output(
            ItemStack::new(item_id::SILENCE_ARMOR_TRIM_SMITHING_TEMPLATE, 1),
            upgraded,
            ItemStack::new(item_id::GOLD_INGOT, 1),
        );
        assert!(dup.is_none());

        // New trim material/pattern replaces cleanly
        let retrimmed = compute_smithing_output(
            ItemStack::new(item_id::WARD_ARMOR_TRIM_SMITHING_TEMPLATE, 1),
            upgraded,
            ItemStack::new(item_id::DIAMOND, 1),
        )
        .expect("retrim");
        assert_eq!(retrimmed.trim_opt(), Some((2, 15))); // diamond ward
    }
}
