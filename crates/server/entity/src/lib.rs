//! Survival player vitals (health, hunger, fall damage), melee combat knockback,
//! floating item drops, and Folia-region-safe mob AI for Solara-Server.

pub mod advancements;
pub mod catalog;
pub mod combat;
pub mod dragon;
pub mod item_drop;
pub mod mob;
pub mod trial;
pub mod vehicle;
pub mod village;
pub mod vitals;
pub mod warden;
pub mod xp_orb;

pub use advancements::{CORE_ADVANCEMENTS, PlayerAdvancements, PlayerStats, advancement_title};
pub use catalog::{
    is_friendly_mob_type, is_hostile_entity_type, spec_for_key, spec_for_protocol_id,
    total_supported_entity_types,
};
pub use combat::compute_melee_knockback;
pub use dragon::{
    CRYSTAL_BACKLASH_DAMAGE, DRAGON_DEATH_TICKS, DRAGON_MAX_HEALTH, DRAGON_XP_REWARD, DragonPhase,
    DragonTickOutcome, EndCrystal, EnderDragonFight,
};
pub use item_drop::{WorldItemDrop, block_survival_drop};
pub use mob::{MobKind, WorldMob, check_wither_summon_pattern};
pub use trial::{BreezeBrain, BreezeTickOutcome, MaceSmashOutcome, compute_mace_smash_damage};
pub use vehicle::{VehicleKind, VehicleStepOutcome, WorldVehicle};
pub use village::{
    ActiveRaid, MerchantTrade, RaidStatus, RaiderType, VILLAGER_LEVEL_XP, VillagerState,
    check_totem_save, raid_wave_roster, trades_for_profession_tier, wandering_trader_trades,
};
pub use vitals::{MAX_FOOD, MAX_HEALTH, PlayerVitals};
pub use warden::{WardenBrain, WardenTickOutcome};
pub use xp_orb::WorldXpOrb;

#[cfg(test)]
mod tests {
    use super::*;
    use solara_data::generated_items::id as item_id;

    #[test]
    fn fall_damage_and_hurt_immunity_follow_minecraft_rules() {
        let mut v = PlayerVitals::new_full(-50.0);
        // Falling 6 blocks (-50 -> -56) deals 3.0 damage upon landing
        assert_eq!(v.update_movement(-53.0, false, true), 0.0);
        assert_eq!(v.update_movement(-56.0, true, true), 3.0);
        assert_eq!(v.health, 17.0);
        // Immediate second hit inside 10-tick invulnerability deals 0
        assert_eq!(v.apply_damage(4.0), 0.0);

        v.food = 12;
        assert!(v.eat_food(5, 6.0));
        assert_eq!(v.food, 17);
    }

    #[test]
    fn zombie_ai_and_survival_block_drops_work() {
        let mut z = WorldMob::new(99, MobKind::Zombie, [0.0, -59.0, 0.0]);
        let moved = z.step_ai(1, Some([10.0, -59.0, 0.0]), |_, _| -60);
        assert!(moved);
        assert!(z.position[0] > 0.0);
        assert_eq!(
            block_survival_drop("minecraft:deepslate_diamond_ore"),
            Some((item_id::DIAMOND, 1))
        );
        assert_eq!(
            block_survival_drop("minecraft:stone"),
            Some((item_id::COBBLESTONE, 1))
        );
    }

