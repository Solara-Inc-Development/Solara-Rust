//! Client-side active status potion effect state (`Speed`, `Strength`, `Regeneration`,
//! `Resistance`, `Night Vision`, `Darkness`, `Blindness`, `Nausea`, etc.) for HUD badges,
//! movement/mining speed scaling, and visual effect curves.

use solara_data::generated_effects::id as effect_id;

/// Hard cap on simultaneously tracked distinct effect IDs to avoid unbounded growth on bogus packets.
const MAX_ACTIVE_EFFECTS: usize = 128;
/// Vanilla MC duration threshold (10 seconds / 200 ticks) where Night Vision starts flickering.
const NIGHT_VISION_FADE_SECS: f32 = 10.0;
/// Vanilla MC fade window (22 ticks = 1.1s) for Darkness intensity ramp-out.
const DARKNESS_FADE_SECS: f32 = 1.1;
/// Vanilla MC fade window (20 ticks = 1.0s) for Blindness fog ramp-out.
const BLINDNESS_FADE_SECS: f32 = 1.0;
/// Vanilla MC fade window (60 ticks = 3.0s) for Nausea screen wobble ramp-out.
const NAUSEA_FADE_SECS: f32 = 3.0;

/// Formats an effect timer matching Vanilla MC (`M:SS` for finite durations, `**:**` for infinite/negative/non-finite).
pub fn format_duration(remaining_secs: f32) -> String {
    if !remaining_secs.is_finite() || remaining_secs < 0.0 {
        return "**:**".to_owned();
    }
    let total = if remaining_secs == 0.0 {
        0
    } else {
        remaining_secs.ceil() as u32
    };
    format!("{}:{:02}", total / 60, total % 60)
}

#[derive(Debug, Clone, Copy)]
pub struct ClientActiveEffect {
    pub effect_id: u32,
    pub amplifier: u8,
    pub remaining_secs: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ClientEffects {
    active: Vec<ClientActiveEffect>,
}

impl ClientEffects {
    pub fn new() -> Self {
        Self { active: Vec::new() }
    }

    /// Applies or refreshes a status effect. Negative `duration_ticks` (Vanilla `-1`) marks it infinite.
    pub fn apply_or_refresh(&mut self, effect_id: u32, amplifier: u8, duration_ticks: i32) {
        let secs = if duration_ticks < 0 {
            f32::INFINITY
        } else if duration_ticks == 0 {
            return;
        } else {
            (duration_ticks as f32) * 0.05
        };
        if let Some(ex) = self.active.iter_mut().find(|e| e.effect_id == effect_id) {
            ex.amplifier = amplifier;
            ex.remaining_secs = secs;
        } else if self.active.len() < MAX_ACTIVE_EFFECTS {
            self.active.push(ClientActiveEffect {
                effect_id,
                amplifier,
                remaining_secs: secs,
            });
        }
    }

    pub fn remove(&mut self, effect_id: u32) {
        self.active.retain(|e| e.effect_id != effect_id);
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn effect_remaining_secs(&self, effect_id: u32) -> Option<f32> {
        self.active
            .iter()
            .find(|e| e.effect_id == effect_id)
            .map(|e| e.remaining_secs)
    }

    /// Steps countdown timers; returns `true` when integer displayed seconds or active set changed.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.active.is_empty() || dt_secs.is_nan() || dt_secs <= 0.0 {
            return false;
        }
        let dt = dt_secs.min(0.25);
        let mut ui_changed = false;
        let mut i = 0;
        while i < self.active.len() {
            let rem = self.active[i].remaining_secs;
            if rem.is_infinite() && rem > 0.0 {
                i += 1;
                continue;
            }
            if rem.is_nan() || rem <= 0.0 {
                self.active.swap_remove(i);
                ui_changed = true;
                continue;
            }
            let before = rem.ceil() as u32;
            self.active[i].remaining_secs -= dt;
            let after_rem = self.active[i].remaining_secs;
            if !after_rem.is_finite() || after_rem <= 0.0 {
                self.active.swap_remove(i);
                ui_changed = true;
            } else {
                let after = after_rem.ceil() as u32;
                if after != before {
                    ui_changed = true;
                }
                i += 1;
            }
        }
        ui_changed
    }

