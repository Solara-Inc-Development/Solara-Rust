//! Full 6D multi-noise biome router covering all 56 official MC `26.3` Overworld biomes,
//! all 5 Nether biomes, and all 5 End biomes (`solara_data::biomes`).

use solara_data::biomes::id as bid;

/// Legacy 5-biome coarse surface archetype kept for backwards compatibility with older callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceBiome {
    Plains,
    Forest,
    Desert,
    SnowyTaiga,
    RockyPeaks,
}

impl SurfaceBiome {
    /// Classifies `(temperature, humidity)` in `[-1.0, 1.0]` plus elevation `top_y` into a biome.
    pub fn classify(temperature: f64, humidity: f64, top_y: i32, dist_from_spawn: f64) -> Self {
        if dist_from_spawn < 36.0 {
            return Self::Plains;
        }
        if top_y >= -36 {
            return Self::RockyPeaks;
        }
        if temperature > 0.28 && humidity < -0.05 {
            Self::Desert
        } else if temperature < -0.26 {
            Self::SnowyTaiga
        } else if humidity > 0.14 {
            Self::Forest
        } else {
            Self::Plains
        }
    }

    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::Plains => bid::PLAINS,
            Self::Forest => bid::FOREST,
            Self::Desert => bid::DESERT,
            Self::SnowyTaiga => bid::SNOWY_TAIGA,
            Self::RockyPeaks => bid::STONY_PEAKS,
        }
    }
}

/// 6D Minecraft multi-noise climate sample in `[-1.0, 1.0]` (`depth` in `[0.0, 1.0]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverworldNoiseParams {
    pub temperature: f64,
    pub humidity: f64,
    pub continentalness: f64,
    pub erosion: f64,
    pub weirdness: f64,
    pub depth: f64,
}

/// All 56 official Minecraft: Java Edition `26.3` Overworld biomes (`overworld.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverworldBiome {
    // Oceans & mushroom fields (10)
    MushroomFields,
    DeepFrozenOcean,
    FrozenOcean,
    DeepColdOcean,
    ColdOcean,
    DeepOcean,
    Ocean,
    DeepLukewarmOcean,
    LukewarmOcean,
    WarmOcean,
    // Coasts & rivers (5)
    Beach,
    SnowyBeach,
    StonyShore,
    River,
    FrozenRiver,
    // Underground cave biomes (4)
    LushCaves,
    DripstoneCaves,
    DeepDark,
    SulfurCaves,
    // Plains & meadows (3)
    Plains,
    SunflowerPlains,
    Meadow,
    // Forests (8)
    Forest,
    FlowerForest,
    BirchForest,
    OldGrowthBirchForest,
    DarkForest,
    DappledForest,
    PaleGarden,
    CherryGrove,
    // Taigas & snowy (7)
    Taiga,
    OldGrowthPineTaiga,
    OldGrowthSpruceTaiga,
    SnowyTaiga,
    SnowyPlains,
    IceSpikes,
    Grove,
    // Hot & dry (7)
    Desert,
    Savanna,
    SavannaPlateau,
    WindsweptSavanna,
    Badlands,
    WoodedBadlands,
    ErodedBadlands,
    // Jungle (3)
    Jungle,
    SparseJungle,
    BambooJungle,
    // Swamps (2)
    Swamp,
    MangroveSwamp,
    // Hills & peaks (7)
    WindsweptHills,
    WindsweptGravellyHills,
    WindsweptForest,
    SnowySlopes,
    FrozenPeaks,
    JaggedPeaks,
    StonyPeaks,
}

