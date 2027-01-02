//! Villager professions (`15`), deterministic trading tables, restocking, gossip reputation,
//! Wandering Trader offers, Pillager Raids with waves & bossbar progress, and Totem of Undying.

use solara_data::generated_items::id as item_id;
use solara_data::{VillagerProfession, VillagerType};
use std::collections::HashMap;
use uuid::Uuid;

/// XP thresholds for villager trading tiers `1..=5` (Novice, Apprentice, Journeyman, Expert, Master).
pub const VILLAGER_LEVEL_XP: [i32; 5] = [0, 10, 70, 150, 250];

/// Single merchant trade offer mirroring MC `26.3` `MerchantOffer`.
#[derive(Debug, Clone, PartialEq)]
pub struct MerchantTrade {
    pub cost_a_item: u32,
    pub cost_a_count: u8,
    pub cost_b_item: Option<u32>,
    pub cost_b_count: u8,
    pub result_item: u32,
    pub result_count: u8,
    pub uses: i32,
    pub max_uses: i32,
    pub xp_reward: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
}

impl MerchantTrade {
    pub const fn simple(
        cost_a_item: u32,
        cost_a_count: u8,
        result_item: u32,
        result_count: u8,
        max_uses: i32,
        xp_reward: i32,
    ) -> Self {
        Self {
            cost_a_item,
            cost_a_count,
            cost_b_item: None,
            cost_b_count: 0,
            result_item,
            result_count,
            uses: 0,
            max_uses,
            xp_reward,
            special_price_diff: 0,
            price_multiplier: 0.05,
            demand: 0,
        }
    }

    pub const fn with_cost_b(mut self, item: u32, count: u8) -> Self {
        self.cost_b_item = Some(item);
        self.cost_b_count = count;
        self
    }

    #[inline]
    pub const fn is_out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }

    fn computed_cost_a(&self, reputation: i32, hero_level: Option<u8>, extra_diff: i32) -> u8 {
        let base = i32::from(self.cost_a_count);
        let mult = if self.price_multiplier.is_finite() {
            self.price_multiplier.max(0.0)
        } else {
            0.0
        };
        let demand_adj = ((self.demand.max(0) as f32) * mult * (base as f32)).floor() as i32;
        let rep_adj = -((reputation.clamp(-100, 100) as f32) * mult * 2.0) as i32;
        let hero_adj = match hero_level {
            Some(lvl) if lvl > 0 => {
                let pct = (0.30 + 0.0625 * f32::from(lvl.saturating_sub(1))).min(0.99);
                -((base as f32) * pct).floor() as i32
            }
            _ => 0,
        };
        base.saturating_add(demand_adj)
            .saturating_add(rep_adj)
            .saturating_add(hero_adj)
            .saturating_add(extra_diff)
            .clamp(1, 64) as u8
    }

    /// Computes effective discounted/marked-up cost A accounting for demand, reputation, & Hero of the Village.
    pub fn effective_cost_a(&self, reputation: i32, hero_level: Option<u8>) -> u8 {
        self.computed_cost_a(reputation, hero_level, self.special_price_diff)
    }

    pub fn recompute_special_price(&mut self, reputation: i32, hero_level: Option<u8>) {
        let base = i32::from(self.cost_a_count);
        let eff = i32::from(self.computed_cost_a(reputation, hero_level, 0));
        self.special_price_diff = eff - base;
    }
}

/// Persistent per-villager (or wandering trader) profession, tier, trades, gossip, and restock state.
#[derive(Debug, Clone)]
pub struct VillagerState {
    pub profession: VillagerProfession,
    pub villager_type: VillagerType,
    pub is_wandering: bool,
    pub level: u8,
    pub xp: i32,
    pub trades: Vec<MerchantTrade>,
    pub restocks_today: u8,
    pub last_restock_day: i64,
    pub gossip_reputation: HashMap<Uuid, i32>,
    pub home_bed: Option<(i32, i32, i32)>,
    pub workstation: Option<(i32, i32, i32)>,
}

