//! Unified lookup covering all `161/161` official Minecraft: Java Edition `26.3` entity types
//! (`0..=160`) backed by `solara_data::entity_catalog`.

use solara_data::{EntityCategory, EntityTypeSpec, entity_type_spec, generated_entities};

/// Returns the static catalog specification for any synchronized MC `26.3` protocol entity type ID.
#[inline]
pub const fn spec_for_protocol_id(protocol_id: u32) -> Option<EntityTypeSpec> {
    entity_type_spec(protocol_id)
}

/// Resolves a Minecraft entity key (with or without `minecraft:` prefix) to `(protocol_id, spec)`.
pub fn spec_for_key(key: &str) -> Option<(u32, EntityTypeSpec)> {
    let def = generated_entities::by_key(key)?;
    Some((def.id, entity_type_spec(def.id)?))
}

/// Returns total MC `26.3` entity types supported by the unified registry (`161`).
#[inline]
pub const fn total_supported_entity_types() -> usize {
    generated_entities::TOTAL_ENTITY_TYPES
}

/// Returns `true` if `protocol_id` is a hostile mob or boss.
#[inline]
pub const fn is_hostile_entity_type(protocol_id: u32) -> bool {
    match entity_type_spec(protocol_id) {
        Some(spec) => spec.is_hostile(),
        None => false,
    }
}

/// Returns `true` if `protocol_id` is a passive/neutral living mob.
#[inline]
pub const fn is_friendly_mob_type(protocol_id: u32) -> bool {
    match entity_type_spec(protocol_id) {
        Some(spec) => matches!(
            spec.category,
            EntityCategory::Passive | EntityCategory::Neutral
        ),
        None => false,
    }
}