    #[test]
    fn breeding_shearing_xp_orbs_and_feather_falling_work() {
        let mut sheep = WorldMob::new(50, MobKind::Sheep, [0.0, 64.0, 0.0]);
        assert_eq!(sheep.try_feed_breeding_food(item_id::WHEAT), Some(true));
        assert!(sheep.love_ticks > 0);
        let wool = sheep.try_shear(7).expect("shear adult sheep");
        assert!((1..=3).contains(&wool));
        assert!(sheep.sheared);
        assert_eq!(sheep.try_shear(8), None); // already sheared

        let mut orb = WorldXpOrb::new(999, [4.0, 64.0, 0.0], 7, 0);
        assert!(orb.step_toward_player([0.0, 64.0, 0.0]));
        assert!(orb.position[0] < 4.0);

        let mut v = PlayerVitals::new_full(80.0);
        v.update_movement_with_epf(75.0, false, true, 12);
        let dmg = v.update_movement_with_epf(70.0, true, true, 12); // Feather Falling IV -> 48% reduction
        assert!(
            dmg < 4.5,
            "Feather Falling IV should reduce 10-block fall damage: {dmg}"
        );
        v.add_experience(500);
        let prev = v.xp_level;
        assert!(v.deduct_levels(3));
        assert_eq!(v.xp_level, prev - 3);
    }

    #[test]
    fn phase20_boats_powered_rails_horse_taming_and_leads_work() {
        let mut boat = WorldVehicle::new(
            700,
            VehicleKind::Boat(item_id::OAK_BOAT),
            [0.0, 64.2, 0.0],
            0.0,
        );
        boat.paddle_left = true;
        boat.paddle_right = true;
        let b_out = boat.step_physics(|_, y, _| y == 64, |_, y, _| y < 64, |_, _, _| None);
        assert!(b_out.moved);
        assert!(boat.position[2] > 0.0);

        let mut cart = WorldVehicle::new(701, VehicleKind::Minecart, [4.5, 65.0625, 2.5], 0.0);
        let c_out = cart.step_physics(
            |_, _, _| false,
            |_, y, _| y < 65,
            |x, y, z| {
                (y == 65 && z == 2 && (4..=8).contains(&x)).then_some((
                    "powered_rail",
                    "east_west",
                    true,
                ))
            },
        );
        assert!(c_out.moved);
        assert!(cart.velocity[0] > 0.0);

        let mut horse = WorldMob::new(702, MobKind::Horse, [0.0, 65.0, 0.0]);
        assert!(horse.try_feed_equine(item_id::GOLDEN_CARROT));
        assert!(horse.try_feed_equine(item_id::GOLDEN_CARROT));
        assert!(horse.tamed);

        let mut cow = WorldMob::new(703, MobKind::Cow, [0.0, 65.0, 0.0]);
        cow.leash_holder_eid = Some(1);
        let (pulled, snapped) = cow.step_leash_pull([7.0, 65.0, 0.0]);
        assert!(pulled && !snapped && cow.position[0] > 0.0);
        let (_, snapped_far) = cow.step_leash_pull([30.0, 65.0, 0.0]);
        assert!(snapped_far && cow.leash_holder_eid.is_none());
    }

    #[test]
    fn phase23_nether_mobs_bartering_and_wither_summon_pattern_work() {
        assert_eq!(MobKind::from_name("blaze"), Some(MobKind::Blaze));
        assert_eq!(MobKind::from_name("ghast"), Some(MobKind::Ghast));
        assert_eq!(MobKind::from_name("piglin"), Some(MobKind::Piglin));
        assert_eq!(MobKind::from_name("hoglin"), Some(MobKind::Hoglin));
        assert_eq!(
            MobKind::from_name("wither_skeleton"),
            Some(MobKind::WitherSkeleton)
        );
        assert_eq!(MobKind::from_name("wither"), Some(MobKind::Wither));

        let mut piglin = WorldMob::new(800, MobKind::Piglin, [0.0, 64.0, 0.0]);
        assert!(!piglin.try_start_piglin_barter(item_id::IRON_INGOT));
        assert!(piglin.try_start_piglin_barter(item_id::GOLD_INGOT));
        let mut loot = None;
        for t in 0..=WorldMob::PIGLIN_BARTER_TICKS {
            if let Some(l) = piglin.tick_piglin_barter(u64::from(t) + 99) {
                loot = Some(l);
                break;
            }
        }
        assert!(loot.is_some());

        let mut wither = WorldMob::new(801, MobKind::Wither, [0.0, 70.0, 0.0]);
        assert_eq!(wither.invuln_ticks, WorldMob::WITHER_SPAWN_INVULN_TICKS);
        assert!(!wither.wither_is_armored());
        wither.health = 120.0;
        assert!(wither.wither_is_armored());
        assert_eq!(MobKind::Wither.death_loot(), (item_id::NETHER_STAR, 1));

        let matched = check_wither_summon_pattern((0, 66, 0), |x, y, z| {
            if z != 0 {
                return "minecraft:air";
            }
            match (x, y) {
                (-1..=1, 66) => "minecraft:wither_skeleton_skull",
                (-1..=1, 65) | (0, 64) => "minecraft:soul_sand",
                _ => "minecraft:air",
            }
        });
        assert!(matched.is_some());
    }