impl OverworldBiome {
    /// Complete slice of all 56 Overworld biome variants.
    pub const ALL: &'static [OverworldBiome] = &[
        Self::MushroomFields,
        Self::DeepFrozenOcean,
        Self::FrozenOcean,
        Self::DeepColdOcean,
        Self::ColdOcean,
        Self::DeepOcean,
        Self::Ocean,
        Self::DeepLukewarmOcean,
        Self::LukewarmOcean,
        Self::WarmOcean,
        Self::Beach,
        Self::SnowyBeach,
        Self::StonyShore,
        Self::River,
        Self::FrozenRiver,
        Self::LushCaves,
        Self::DripstoneCaves,
        Self::DeepDark,
        Self::SulfurCaves,
        Self::Plains,
        Self::SunflowerPlains,
        Self::Meadow,
        Self::Forest,
        Self::FlowerForest,
        Self::BirchForest,
        Self::OldGrowthBirchForest,
        Self::DarkForest,
        Self::DappledForest,
        Self::PaleGarden,
        Self::CherryGrove,
        Self::Taiga,
        Self::OldGrowthPineTaiga,
        Self::OldGrowthSpruceTaiga,
        Self::SnowyTaiga,
        Self::SnowyPlains,
        Self::IceSpikes,
        Self::Grove,
        Self::Desert,
        Self::Savanna,
        Self::SavannaPlateau,
        Self::WindsweptSavanna,
        Self::Badlands,
        Self::WoodedBadlands,
        Self::ErodedBadlands,
        Self::Jungle,
        Self::SparseJungle,
        Self::BambooJungle,
        Self::Swamp,
        Self::MangroveSwamp,
        Self::WindsweptHills,
        Self::WindsweptGravellyHills,
        Self::WindsweptForest,
        Self::SnowySlopes,
        Self::FrozenPeaks,
        Self::JaggedPeaks,
        Self::StonyPeaks,
    ];

    /// Classifies a 6D multi-noise climate sample into one of the 56 official MC `26.3` Overworld biomes.
    pub fn classify(p: OverworldNoiseParams, dist_from_spawn: f64) -> Self {
        let t = p.temperature.clamp(-1.0, 1.0);
        let h = p.humidity.clamp(-1.0, 1.0);
        let c = p.continentalness.clamp(-1.0, 1.0);
        let e = p.erosion.clamp(-1.0, 1.0);
        let w = p.weirdness.clamp(-1.0, 1.0);
        let pv = 1.0 - (3.0 * w.abs() - 2.0).abs(); // Peaks & valleys proxy in [-1, 1]

        // Underground cave biomes override deep subterranean cells
        if p.depth >= 0.45 && e < -0.2 {
            return Self::DeepDark;
        }
        if p.depth >= 0.28 {
            if h >= 0.42 {
                return Self::LushCaves;
            }
            if c >= 0.35 && t >= 0.05 {
                return Self::DripstoneCaves;
            }
            if w > 0.38 && t > -0.15 {
                return Self::SulfurCaves;
            }
        }

        // Keep immediate spawn sanctuary welcoming green Plains
        if dist_from_spawn < 36.0 {
            return Self::Plains;
        }

        // Mushroom Fields (very low continentalness far out at sea)
        if c < -0.82 {
            return Self::MushroomFields;
        }

        // Oceans (continentalness < -0.19)
        if c < -0.19 {
            let deep = c < -0.46;
            return if t < -0.45 {
                if deep {
                    Self::DeepFrozenOcean
                } else {
                    Self::FrozenOcean
                }
            } else if t < -0.15 {
                if deep {
                    Self::DeepColdOcean
                } else {
                    Self::ColdOcean
                }
            } else if t < 0.20 {
                if deep { Self::DeepOcean } else { Self::Ocean }
            } else if t < 0.55 {
                if deep {
                    Self::DeepLukewarmOcean
                } else {
                    Self::LukewarmOcean
                }
            } else {
                Self::WarmOcean
            };
        }

        // Coasts (narrow band just above sea)
        if c < -0.11 {
            return if e < -0.25 {
                Self::StonyShore
            } else if t < -0.45 {
                Self::SnowyBeach
            } else {
                Self::Beach
            };
        }

        // Rivers (low valleys carved through land)
        if w.abs() < 0.045 && e > -0.30 && c > -0.11 {
            return if t < -0.45 {
                Self::FrozenRiver
            } else {
                Self::River
            };
        }

        // Swamps (flat high-erosion wetlands)
        if e > 0.55 && c > 0.02 && pv < 0.25 && t > -0.15 && h > 0.0 {
            return if t > 0.30 {
                Self::MangroveSwamp
            } else {
                Self::Swamp
            };
        }

        // Extreme high peaks (low erosion + high peaks-and-valleys)
        if e < -0.42 && pv > 0.40 && c > 0.12 {
            return if t < -0.40 {
                Self::FrozenPeaks
            } else if t < -0.10 {
                Self::JaggedPeaks
            } else if t > 0.35 {
                Self::StonyPeaks
            } else {
                Self::WindsweptHills
            };
        }

        // Mountain slopes & high plateaus
        if e < -0.22 && pv > 0.20 && c > 0.05 {
            return if t < -0.38 {
                if h > 0.1 {
                    Self::Grove
                } else {
                    Self::SnowySlopes
                }
            } else if t < 0.05 {
                if h > 0.25 {
                    Self::WindsweptForest
                } else if h < -0.20 {
                    Self::WindsweptGravellyHills
                } else {
                    Self::WindsweptHills
                }
            } else if t > 0.42 && h < -0.1 {
                Self::SavannaPlateau
            } else if h > 0.22 && w > 0.0 {
                Self::CherryGrove
            } else {
                Self::Meadow
            };
        }

        // Badlands & Hot Dry Plateau band
        if t > 0.52 && h < -0.22 {
            return if h < -0.50 {
                if w > 0.25 {
                    Self::ErodedBadlands
                } else {
                    Self::Badlands
                }
            } else if h > -0.32 && c > 0.15 {
                Self::WoodedBadlands
            } else {
                Self::Badlands
            };
        }

        // Core climate band classification by temperature & humidity + weirdness variant
        if t < -0.45 {
            // Frozen / Snowy
            if h < -0.25 {
                if w > 0.32 {
                    Self::IceSpikes
                } else {
                    Self::SnowyPlains
                }
            } else if h > 0.20 {
                Self::SnowyTaiga
            } else if e < 0.0 {
                Self::SnowySlopes
            } else {
                Self::SnowyPlains
            }
        } else if t < -0.15 {
            // Cold / Taiga
            if h > 0.45 {
                Self::OldGrowthSpruceTaiga
            } else if h > 0.25 {
                Self::OldGrowthPineTaiga
            } else if h > -0.05 {
                Self::Taiga
            } else if e < -0.1 {
                if w > 0.0 {
                    Self::WindsweptGravellyHills
                } else {
                    Self::WindsweptForest
                }
            } else if w > 0.35 {
                Self::Meadow
            } else {
                Self::Plains
            }
        } else if t < 0.20 {
            // Temperate
            if h > 0.48 {
                if w > 0.30 {
                    Self::PaleGarden
                } else {
                    Self::DarkForest
                }
            } else if h > 0.28 {
                if w > 0.28 {
                    Self::DappledForest
                } else if w < -0.25 {
                    Self::OldGrowthBirchForest
                } else {
                    Self::BirchForest
                }
            } else if h > 0.05 {
                if w > 0.32 {
                    Self::CherryGrove
                } else if w < -0.32 {
                    Self::FlowerForest
                } else {
                    Self::Forest
                }
            } else if w > 0.38 {
                Self::SunflowerPlains
            } else {
                Self::Plains
            }
        } else if t < 0.52 {
            // Warm / Tropical / Savanna / Jungle
            if h > 0.48 {
                Self::BambooJungle
            } else if h > 0.22 {
                Self::Jungle
            } else if h > 0.02 {
                Self::SparseJungle
            } else if h < -0.22 {
                if e < -0.05 {
                    Self::WindsweptSavanna
                } else if c > 0.25 {
                    Self::SavannaPlateau
                } else {
                    Self::Savanna
                }
            } else if w > 0.28 {
                Self::FlowerForest
            } else {
                Self::Forest
            }
        } else {
            // Hot / Desert / Savanna / Jungle edge
            if h < 0.05 {
                Self::Desert
            } else if h < 0.25 {
                Self::Savanna
            } else if h < 0.48 {
                Self::SparseJungle
            } else {
                Self::BambooJungle
            }
        }
    }

    /// Official MC `26.3` `minecraft:worldgen/biome` synchronized registry ID (`0..=66`).
    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::MushroomFields => bid::MUSHROOM_FIELDS,
            Self::DeepFrozenOcean => bid::DEEP_FROZEN_OCEAN,
            Self::FrozenOcean => bid::FROZEN_OCEAN,
            Self::DeepColdOcean => bid::DEEP_COLD_OCEAN,
            Self::ColdOcean => bid::COLD_OCEAN,
            Self::DeepOcean => bid::DEEP_OCEAN,
            Self::Ocean => bid::OCEAN,
            Self::DeepLukewarmOcean => bid::DEEP_LUKEWARM_OCEAN,
            Self::LukewarmOcean => bid::LUKEWARM_OCEAN,
            Self::WarmOcean => bid::WARM_OCEAN,
            Self::Beach => bid::BEACH,
            Self::SnowyBeach => bid::SNOWY_BEACH,
            Self::StonyShore => bid::STONY_SHORE,
            Self::River => bid::RIVER,
            Self::FrozenRiver => bid::FROZEN_RIVER,
            Self::LushCaves => bid::LUSH_CAVES,
            Self::DripstoneCaves => bid::DRIPSTONE_CAVES,
            Self::DeepDark => bid::DEEP_DARK,
            Self::SulfurCaves => bid::SULFUR_CAVES,
            Self::Plains => bid::PLAINS,
            Self::SunflowerPlains => bid::SUNFLOWER_PLAINS,
            Self::Meadow => bid::MEADOW,
            Self::Forest => bid::FOREST,
            Self::FlowerForest => bid::FLOWER_FOREST,
            Self::BirchForest => bid::BIRCH_FOREST,
            Self::OldGrowthBirchForest => bid::OLD_GROWTH_BIRCH_FOREST,
            Self::DarkForest => bid::DARK_FOREST,
            Self::DappledForest => bid::DAPPLED_FOREST,
            Self::PaleGarden => bid::PALE_GARDEN,
            Self::CherryGrove => bid::CHERRY_GROVE,
            Self::Taiga => bid::TAIGA,
            Self::OldGrowthPineTaiga => bid::OLD_GROWTH_PINE_TAIGA,
            Self::OldGrowthSpruceTaiga => bid::OLD_GROWTH_SPRUCE_TAIGA,
            Self::SnowyTaiga => bid::SNOWY_TAIGA,
            Self::SnowyPlains => bid::SNOWY_PLAINS,
            Self::IceSpikes => bid::ICE_SPIKES,
            Self::Grove => bid::GROVE,
            Self::Desert => bid::DESERT,
            Self::Savanna => bid::SAVANNA,
            Self::SavannaPlateau => bid::SAVANNA_PLATEAU,
            Self::WindsweptSavanna => bid::WINDSWEPT_SAVANNA,
            Self::Badlands => bid::BADLANDS,
            Self::WoodedBadlands => bid::WOODED_BADLANDS,
            Self::ErodedBadlands => bid::ERODED_BADLANDS,
            Self::Jungle => bid::JUNGLE,
            Self::SparseJungle => bid::SPARSE_JUNGLE,
            Self::BambooJungle => bid::BAMBOO_JUNGLE,
            Self::Swamp => bid::SWAMP,
            Self::MangroveSwamp => bid::MANGROVE_SWAMP,
            Self::WindsweptHills => bid::WINDSWEPT_HILLS,
            Self::WindsweptGravellyHills => bid::WINDSWEPT_GRAVELLY_HILLS,
            Self::WindsweptForest => bid::WINDSWEPT_FOREST,
            Self::SnowySlopes => bid::SNOWY_SLOPES,
            Self::FrozenPeaks => bid::FROZEN_PEAKS,
            Self::JaggedPeaks => bid::JAGGED_PEAKS,
            Self::StonyPeaks => bid::STONY_PEAKS,
        }
    }

    #[inline]
    pub const fn registry_name(self) -> &'static str {
        let idx = self.protocol_id() as usize;
        if idx < solara_data::biomes::BIOMES.len() {
            solara_data::biomes::BIOMES[idx].key
        } else {
            "minecraft:plains"
        }
    }

    #[inline]
    pub const fn is_ocean(self) -> bool {
        matches!(
            self,
            Self::Ocean
                | Self::DeepOcean
                | Self::ColdOcean
                | Self::DeepColdOcean
                | Self::FrozenOcean
                | Self::DeepFrozenOcean
                | Self::LukewarmOcean
                | Self::DeepLukewarmOcean
                | Self::WarmOcean
        )
    }

    #[inline]
    pub const fn is_snowy(self) -> bool {
        matches!(
            self,
            Self::SnowyPlains
                | Self::SnowyTaiga
                | Self::SnowyBeach
                | Self::SnowySlopes
                | Self::FrozenPeaks
                | Self::FrozenRiver
                | Self::FrozenOcean
                | Self::DeepFrozenOcean
                | Self::IceSpikes
                | Self::Grove
        )
    }

    /// Coarse fallback mapping into legacy 5-biome `SurfaceBiome`.
    #[inline]
    pub const fn to_surface_biome(self) -> SurfaceBiome {
        match self {
            Self::Desert
            | Self::Badlands
            | Self::WoodedBadlands
            | Self::ErodedBadlands
            | Self::Savanna
            | Self::SavannaPlateau
            | Self::WindsweptSavanna => SurfaceBiome::Desert,
            Self::SnowyTaiga
            | Self::SnowyPlains
            | Self::SnowyBeach
            | Self::SnowySlopes
            | Self::FrozenPeaks
            | Self::FrozenRiver
            | Self::FrozenOcean
            | Self::DeepFrozenOcean
            | Self::IceSpikes
            | Self::Grove => SurfaceBiome::SnowyTaiga,
            Self::StonyPeaks
            | Self::JaggedPeaks
            | Self::WindsweptHills
            | Self::WindsweptGravellyHills
            | Self::StonyShore => SurfaceBiome::RockyPeaks,
            Self::Forest
            | Self::FlowerForest
            | Self::BirchForest
            | Self::OldGrowthBirchForest
            | Self::DarkForest
            | Self::DappledForest
            | Self::PaleGarden
            | Self::CherryGrove
            | Self::Taiga
            | Self::OldGrowthPineTaiga
            | Self::OldGrowthSpruceTaiga
            | Self::Jungle
            | Self::SparseJungle
            | Self::BambooJungle
            | Self::Swamp
            | Self::MangroveSwamp
            | Self::WindsweptForest => SurfaceBiome::Forest,
            _ => SurfaceBiome::Plains,
        }
    }
}

