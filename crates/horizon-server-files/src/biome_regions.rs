//! The shared `[biome_regions]` server settings, read by the supervisor and the game.

/// `[biome_regions]`: what an existing world does about its saved biome regions. `missing = "vanilla"` opens a
/// world whose region mods are gone with vanilla's biomes there (`"refuse"`, the default, does not start);
/// `adopt_installed = true` takes the installed mods' regions for new chunks.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BiomeRegions {
    pub missing: MissingRegions,
    pub adopt_installed: bool,
}
impl BiomeRegions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `[biome_regions] missing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MissingRegions {
    #[default]
    Refuse,
    Vanilla,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_regions_round_trip_and_reject_unknown_fields() {
        let def = BiomeRegions::default();
        assert!(def.is_default());
        assert_eq!(def.missing, MissingRegions::Refuse);
        let parsed: BiomeRegions =
            toml::from_str("missing = \"vanilla\"\nadopt_installed = true\n").unwrap();
        assert!(!parsed.is_default());
        assert_eq!(parsed.missing, MissingRegions::Vanilla);
        assert!(parsed.adopt_installed);
        let encoded = toml::to_string(&parsed).unwrap();
        assert_eq!(toml::from_str::<BiomeRegions>(&encoded).unwrap(), parsed);
        assert!(toml::from_str::<BiomeRegions>("missing = \"unknown\"\n").is_err());
        assert!(toml::from_str::<BiomeRegions>("extra = true\n").is_err());
    }
}