    #[test]
    fn phase24_ender_dragon_fight_crystals_perch_and_death_work() {
        let mut fight = EnderDragonFight::new(50_001, vec![(50_010, [0.5, 96.0, 28.5])]);
        assert!(fight.alive);
        assert_eq!(fight.health, DRAGON_MAX_HEALTH);

        // Step once so healing link attaches to nearby crystal
        let out = fight.step_tick(1, &[(1, [10.0, 62.0, 10.0])]);
        assert!(out.moved);
        assert_eq!(fight.healing_crystal_eid, Some(50_010));

        // Destroying healing crystal deals backlash damage
        let (_cpos, backlash) = fight.destroy_crystal(50_010).expect("crystal broken");
        assert_eq!(backlash, CRYSTAL_BACKLASH_DAMAGE);
        assert_eq!(fight.health, DRAGON_MAX_HEALTH - CRYSTAL_BACKLASH_DAMAGE);

        // Arrows bounce off while perched
        fight.phase = DragonPhase::Perching;
        assert_eq!(fight.damage_dragon(20.0, true), Some((0.0, false)));
        // Melee still lands and triggers Dying phase
        let (_, dying) = fight
            .damage_dragon(DRAGON_MAX_HEALTH, false)
            .expect("melee lethal");
        assert!(dying);
        assert_eq!(fight.phase, DragonPhase::Dying);

        // Run dying sequence to completion -> finalize portal + egg + boss removal
        let mut finalized = false;
        for t in 1..=(DRAGON_DEATH_TICKS + 2) {
            let d_out = fight.step_tick(u64::from(t), &[]);
            if d_out.dragon_died_finalize {
                finalized = true;
                assert!(d_out.boss_removed.is_some());
                break;
            }
        }
        assert!(finalized);
        assert!(!fight.alive);
        assert!(fight.portal_active && fight.egg_placed);
    }

    #[test]
    fn phase25_shulker_advancements_and_stats_work() {
        assert_eq!(MobKind::from_name("shulker"), Some(MobKind::Shulker));
        assert_eq!(MobKind::Shulker.death_loot(), (item_id::SHULKER_SHELL, 1));
        assert_eq!(MobKind::Shulker.max_health(), 30.0);

        let mut adv = PlayerAdvancements::new();
        assert!(adv.has("minecraft:story/root"));
        assert_eq!(adv.grant("minecraft:end/kill_dragon"), Some("Free the End"));
        assert_eq!(adv.grant("minecraft:end/kill_dragon"), None); // idempotent
        assert_eq!(adv.count(), 2);

        let stats = PlayerStats {
            blocks_mined: 42,
            mobs_killed: 7,
            dragons_slain: 1,
            distance_cm: 12_300,
            ..Default::default()
        };
        assert!(stats.format_summary().contains("123m"));
    }