    pub fn speed_multiplier(&self) -> f32 {
        let mut mul = 1.0f32;
        if let Some(e) = self.active.iter().find(|e| e.effect_id == effect_id::SPEED) {
            mul *= 1.0 + 0.20 * (f32::from(e.amplifier) + 1.0);
        }
        if let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::SLOWNESS)
        {
            mul *= (1.0 - 0.15 * (f32::from(e.amplifier) + 1.0)).max(0.10);
        }
        mul
    }

    pub fn mining_speed_multiplier(&self, in_water: bool) -> f32 {
        let mut mul = 1.0f32;
        if let Some(e) = self.active.iter().find(|e| e.effect_id == effect_id::HASTE) {
            mul *= 1.0 + 0.20 * (f32::from(e.amplifier) + 1.0);
        } else if in_water
            && let Some(e) = self
                .active
                .iter()
                .find(|e| e.effect_id == effect_id::CONDUIT_POWER)
        {
            mul *= 1.0 + 0.20 * (f32::from(e.amplifier) + 1.0);
        }
        if let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::MINING_FATIGUE)
        {
            mul *= match e.amplifier {
                0 => 0.30,
                1 => 0.09,
                _ => 0.01,
            };
        }
        mul
    }

    pub fn jump_velocity_bonus(&self) -> f32 {
        self.active
            .iter()
            .find(|e| e.effect_id == effect_id::JUMP_BOOST)
            .map_or(0.0, |e| 0.10 * (f32::from(e.amplifier) + 1.0))
    }

    pub fn has_slow_falling(&self) -> bool {
        self.active
            .iter()
            .any(|e| e.effect_id == effect_id::SLOW_FALLING)
    }

    pub fn has_night_vision(&self) -> bool {
        self.active
            .iter()
            .any(|e| e.effect_id == effect_id::NIGHT_VISION)
    }

    pub fn has_blindness(&self) -> bool {
        self.active
            .iter()
            .any(|e| e.effect_id == effect_id::BLINDNESS)
    }

    pub fn has_darkness(&self) -> bool {
        self.active
            .iter()
            .any(|e| e.effect_id == effect_id::DARKNESS)
    }

    pub fn has_nausea(&self) -> bool {
        self.active.iter().any(|e| e.effect_id == effect_id::NAUSEA)
    }

    pub fn has_blindness_or_darkness(&self) -> bool {
        self.active
            .iter()
            .any(|e| matches!(e.effect_id, effect_id::BLINDNESS | effect_id::DARKNESS))
    }

    /// Returns Darkness vignette pulsing intensity in `[0.0, 1.0]` with Vanilla 4s cycle and 1.1s fade-out.
    pub fn darkness_factor(&self, anim_time_secs: f32) -> f32 {
        let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::DARKNESS)
        else {
            return 0.0;
        };
        let fade = effect_fade_envelope(e.remaining_secs, DARKNESS_FADE_SECS);
        let t = if anim_time_secs.is_finite() {
            anim_time_secs
        } else {
            0.0
        };
        let wave = (t * std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
        (fade * (0.25 + 0.75 * wave)).clamp(0.0, 1.0)
    }

    /// Returns Blindness fog/vignette strength in `[0.0, 1.0]` with Vanilla 1.0s fade-out.
    pub fn blindness_factor(&self) -> f32 {
        let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::BLINDNESS)
        else {
            return 0.0;
        };
        effect_fade_envelope(e.remaining_secs, BLINDNESS_FADE_SECS)
    }

    /// Returns Nausea screen-distortion multiplier in `[0.0, 1.0]` with Vanilla 3.0s fade-out.
    pub fn nausea_intensity(&self) -> f32 {
        let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::NAUSEA)
        else {
            return 0.0;
        };
        effect_fade_envelope(e.remaining_secs, NAUSEA_FADE_SECS)
    }

    /// Returns Vanilla Night Vision brightness scale (`0.0` absent, `1.0` steady, pulsing `[0.4, 1.0]` in final 10s).
    pub fn night_vision_scale(&self) -> f32 {
        let Some(e) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::NIGHT_VISION)
        else {
            return 0.0;
        };
        if e.remaining_secs.is_infinite() && e.remaining_secs > 0.0 {
            return 1.0;
        }
        if !e.remaining_secs.is_finite() || e.remaining_secs <= 0.0 {
            return 0.0;
        }
        if e.remaining_secs > NIGHT_VISION_FADE_SECS {
            1.0
        } else {
            let ticks = e.remaining_secs * 20.0;
            (0.7 + (ticks * std::f32::consts::PI * 0.2).sin() * 0.3).clamp(0.0, 1.0)
        }
    }

    pub fn hud_badges(&self) -> Vec<(String, [u8; 4])> {
        self.active
            .iter()
            .map(|e| {
                let (tag, color) = solara_data::mob_effect_badge(e.effect_id);
                (
                    format!("{tag} {}", format_duration(e.remaining_secs)),
                    color,
                )
            })
            .collect()
    }
}

