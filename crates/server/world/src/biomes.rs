//! Multi-biome climate classification (temperature + humidity FBM) for Overworld worldgen.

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
        // Keep the immediate spawn sanctuary pleasant green Plains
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

    /// Official MC `26.3` `minecraft:worldgen/biome` synchronized registry ID (`synchronized_registries.json`).
    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::Plains => 41,
            Self::Forest => 22,
            Self::Desert => 15,
            Self::SnowyTaiga => 49,
            Self::RockyPeaks => 52,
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
    /// Classifies `(temperature, humidity)` noise samples in `[-1.0, 1.0]` into one of the 5 Nether biomes.
    pub fn classify(temperature: f64, humidity: f64, dist_from_origin: f64) -> Self {
        // Keep origin welcoming as classic Nether Wastes so portals land in recognizable terrain.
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

    /// Official MC `26.3` `minecraft:worldgen/biome` synchronized registry ID (`synchronized_registries.json`).
    #[inline]
    pub const fn protocol_id(self) -> u32 {
        match self {
            Self::BasaltDeltas => 2,
            Self::CrimsonForest => 7,
            Self::NetherWastes => 35,
            Self::SoulSandValley => 50,
            Self::WarpedForest => 61,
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
            Self::EndBarrens => 17,
            Self::EndHighlands => 18,
            Self::EndMidlands => 19,
            Self::SmallEndIslands => 45,
            Self::TheEnd => 58,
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