    #[test]
    fn phase30_villager_trades_gossip_raids_and_totem_work() {
        use solara_data::{VillagerProfession, VillagerType};
        use uuid::Uuid;

        assert_eq!(VillagerProfession::ALL.len(), 15);
        for prof in VillagerProfession::ALL {
            if prof.can_trade() {
                assert!(
                    !trades_for_profession_tier(prof, 1, 1).is_empty(),
                    "{prof:?} should have tier 1 trades"
                );
                assert!(prof.workstation_block_key().is_some());
            } else {
                assert!(trades_for_profession_tier(prof, 1, 1).is_empty());
            }
        }

        let player_id = Uuid::new_v4();
        let mut farmer = VillagerState::new(VillagerProfession::Farmer, VillagerType::Plains, 7);
        assert_eq!(farmer.level, 1);
        let initial_len = farmer.trades.len();
        // Trade repeatedly to level up from Novice -> Apprentice
        for _ in 0..5 {
            farmer.record_trade(0, player_id, 7);
        }
        assert!(farmer.level >= 2);
        assert!(farmer.trades.len() > initial_len);
        assert!(farmer.reputation_for(player_id) > 0);
        // Hero of the Village discounts cost A
        let base_cost = farmer.trades[0].cost_a_count;
        let disc = farmer.trades[0].effective_cost_a(20, Some(2));
        assert!(disc < base_cost);
        // Restock resets uses
        farmer.trades[0].uses = farmer.trades[0].max_uses;
        assert!(farmer.restock_if_due(24_000 + 3_000));
        assert_eq!(farmer.trades[0].uses, 0);

        // Wandering trader & raid waves
        let wt = VillagerState::new_wandering_trader(42);
        assert_eq!(wt.trades.len(), 6);
        let mut raid = ActiveRaid::new((0, 64, 0), 2, player_id);
        assert_eq!(raid.total_waves, 5);
        raid.wave = 5;
        raid.status = RaidStatus::Ongoing;
        raid.raider_entity_ids.push(901);
        raid.on_raider_removed(901);
        assert_eq!(raid.status, RaidStatus::Victory);
        assert!(raid_wave_roster(5).contains(&RaiderType::Evoker));
        assert_eq!(MobKind::Evoker.death_loot(), (item_id::TOTEM_OF_UNDYING, 1));
        assert_eq!(check_totem_save(0, item_id::TOTEM_OF_UNDYING), Some(true));
        assert_eq!(check_totem_save(item_id::TOTEM_OF_UNDYING, 0), Some(false));
        assert_eq!(check_totem_save(item_id::STONE, 0), None);
    }

    #[test]
    fn phase31_aquatic_mobs_and_drops_work() {
        assert_eq!(MobKind::from_name("guardian"), Some(MobKind::Guardian));
        assert_eq!(
            MobKind::from_name("elder_guardian"),
            Some(MobKind::ElderGuardian)
        );
        assert_eq!(MobKind::from_name("drowned"), Some(MobKind::Drowned));
        assert_eq!(MobKind::from_name("dolphin"), Some(MobKind::Dolphin));
        assert_eq!(MobKind::from_name("turtle"), Some(MobKind::Turtle));
        assert_eq!(MobKind::from_name("squid"), Some(MobKind::Squid));
        assert_eq!(MobKind::from_name("glow_squid"), Some(MobKind::GlowSquid));
        assert!(MobKind::Guardian.is_aquatic() && MobKind::Guardian.is_hostile());
        assert!(MobKind::Dolphin.is_aquatic() && !MobKind::Dolphin.is_hostile());
        assert_eq!(
            MobKind::ElderGuardian.death_loot(),
            (item_id::WET_SPONGE, 1)
        );
        assert_eq!(
            MobKind::Guardian.death_loot(),
            (item_id::PRISMARINE_SHARD, 2)
        );
        assert_eq!(MobKind::Turtle.death_loot(), (item_id::TURTLE_SCUTE, 1));
        assert_eq!(MobKind::Drowned.death_loot(), (item_id::NAUTILUS_SHELL, 1));
    }

