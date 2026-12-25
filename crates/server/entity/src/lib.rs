//! Survival player vitals (health, hunger, fall damage), melee combat knockback,
//! floating item drops, and Folia-region-safe mob AI for Solara-Server.

pub mod advancements;
pub mod combat;
pub mod dragon;
pub mod item_drop;
pub mod mob;
pub mod vehicle;
pub mod vitals;
pub mod xp_orb;

pub use advancements::{CORE_ADVANCEMENTS, PlayerAdvancements, PlayerStats, advancement_title};
pub use combat::compute_melee_knockback;
pub use dragon::{
    CRYSTAL_BACKLASH_DAMAGE, DRAGON_DEATH_TICKS, DRAGON_MAX_HEALTH, DRAGON_XP_REWARD, DragonPhase,
    DragonTickOutcome, EndCrystal, EnderDragonFight,
};
pub use item_drop::{WorldItemDrop, block_survival_drop};
pub use mob::{MobKind, WorldMob, check_wither_summon_pattern};
pub use vehicle::{VehicleKind, VehicleStepOutcome, WorldVehicle};
pub use vitals::{MAX_FOOD, MAX_HEALTH, PlayerVitals};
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
}