#[inline]
fn effect_fade_envelope(remaining_secs: f32, fade_secs: f32) -> f32 {
    if remaining_secs.is_infinite() && remaining_secs > 0.0 {
        1.0
    } else if !remaining_secs.is_finite() || remaining_secs <= 0.0 || fade_secs <= 0.0 {
        0.0
    } else {
        (remaining_secs / fade_secs).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_night_vision_and_hud_badges_update_cleanly() {
        let mut fx = ClientEffects::new();
        fx.apply_or_refresh(effect_id::SPEED, 0, 200);
        fx.apply_or_refresh(effect_id::NIGHT_VISION, 0, 40);
        assert!((fx.speed_multiplier() - 1.20).abs() < 1e-5);
        assert!(fx.has_night_vision());
        assert_eq!(fx.hud_badges().len(), 2);
        assert_eq!(fx.hud_badges()[0].0, "SPEED 0:10");

        for _ in 0..10 {
            let _ = fx.step(0.25);
        }
        assert!(!fx.has_night_vision());
        assert_eq!(fx.hud_badges().len(), 1);
    }

    #[test]
    fn max_amplifier_never_overflows_or_panics() {
        let mut fx = ClientEffects::new();
        fx.apply_or_refresh(effect_id::SPEED, u8::MAX, 100);
        fx.apply_or_refresh(effect_id::HASTE, u8::MAX, 100);
        fx.apply_or_refresh(effect_id::JUMP_BOOST, u8::MAX, 100);
        assert!((fx.speed_multiplier() - (1.0 + 0.20 * 256.0)).abs() < 1e-3);
        assert!((fx.mining_speed_multiplier(false) - (1.0 + 0.20 * 256.0)).abs() < 1e-3);
        assert!((fx.jump_velocity_bonus() - (0.10 * 256.0)).abs() < 1e-3);

        fx.apply_or_refresh(effect_id::SLOWNESS, u8::MAX, 100);
        assert!(fx.speed_multiplier() > 0.0);

        fx.remove(effect_id::HASTE);
        fx.apply_or_refresh(effect_id::CONDUIT_POWER, u8::MAX, 100);
        assert!((fx.mining_speed_multiplier(false) - 1.0).abs() < 1e-5);
        assert!(fx.mining_speed_multiplier(true) > 50.0);

        fx.apply_or_refresh(effect_id::MINING_FATIGUE, 2, 100);
        assert!((fx.mining_speed_multiplier(true) - ((1.0 + 0.20 * 256.0) * 0.01)).abs() < 1e-3);
    }

    #[test]
    fn infinite_and_negative_durations_format_as_stars_and_persist() {
        assert_eq!(format_duration(f32::INFINITY), "**:**");
        assert_eq!(format_duration(f32::NEG_INFINITY), "**:**");
        assert_eq!(format_duration(f32::NAN), "**:**");
        assert_eq!(format_duration(-1.0), "**:**");
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(0.2), "0:01");
        assert_eq!(format_duration(60.0), "1:00");
        assert_eq!(format_duration(125.1), "2:06");

        let mut fx = ClientEffects::new();
        fx.apply_or_refresh(effect_id::NIGHT_VISION, 0, -1);
        fx.apply_or_refresh(effect_id::DARKNESS, 0, -5);
        assert_eq!(fx.hud_badges()[0].0, "NIGHT VIS **:**");
        assert_eq!(fx.hud_badges()[1].0, "DARKNESS **:**");
        assert_eq!(fx.night_vision_scale(), 1.0);
        assert!(!fx.step(0.25));
        assert!(!fx.step(f32::NAN));
        assert!(!fx.step(-1.0));
        assert_eq!(fx.active_count(), 2);

        // Zero duration is a no-op and does not add an entry.
        fx.apply_or_refresh(effect_id::SPEED, 0, 0);
        assert_eq!(fx.active_count(), 2);
    }

    #[test]
    fn darkness_blindness_nausea_and_night_vision_curves_work() {
        let mut fx = ClientEffects::new();
        assert_eq!(fx.darkness_factor(0.0), 0.0);
        assert_eq!(fx.blindness_factor(), 0.0);
        assert_eq!(fx.nausea_intensity(), 0.0);
        assert_eq!(fx.night_vision_scale(), 0.0);

        fx.apply_or_refresh(effect_id::DARKNESS, 0, 100);
        assert!(fx.has_darkness());
        assert!(fx.has_blindness_or_darkness());
        let lo = fx.darkness_factor(3.0); // sin(3*pi/2) = -1 -> 0.25
        let hi = fx.darkness_factor(1.0); // sin(pi/2) = +1 -> 1.0
        assert!((lo - 0.25).abs() < 1e-4);
        assert!((hi - 1.0).abs() < 1e-4);
        assert!(fx.darkness_factor(f32::NAN).is_finite());

        // Fade out during final 1.1s
        fx.apply_or_refresh(effect_id::DARKNESS, 0, 11); // 0.55s
        assert!(fx.darkness_factor(1.0) > 0.45 && fx.darkness_factor(1.0) < 0.55);

        fx.apply_or_refresh(effect_id::BLINDNESS, 0, 10); // 0.5s
        assert!(fx.has_blindness());
        assert!((fx.blindness_factor() - 0.5).abs() < 1e-4);

        fx.apply_or_refresh(effect_id::NAUSEA, 0, 30); // 1.5s
        assert!(fx.has_nausea());
        assert!((fx.nausea_intensity() - 0.5).abs() < 1e-4);

        fx.apply_or_refresh(effect_id::NIGHT_VISION, 0, 400); // 20s
        assert_eq!(fx.night_vision_scale(), 1.0);
        fx.apply_or_refresh(effect_id::NIGHT_VISION, 0, 100); // 5s
        let nv = fx.night_vision_scale();
        assert!((0.4..=1.0).contains(&nv));
    }

    #[test]
    fn all_40_mob_effects_render_badges_and_step_expires_cleanly() {
        let mut fx = ClientEffects::new();
        for id in 0..solara_data::generated_effects::TOTAL_MOB_EFFECTS as u32 {
            fx.apply_or_refresh(id, 0, 20);
        }
        assert_eq!(fx.active_count(), 40);
        let badges = fx.hud_badges();
        assert_eq!(badges.len(), 40);
        assert!(badges.iter().all(|(lbl, _)| lbl.ends_with("0:01")));

        assert!(!fx.step(0.25)); // 0.75s left -> still rounds up to 0:01
        assert!(!fx.step(0.25)); // 0.50s left -> still 0:01
        assert!(!fx.step(0.25)); // 0.25s left -> still 0:01
        assert!(fx.step(f32::INFINITY)); // clamped to 0.25s -> expires all
        assert!(fx.is_empty());

        // Cap protects against unbounded bogus effect IDs.
        for id in 0..200u32 {
            fx.apply_or_refresh(id, 0, 100);
        }
        assert_eq!(fx.active_count(), MAX_ACTIVE_EFFECTS);
    }
}