    #[test]
    fn phase32_warden_anger_sonic_boom_and_mobs_work() {
        assert_eq!(MobKind::from_name("warden"), Some(MobKind::Warden));
        assert_eq!(MobKind::from_name("allay"), Some(MobKind::Allay));
        assert_eq!(MobKind::from_name("vex"), Some(MobKind::Vex));
        assert_eq!(MobKind::Warden.max_health(), 500.0);
        assert_eq!(MobKind::Warden.melee_damage(), 30.0);
        assert_eq!(MobKind::Warden.death_loot(), (item_id::SCULK_CATALYST, 1));

        let mut brain = WardenBrain::default();
        brain.add_anger(1, 50);
        let o1 = brain.tick(1, [0.0, 0.0, 0.0], &[(1, [8.0, 0.0, 0.0])]);
        assert_eq!(o1.enraged_target, None);
        brain.add_anger(1, 45);
        let o2 = brain.tick(2, [0.0, 0.0, 0.0], &[(1, [8.0, 0.0, 0.0])]);
        assert_eq!(o2.enraged_target, Some(1));
        assert_eq!(
            o2.fire_sonic_boom,
            Some((1, WardenBrain::SONIC_BOOM_DAMAGE))
        );
        assert_eq!(o2.heartbeat_interval_ticks, 12);
        let o3 = brain.tick(3, [0.0, 0.0, 0.0], &[(1, [8.0, 0.0, 0.0])]);
        assert_eq!(o3.fire_sonic_boom, None);
    }

    #[test]
    fn phase33_breeze_bogged_shearing_and_mace_smash_work() {
        assert_eq!(MobKind::from_name("breeze"), Some(MobKind::Breeze));
        assert_eq!(MobKind::from_name("bogged"), Some(MobKind::Bogged));
        assert_eq!(MobKind::Breeze.max_health(), 30.0);
        assert_eq!(MobKind::Bogged.max_health(), 16.0);
        assert_eq!(MobKind::Breeze.death_loot(), (item_id::BREEZE_ROD, 2));
        assert!(BreezeBrain::deflects_projectile(false));
        assert!(!BreezeBrain::deflects_projectile(true));

        let mut bogged = WorldMob::new(77, MobKind::Bogged, [0.0, 64.0, 0.0]);
        assert_eq!(bogged.try_shear(1), Some(2));
        assert_eq!(bogged.try_shear(2), None);

        let mut bbrain = BreezeBrain::default();
        let bout = bbrain.tick([0.0, 0.0, 0.0], &[(1, [6.0, 0.0, 0.0])]);
        assert!(bout.jump_impulse.is_some());
        assert!(bout.fire_wind_charge_at.is_some());

        // Mace smash curve: base 6, fall 10 => 6 + 3*4 + 5*2 + 2*1 = 30.0 (+ Density V: +25 => 55.0)
        let normal = compute_mace_smash_damage(6.0, 1.0, 0, 0, 0);
        assert!(!normal.is_smash && normal.total_damage == 6.0);
        let smash = compute_mace_smash_damage(6.0, 10.0, 5, 4, 2);
        assert!(smash.is_smash && smash.is_heavy_smash);
        assert!((smash.total_damage - 55.0).abs() < 0.01);
        assert!((smash.effective_armor_fraction - 0.40).abs() < 0.01);
        assert!(smash.wind_burst_upward_vel > 1.3);
    }

    #[test]
    fn phase34_entity_catalog_covers_all_161_mc_26_3_types() {
        assert_eq!(total_supported_entity_types(), 161);
        for id in 0..161u32 {
            assert!(
                spec_for_protocol_id(id).is_some(),
                "missing server entity spec for protocol id {id}"
            );
        }
        assert!(is_hostile_entity_type(
            solara_data::generated_entities::id::CREAKING
        ));
        assert!(is_friendly_mob_type(
            solara_data::generated_entities::id::AXOLOTL
        ));
        assert!(spec_for_key("minecraft:copper_golem").is_some());
        assert!(spec_for_key("minecraft:happy_ghast").is_some());
    }
}