impl VillagerState {
    pub fn new(profession: VillagerProfession, villager_type: VillagerType, seed: u64) -> Self {
        let mut s = Self {
            profession,
            villager_type,
            is_wandering: false,
            level: 1,
            xp: 0,
            trades: Vec::new(),
            restocks_today: 0,
            last_restock_day: -1,
            gossip_reputation: HashMap::new(),
            home_bed: None,
            workstation: None,
        };
        if profession.can_trade() {
            s.unlock_tier_trades(1, seed);
        }
        s
    }

    pub fn new_wandering_trader(seed: u64) -> Self {
        let mut s = Self {
            profession: VillagerProfession::None,
            villager_type: VillagerType::Plains,
            is_wandering: true,
            level: 1,
            xp: 0,
            trades: wandering_trader_trades(seed),
            restocks_today: 0,
            last_restock_day: 0,
            gossip_reputation: HashMap::new(),
            home_bed: None,
            workstation: None,
        };
        s.trades.truncate(6);
        s
    }

    pub fn assign_profession(&mut self, profession: VillagerProfession, seed: u64) {
        if self.is_wandering || self.xp > 0 {
            return;
        }
        self.profession = profession;
        self.level = 1;
        self.trades.clear();
        if profession.can_trade() {
            self.unlock_tier_trades(1, seed);
        }
    }

    pub fn reputation_for(&self, player_uuid: Uuid) -> i32 {
        self.gossip_reputation
            .get(&player_uuid)
            .copied()
            .unwrap_or(0)
    }

    pub fn adjust_gossip(&mut self, player_uuid: Uuid, delta: i32) {
        let entry = self.gossip_reputation.entry(player_uuid).or_insert(0);
        *entry = entry.saturating_add(delta).clamp(-100, 100);
    }

    /// Restocks all out-of-stock offers up to twice per Minecraft day (`24_000` ticks).
    pub fn restock_if_due(&mut self, day_time: i64) -> bool {
        if self.is_wandering || !self.profession.can_trade() {
            return false;
        }
        let day = day_time.div_euclid(24_000);
        let tod = day_time.rem_euclid(24_000);
        if day != self.last_restock_day {
            self.restocks_today = 0;
            self.last_restock_day = day;
        }
        // Vanilla working window: 2000..9000 ticks
        if self.restocks_today >= 2 || !(2000..=11_000).contains(&tod) {
            return false;
        }
        let mut restocked = false;
        for trade in &mut self.trades {
            if trade.uses > 0 {
                trade.demand = trade
                    .demand
                    .saturating_add(trade.uses.saturating_mul(2))
                    .saturating_sub(trade.max_uses)
                    .max(0);
                trade.uses = 0;
                restocked = true;
            }
        }
        if restocked {
            self.restocks_today += 1;
        }
        restocked
    }

    /// Unlocks trade offers for `tier` (`1..=5`).
    pub fn unlock_tier_trades(&mut self, tier: u8, seed: u64) {
        let new_trades = trades_for_profession_tier(self.profession, tier, seed);
        self.trades.extend(new_trades);
    }

    /// Records a completed trade for `player_uuid`, awards villager XP, gossip bonus, and levels up if threshold reached.
    /// Returns `true` if villager leveled up!
    pub fn record_trade(&mut self, trade_idx: usize, player_uuid: Uuid, seed: u64) -> bool {
        let Some(trade) = self.trades.get_mut(trade_idx) else {
            return false;
        };
        if trade.is_out_of_stock() {
            return false;
        }
        trade.uses = trade.uses.saturating_add(1).min(trade.max_uses);
        let xp_gain = trade.xp_reward;
        if self.is_wandering {
            return false;
        }
        self.xp = self.xp.saturating_add(xp_gain);
        self.adjust_gossip(player_uuid, 2);

        let mut leveled_up = false;
        while usize::from(self.level) < VILLAGER_LEVEL_XP.len()
            && self.xp >= VILLAGER_LEVEL_XP[usize::from(self.level)]
        {
            self.level += 1;
            self.unlock_tier_trades(self.level, seed ^ u64::from(self.level));
            leveled_up = true;
        }
        leveled_up
    }