/// All 5 official Minecraft: Java Edition `26.3` Nether biomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetherBiome {
    NetherWastes,
    SoulSandValley,
    CrimsonForest,
    WarpedForest,
    BasaltDeltas,
}

impl NetherBiome {
    pub fn classify(temperature: f64, humidity: f64, dist_from_origin: f64) -> Self {
        if dist_from_origin < 28.0 {
            return Self::NetherWastes;
        }
        if temperature > 0.34 {
            Self::CrimsonForest
        } else if temperature < -0.34 {
            Self::SoulSandValley
        } else if humidity > 0.30 {
            Self::WarpedForest
        } else if humidity < -0.32 {
            Self::BasaltDeltas
        } else {
            Self::NetherWastes
        }
    }

    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::BasaltDeltas => bid::BASALT_DELTAS,
            Self::CrimsonForest => bid::CRIMSON_FOREST,
            Self::NetherWastes => bid::NETHER_WASTES,
            Self::SoulSandValley => bid::SOUL_SAND_VALLEY,
            Self::WarpedForest => bid::WARPED_FOREST,
        }
    }

    #[inline]
    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::BasaltDeltas => "minecraft:basalt_deltas",
            Self::CrimsonForest => "minecraft:crimson_forest",
            Self::NetherWastes => "minecraft:nether_wastes",
            Self::SoulSandValley => "minecraft:soul_sand_valley",
            Self::WarpedForest => "minecraft:warped_forest",
        }
    }
}

