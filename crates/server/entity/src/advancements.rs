//! Core MC `26.3` progression advancements and player statistics tracking.

use std::collections::BTreeSet;

/// Official progression advancement definitions `(key, display_title)`.
pub const CORE_ADVANCEMENTS: &[(&str, &str)] = &[
    ("minecraft:story/root", "Minecraft"),
    ("minecraft:story/mine_stone", "Stone Age"),
    ("minecraft:story/upgrade_tools", "Getting an Upgrade"),
    ("minecraft:story/smelt_iron", "Acquire Hardware"),
    ("minecraft:story/mine_diamond", "Diamonds!"),
    ("minecraft:story/enter_the_nether", "We Need to Go Deeper"),
    ("minecraft:nether/obtain_blaze_rod", "Into Fire"),
    ("minecraft:nether/summon_wither", "Withering Heights"),
    ("minecraft:story/follow_ender_eye", "Eye Spy"),
    ("minecraft:story/enter_the_end", "The End?"),
    ("minecraft:end/kill_dragon", "Free the End"),
    ("minecraft:end/find_end_city", "The City at the End"),
    ("minecraft:end/elytra", "Sky's the Limit"),
    ("minecraft:end/levitate", "Great View From Up Here"),
    ("minecraft:adventure/trade", "What a Deal!"),
    ("minecraft:adventure/voluntary_exile", "Voluntary Exile"),
    (
        "minecraft:adventure/hero_of_the_village",
        "Hero of the Village",
    ),
    ("minecraft:adventure/totem_of_undying", "Postmortal"),
    ("minecraft:adventure/throw_trident", "A Throwaway Joke"),
    (
        "minecraft:adventure/very_very_frightening",
        "Very Very Frightening",
    ),
    ("minecraft:husbandry/tactical_fishing", "Tactical Fishing"),
    ("minecraft:adventure/avoid_vibration", "Sneak 100"),
    (
        "minecraft:adventure/kill_mob_near_sculk_catalyst",
        "It Spreads",
    ),
    (
        "minecraft:adventure/minecraft_trials_edition",
        "Minecraft: Trial(s) Edition",
    ),
    (
        "minecraft:adventure/under_lock_and_key",
        "Under Lock and Key",
    ),
    ("minecraft:adventure/revaulting", "Revaulting"),
    ("minecraft:adventure/blowback", "Blowback"),
    (
        "minecraft:adventure/who_needs_rockets",
        "Who Needs Rockets?",
    ),
    ("minecraft:adventure/overoverkill", "Over-Overkill"),
];

pub fn advancement_title(key: &str) -> &'static str {
    CORE_ADVANCEMENTS
        .iter()
        .find(|&&(k, _)| k == key)
        .map(|&(_, t)| t)
        .unwrap_or("Advancement")
}

/// Per-player unlocked advancements.
#[derive(Debug, Clone, Default)]
pub struct PlayerAdvancements {
    unlocked: BTreeSet<&'static str>,
}

impl PlayerAdvancements {
    pub fn new() -> Self {
        let mut s = Self::default();
        s.unlocked.insert("minecraft:story/root");
        s
    }

    /// Grants `key` if not yet unlocked. Returns `Some(display_title)` on first unlock.
    pub fn grant(&mut self, key: &'static str) -> Option<&'static str> {
        if self.unlocked.insert(key) {
            Some(advancement_title(key))
        } else {
            None
        }
    }

    pub fn has(&self, key: &str) -> bool {
        self.unlocked.contains(key)
    }

    pub fn count(&self) -> usize {
        self.unlocked.len()
    }

    pub fn unlocked_keys(&self) -> Vec<&'static str> {
        self.unlocked.iter().copied().collect()
    }
}

/// Per-player cumulative survival statistics.
#[derive(Debug, Clone, Default)]
pub struct PlayerStats {
    pub blocks_mined: u64,
    pub mobs_killed: u64,
    pub deaths: u64,
    pub distance_cm: u64,
    pub play_time_ticks: u64,
    pub times_slept: u64,
    pub dragons_slain: u64,
    pub pearls_thrown: u64,
    pub trades_completed: u64,
    pub raids_won: u64,
}

impl PlayerStats {
    pub fn format_summary(&self) -> String {
        format!(
            "Mined: {} | Kills: {} | Deaths: {} | Dist: {}m | Dragons: {} | Pearls: {} | Trades: {} | Raids: {}",
            self.blocks_mined,
            self.mobs_killed,
            self.deaths,
            self.distance_cm / 100,
            self.dragons_slain,
            self.pearls_thrown,
            self.trades_completed,
            self.raids_won,
        )
    }
}