    /// Builds a snapshot of trades with player-specific reputation & Hero of the Village discounts applied.
    pub fn personalized_trades(
        &self,
        player_uuid: Uuid,
        hero_level: Option<u8>,
    ) -> Vec<MerchantTrade> {
        let rep = self.reputation_for(player_uuid);
        self.trades
            .iter()
            .map(|t| {
                let mut c = t.clone();
                c.recompute_special_price(rep, hero_level);
                c
            })
            .collect()
    }
}

/// Generates authentic MC `26.3` trade pools for all `15` villager professions across tiers `1..=5`.
pub fn trades_for_profession_tier(
    profession: VillagerProfession,
    tier: u8,
    _seed: u64,
) -> Vec<MerchantTrade> {
    use VillagerProfession as P;
    match (profession, tier) {
        // 1. Armorer
        (P::Armorer, 1) => vec![
            MerchantTrade::simple(item_id::COAL, 15, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 5, item_id::IRON_HELMET, 1, 12, 1),
        ],
        (P::Armorer, 2) => vec![
            MerchantTrade::simple(item_id::IRON_INGOT, 4, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 36, item_id::BELL, 1, 12, 5),
        ],
        (P::Armorer, 3) => vec![
            MerchantTrade::simple(item_id::LAVA_BUCKET, 1, item_id::EMERALD, 1, 12, 20),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::CHAINMAIL_HELMET, 1, 12, 10),
        ],
        (P::Armorer, 4) => vec![
            MerchantTrade::simple(item_id::DIAMOND, 1, item_id::EMERALD, 1, 12, 30),
            MerchantTrade::simple(item_id::EMERALD, 19, item_id::DIAMOND_BOOTS, 1, 3, 15),
        ],
        (P::Armorer, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            28,
            item_id::DIAMOND_CHESTPLATE,
            1,
            3,
            30,
        )],

        // 2. Butcher
        (P::Butcher, 1) => vec![
            MerchantTrade::simple(item_id::CHICKEN, 14, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::COOKED_PORKCHOP, 5, 16, 1),
        ],
        (P::Butcher, 2) => vec![
            MerchantTrade::simple(item_id::COAL, 15, item_id::EMERALD, 1, 16, 10),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::COOKED_CHICKEN, 8, 16, 5),
        ],
        (P::Butcher, 3) => vec![MerchantTrade::simple(
            item_id::MUTTON,
            7,
            item_id::EMERALD,
            1,
            16,
            20,
        )],
        (P::Butcher, 4) => vec![MerchantTrade::simple(
            item_id::DRIED_KELP_BLOCK,
            10,
            item_id::EMERALD,
            1,
            12,
            30,
        )],
        (P::Butcher, 5) => vec![MerchantTrade::simple(
            item_id::SWEET_BERRIES,
            10,
            item_id::EMERALD,
            1,
            12,
            30,
        )],

        // 3. Cartographer
        (P::Cartographer, 1) => vec![
            MerchantTrade::simple(item_id::PAPER, 24, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 7, item_id::MAP, 1, 12, 1),
        ],
        (P::Cartographer, 2) => vec![
            MerchantTrade::simple(item_id::GLASS_PANE, 11, item_id::EMERALD, 1, 16, 10),
            MerchantTrade::simple(item_id::EMERALD, 13, item_id::FILLED_MAP, 1, 12, 5)
                .with_cost_b(item_id::COMPASS, 1),
        ],
        (P::Cartographer, 3) => vec![MerchantTrade::simple(
            item_id::COMPASS,
            1,
            item_id::EMERALD,
            1,
            12,
            20,
        )],
        (P::Cartographer, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            7,
            item_id::ITEM_FRAME,
            1,
            12,
            15,
        )],
        (P::Cartographer, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            8,
            item_id::GLOBE_BANNER_PATTERN,
            1,
            12,
            30,
        )],

        // 4. Cleric
        (P::Cleric, 1) => vec![
            MerchantTrade::simple(item_id::ROTTEN_FLESH, 32, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::REDSTONE, 2, 12, 1),
        ],
        (P::Cleric, 2) => vec![
            MerchantTrade::simple(item_id::GOLD_INGOT, 3, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::LAPIS_LAZULI, 1, 12, 5),
        ],
        (P::Cleric, 3) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            4,
            item_id::GLOWSTONE,
            1,
            12,
            10,
        )],
        (P::Cleric, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            5,
            item_id::ENDER_PEARL,
            1,
            12,
            15,
        )],
        (P::Cleric, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            3,
            item_id::EXPERIENCE_BOTTLE,
            1,
            12,
            30,
        )],

        // 5. Farmer
        (P::Farmer, 1) => vec![
            MerchantTrade::simple(item_id::WHEAT, 20, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::BREAD, 6, 16, 1),
        ],
        (P::Farmer, 2) => vec![
            MerchantTrade::simple(item_id::PUMPKIN, 6, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::PUMPKIN_PIE, 4, 12, 5),
        ],
        (P::Farmer, 3) => vec![
            MerchantTrade::simple(item_id::MELON, 4, item_id::EMERALD, 1, 12, 20),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::COOKIE, 18, 12, 10),
        ],
        (P::Farmer, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            1,
            item_id::CAKE,
            1,
            12,
            15,
        )],
        (P::Farmer, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            3,
            item_id::GOLDEN_CARROT,
            3,
            12,
            30,
        )],

        // 6. Fisherman
        (P::Fisherman, 1) => vec![
            MerchantTrade::simple(item_id::STRING, 20, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::COOKED_COD, 6, 16, 1)
                .with_cost_b(item_id::COD, 6),
        ],
        (P::Fisherman, 2) => vec![
            MerchantTrade::simple(item_id::COD, 15, item_id::EMERALD, 1, 16, 10),
            MerchantTrade::simple(item_id::EMERALD, 2, item_id::CAMPFIRE, 1, 12, 5),
        ],
        (P::Fisherman, 3) => vec![MerchantTrade::simple(
            item_id::SALMON,
            13,
            item_id::EMERALD,
            1,
            16,
            20,
        )],
        (P::Fisherman, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            8,
            item_id::FISHING_ROD,
            1,
            3,
            15,
        )],
        (P::Fisherman, 5) => vec![MerchantTrade::simple(
            item_id::OAK_BOAT,
            1,
            item_id::EMERALD,
            1,
            12,
            30,
        )],

        // 7. Fletcher
        (P::Fletcher, 1) => vec![
            MerchantTrade::simple(item_id::STICK, 32, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::ARROW, 16, 12, 1),
        ],
        (P::Fletcher, 2) => vec![
            MerchantTrade::simple(item_id::FLINT, 26, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 2, item_id::BOW, 1, 12, 5),
        ],
        (P::Fletcher, 3) => vec![
            MerchantTrade::simple(item_id::STRING, 14, item_id::EMERALD, 1, 16, 20),
            MerchantTrade::simple(item_id::EMERALD, 3, item_id::CROSSBOW, 1, 12, 10),
        ],
        (P::Fletcher, 4) => vec![MerchantTrade::simple(
            item_id::FEATHER,
            24,
            item_id::EMERALD,
            1,
            16,
            30,
        )],
        (P::Fletcher, 5) => vec![
            MerchantTrade::simple(item_id::EMERALD, 2, item_id::TIPPED_ARROW, 5, 12, 30)
                .with_cost_b(item_id::ARROW, 5),
        ],

        // 8. Leatherworker
        (P::Leatherworker, 1) => vec![
            MerchantTrade::simple(item_id::LEATHER, 6, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 3, item_id::LEATHER_LEGGINGS, 1, 12, 1),
        ],
        (P::Leatherworker, 2) => vec![
            MerchantTrade::simple(item_id::FLINT, 26, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 7, item_id::LEATHER_CHESTPLATE, 1, 12, 5),
        ],
        (P::Leatherworker, 3) => vec![MerchantTrade::simple(
            item_id::RABBIT_HIDE,
            9,
            item_id::EMERALD,
            1,
            12,
            20,
        )],
        (P::Leatherworker, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            6,
            item_id::LEATHER_HORSE_ARMOR,
            1,
            12,
            15,
        )],
        (P::Leatherworker, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            6,
            item_id::SADDLE,
            1,
            12,
            30,
        )],

        // 9. Librarian
        (P::Librarian, 1) => vec![
            MerchantTrade::simple(item_id::PAPER, 24, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 9, item_id::BOOKSHELF, 1, 12, 1),
        ],
        (P::Librarian, 2) => vec![
            MerchantTrade::simple(item_id::BOOK, 4, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::LANTERN, 1, 12, 5),
        ],
        (P::Librarian, 3) => vec![
            MerchantTrade::simple(item_id::INK_SAC, 5, item_id::EMERALD, 1, 12, 20),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::GLASS, 4, 12, 10),
        ],
        (P::Librarian, 4) => vec![
            MerchantTrade::simple(item_id::WRITABLE_BOOK, 2, item_id::EMERALD, 1, 12, 30),
            MerchantTrade::simple(item_id::EMERALD, 5, item_id::CLOCK, 1, 12, 15),
        ],
        (P::Librarian, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            20,
            item_id::NAME_TAG,
            1,
            12,
            30,
        )],

        // 10. Mason
        (P::Mason, 1) => vec![
            MerchantTrade::simple(item_id::CLAY_BALL, 10, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::BRICK, 10, 16, 1),
        ],
        (P::Mason, 2) => vec![
            MerchantTrade::simple(item_id::STONE, 20, item_id::EMERALD, 1, 16, 10),
            MerchantTrade::simple(
                item_id::EMERALD,
                1,
                item_id::CHISELED_STONE_BRICKS,
                4,
                16,
                5,
            ),
        ],
        (P::Mason, 3) => vec![MerchantTrade::simple(
            item_id::GRANITE,
            16,
            item_id::EMERALD,
            1,
            16,
            20,
        )],
        (P::Mason, 4) => vec![MerchantTrade::simple(
            item_id::QUARTZ,
            12,
            item_id::EMERALD,
            1,
            12,
            30,
        )],
        (P::Mason, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            1,
            item_id::QUARTZ_BLOCK,
            1,
            12,
            30,
        )],

        // 11. Shepherd
        (P::Shepherd, 1) => vec![
            MerchantTrade::simple(item_id::WHITE_WOOL, 18, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 2, item_id::SHEARS, 1, 12, 1),
        ],
        (P::Shepherd, 2) => vec![
            MerchantTrade::simple(item_id::WHITE_DYE, 12, item_id::EMERALD, 1, 16, 10),
            MerchantTrade::simple(item_id::EMERALD, 3, item_id::WHITE_BED, 1, 12, 5),
        ],
        (P::Shepherd, 3) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            3,
            item_id::RED_BANNER,
            1,
            12,
            10,
        )],
        (P::Shepherd, 4) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            3,
            item_id::BLUE_CARPET,
            4,
            12,
            15,
        )],
        (P::Shepherd, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            2,
            item_id::PAINTING,
            3,
            12,
            30,
        )],

        // 12. Toolsmith
        (P::Toolsmith, 1) => vec![
            MerchantTrade::simple(item_id::COAL, 15, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 1, item_id::STONE_PICKAXE, 1, 12, 1),
        ],
        (P::Toolsmith, 2) => vec![
            MerchantTrade::simple(item_id::IRON_INGOT, 4, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 36, item_id::BELL, 1, 12, 5),
        ],
        (P::Toolsmith, 3) => vec![
            MerchantTrade::simple(item_id::FLINT, 30, item_id::EMERALD, 1, 12, 20),
            MerchantTrade::simple(item_id::EMERALD, 12, item_id::IRON_PICKAXE, 1, 3, 10),
        ],
        (P::Toolsmith, 4) => vec![
            MerchantTrade::simple(item_id::DIAMOND, 1, item_id::EMERALD, 1, 12, 30),
            MerchantTrade::simple(item_id::EMERALD, 17, item_id::DIAMOND_SHOVEL, 1, 3, 15),
        ],
        (P::Toolsmith, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            24,
            item_id::DIAMOND_PICKAXE,
            1,
            3,
            30,
        )],

        // 13. Weaponsmith
        (P::Weaponsmith, 1) => vec![
            MerchantTrade::simple(item_id::COAL, 15, item_id::EMERALD, 1, 16, 2),
            MerchantTrade::simple(item_id::EMERALD, 3, item_id::IRON_AXE, 1, 12, 1),
        ],
        (P::Weaponsmith, 2) => vec![
            MerchantTrade::simple(item_id::IRON_INGOT, 4, item_id::EMERALD, 1, 12, 10),
            MerchantTrade::simple(item_id::EMERALD, 36, item_id::BELL, 1, 12, 5),
        ],
        (P::Weaponsmith, 3) => vec![MerchantTrade::simple(
            item_id::FLINT,
            24,
            item_id::EMERALD,
            1,
            12,
            20,
        )],
        (P::Weaponsmith, 4) => vec![
            MerchantTrade::simple(item_id::DIAMOND, 1, item_id::EMERALD, 1, 12, 30),
            MerchantTrade::simple(item_id::EMERALD, 18, item_id::DIAMOND_AXE, 1, 3, 15),
        ],
        (P::Weaponsmith, 5) => vec![MerchantTrade::simple(
            item_id::EMERALD,
            22,
            item_id::DIAMOND_SWORD,
            1,
            3,
            30,
        )],

        // None / Nitwit / unknown tier
        _ => Vec::new(),
    }
}