/// Official Minecraft: Java Edition `26.3` End biomes (`synchronized_registries.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndBiome {
    TheEnd,
    EndHighlands,
    EndMidlands,
    EndBarrens,
    SmallEndIslands,
}

impl EndBiome {
    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::EndBarrens => bid::END_BARRENS,
            Self::EndHighlands => bid::END_HIGHLANDS,
            Self::EndMidlands => bid::END_MIDLANDS,
            Self::SmallEndIslands => bid::SMALL_END_ISLANDS,
            Self::TheEnd => bid::THE_END,
        }
    }

    #[inline]
    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::EndBarrens => "minecraft:end_barrens",
            Self::EndHighlands => "minecraft:end_highlands",
            Self::EndMidlands => "minecraft:end_midlands",
            Self::SmallEndIslands => "minecraft:small_end_islands",
            Self::TheEnd => "minecraft:the_end",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_56_overworld_biomes_have_unique_valid_protocol_ids() {
        let mut ids = HashSet::new();
        for &b in OverworldBiome::ALL {
            let id = b.protocol_id();
            assert!(id < solara_data::biomes::TOTAL_BIOMES as u32);
            assert!(ids.insert(id), "duplicate protocol id {id} for {b:?}");
            assert!(solara_data::biomes::biome_by_id(id).is_some());
        }
        assert_eq!(ids.len(), 56);
    }

    #[test]
    fn multi_noise_router_reaches_50_plus_biomes_across_parameter_space() {
        let mut seen = HashSet::new();
        let grid = [-0.9, -0.65, -0.35, -0.15, 0.0, 0.15, 0.35, 0.55, 0.78];
        let wgrid = [-0.85, -0.66, -0.40, -0.25, 0.0, 0.25, 0.40, 0.66, 0.85];
        for &t in &grid {
            for &h in &grid {
                for &c in &[-0.9, -0.55, -0.3, -0.15, 0.15, 0.45] {
                    for &e in &[-0.55, -0.3, 0.0, 0.65] {
                        for &w in &wgrid {
                            let b = OverworldBiome::classify(
                                OverworldNoiseParams {
                                    temperature: t,
                                    humidity: h,
                                    continentalness: c,
                                    erosion: e,
                                    weirdness: w,
                                    depth: 0.0,
                                },
                                128.0,
                            );
                            seen.insert(b);
                        }
                    }
                }
            }
        }
        // Sample cave depths too
        for &(t, h, c, w, d) in &[
            (0.0, 0.0, 0.0, 0.0, 0.55),
            (0.0, 0.6, 0.0, 0.0, 0.35),
            (0.2, 0.0, 0.5, 0.0, 0.35),
            (0.1, 0.0, 0.0, 0.5, 0.35),
        ] {
            seen.insert(OverworldBiome::classify(
                OverworldNoiseParams {
                    temperature: t,
                    humidity: h,
                    continentalness: c,
                    erosion: -0.35,
                    weirdness: w,
                    depth: d,
                },
                128.0,
            ));
        }
        let missing: Vec<_> = OverworldBiome::ALL
            .iter()
            .copied()
            .filter(|b| !seen.contains(b))
            .collect();
        assert!(
            seen.len() >= 54,
            "expected >=54 reachable Overworld biomes, got {} (missing: {:?})",
            seen.len(),
            missing
        );
    }
}