/// Exotic stock carried by a Wandering Trader.
pub fn wandering_trader_trades(seed: u64) -> Vec<MerchantTrade> {
    let mut pool = vec![
        MerchantTrade::simple(item_id::EMERALD, 1, item_id::OAK_SAPLING, 1, 8, 0),
        MerchantTrade::simple(item_id::EMERALD, 3, item_id::MOSS_BLOCK, 2, 5, 0),
        MerchantTrade::simple(item_id::EMERALD, 1, item_id::SAND, 8, 8, 0),
        MerchantTrade::simple(item_id::EMERALD, 5, item_id::BLUE_ICE, 1, 6, 0),
        MerchantTrade::simple(item_id::EMERALD, 4, item_id::SLIME_BALL, 1, 5, 0),
        MerchantTrade::simple(item_id::EMERALD, 2, item_id::GLOWSTONE, 1, 5, 0),
        MerchantTrade::simple(item_id::EMERALD, 1, item_id::SUGAR_CANE, 1, 8, 0),
        MerchantTrade::simple(item_id::EMERALD, 3, item_id::PACKED_ICE, 1, 6, 0),
    ];
    let shift = (seed as usize) % pool.len();
    pool.rotate_left(shift);
    pool
}

/// Active wave composition entry for a village raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaiderType {
    Pillager,
    Vindicator,
    Witch,
    Ravager,
    Evoker,
}

/// Returns the list of raiders to spawn for `wave` (`1..=total_waves`).
pub fn raid_wave_roster(wave: u8) -> Vec<RaiderType> {
    use RaiderType as R;
    match wave {
        1 => vec![R::Pillager, R::Pillager, R::Pillager, R::Pillager],
        2 => vec![R::Pillager, R::Pillager, R::Vindicator, R::Vindicator],
        3 => vec![R::Pillager, R::Pillager, R::Witch, R::Ravager],
        4 => vec![R::Pillager, R::Vindicator, R::Vindicator, R::Witch],
        5 => vec![R::Pillager, R::Vindicator, R::Evoker, R::Ravager],
        6 => vec![
            R::Vindicator,
            R::Vindicator,
            R::Witch,
            R::Evoker,
            R::Ravager,
        ],
        _ => vec![
            R::Pillager,
            R::Vindicator,
            R::Vindicator,
            R::Witch,
            R::Evoker,
            R::Ravager,
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaidStatus {
    Preparing,
    Ongoing,
    Victory,
    Loss,
}

/// Server-authoritative village Raid state machine with multi-wave progression and bossbar tracking.
#[derive(Debug, Clone)]
pub struct ActiveRaid {
    pub boss_uuid: Uuid,
    pub center: (i32, i32, i32),
    pub wave: u8,
    pub total_waves: u8,
    pub prep_ticks: u16,
    pub status: RaidStatus,
    pub raider_entity_ids: Vec<i32>,
    pub wave_total_hp: f32,
    pub participants: Vec<Uuid>,
    pub celebration_ticks: u16,
}

impl ActiveRaid {
    pub fn new(center: (i32, i32, i32), bad_omen_level: u8, starter_uuid: Uuid) -> Self {
        let total_waves = (3 + bad_omen_level.min(4)).clamp(3, 7);
        Self {
            boss_uuid: Uuid::new_v4(),
            center,
            wave: 0,
            total_waves,
            prep_ticks: 60, // 3 seconds horn buildup
            status: RaidStatus::Preparing,
            raider_entity_ids: Vec::new(),
            wave_total_hp: 1.0,
            participants: vec![starter_uuid],
            celebration_ticks: 0,
        }
    }

    pub fn boss_title(&self) -> String {
        match self.status {
            RaidStatus::Preparing | RaidStatus::Ongoing => {
                format!("Raid - Wave {}/{}", self.wave.max(1), self.total_waves)
            }
            RaidStatus::Victory => "Raid - Victory".to_string(),
            RaidStatus::Loss => "Raid - Defeat".to_string(),
        }
    }

    pub fn progress_from_remaining_hp(&self, remaining_hp: f32) -> f32 {
        match self.status {
            RaidStatus::Preparing => 1.0 - (f32::from(self.prep_ticks) / 60.0).clamp(0.0, 1.0),
            RaidStatus::Ongoing => {
                if !self.wave_total_hp.is_finite()
                    || self.wave_total_hp <= 0.0
                    || !remaining_hp.is_finite()
                {
                    0.0
                } else {
                    (remaining_hp / self.wave_total_hp).clamp(0.0, 1.0)
                }
            }
            RaidStatus::Victory => 1.0,
            RaidStatus::Loss => 0.0,
        }
    }

    pub fn register_participant(&mut self, uuid: Uuid) {
        if !self.participants.contains(&uuid) {
            self.participants.push(uuid);
        }
    }

    pub fn on_raider_removed(&mut self, entity_id: i32) {
        self.raider_entity_ids.retain(|&id| id != entity_id);
        if self.status == RaidStatus::Ongoing && self.raider_entity_ids.is_empty() {
            if self.wave >= self.total_waves {
                self.status = RaidStatus::Victory;
                self.celebration_ticks = 200; // 10 seconds victory banner
            } else {
                self.status = RaidStatus::Preparing;
                self.prep_ticks = 80; // 4 seconds between waves
            }
        }
    }
}

/// Checks if a player holding a `TOTEM_OF_UNDYING` would be saved from fatal damage.
/// Returns `Some(offhand_used)` (`false` = mainhand, `true` = offhand).
pub const fn check_totem_save(mainhand_item: u32, offhand_item: u32) -> Option<bool> {
    if mainhand_item == item_id::TOTEM_OF_UNDYING {
        Some(false)
    } else if offhand_item == item_id::TOTEM_OF_UNDYING {
        Some(true)
    } else {
        None
    }
}
