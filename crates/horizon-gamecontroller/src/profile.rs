//! Pure-safe GameController profile mapping to [`PadState`].

use horizon_client_input::gamepad::{Button, PadState};

/// Clamp `value` into `[min, max]`, mapping non-finite values (`NaN`, `±Inf`) safely to `0.0`
/// (or clamped range for infinities).
fn finite_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(min, max)
    }
}

/// One GameController controller's raw inputs, as [`read_state`] maps them.
#[derive(Clone, Copy, Default)]
pub struct GamepadProfile {
    pub(crate) button_a: bool,
    pub(crate) button_b: bool,
    pub(crate) button_x: bool,
    pub(crate) button_y: bool,
    pub(crate) left_shoulder: bool,
    pub(crate) right_shoulder: bool,
    pub(crate) left_stick_button: bool,
    pub(crate) right_stick_button: bool,
    pub(crate) dpad_up: bool,
    pub(crate) dpad_down: bool,
    pub(crate) dpad_left: bool,
    pub(crate) dpad_right: bool,
    pub(crate) button_menu: bool,
    pub(crate) button_options: bool,
    pub(crate) left_trigger: f32,
    pub(crate) right_trigger: f32,
    pub(crate) left_stick_x: f32,
    pub(crate) left_stick_y: f32,
    pub(crate) right_stick_x: f32,
    pub(crate) right_stick_y: f32,
}

impl GamepadProfile {
    /// A profile with nothing pressed and nothing moved.
    #[cfg(test)]
    pub(crate) fn idle() -> Self {
        Self::default()
    }
}

/// A pad's GameController input: buttons, sticks and triggers as a [`PadState`].
///
/// The stick axes pass through GameController's sign unchanged. Apple documents no sign
/// convention for them, so a pad reading upside down is a flip made here, once measured.
pub fn read_state(pad: &GamepadProfile) -> PadState {
    let mut state = PadState::default();
    for (button, down) in [
        (Button::South, pad.button_a),
        (Button::East, pad.button_b),
        (Button::West, pad.button_x),
        (Button::North, pad.button_y),
        (Button::LeftBumper, pad.left_shoulder),
        (Button::RightBumper, pad.right_shoulder),
        (Button::LeftStick, pad.left_stick_button),
        (Button::RightStick, pad.right_stick_button),
        (Button::DPadUp, pad.dpad_up),
        (Button::DPadDown, pad.dpad_down),
        (Button::DPadLeft, pad.dpad_left),
        (Button::DPadRight, pad.dpad_right),
        (Button::Start, pad.button_menu),
        (Button::Select, pad.button_options),
    ] {
        state.set(button, down);
    }
    // Triggers rest at 0 and pull to 1; clamp and sanitize non-finite values defensively.
    state.triggers = [
        finite_clamp(pad.left_trigger, 0.0, 1.0),
        finite_clamp(pad.right_trigger, 0.0, 1.0),
    ];
    // Sticks rest at 0 and lean to -1..1; overshoot clamps to a full lean, and NaN resets to rest.
    state.left = [
        finite_clamp(pad.left_stick_x, -1.0, 1.0),
        finite_clamp(pad.left_stick_y, -1.0, 1.0),
    ];
    state.right = [
        finite_clamp(pad.right_stick_x, -1.0, 1.0),
        finite_clamp(pad.right_stick_y, -1.0, 1.0),
    ];
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_maps_to_nothing() {
        let state = read_state(&GamepadProfile::idle());
        for button in Button::ALL {
            assert!(!state.held(button), "{button:?} should be up");
        }
        assert_eq!(state.left, [0.0, 0.0]);
        assert_eq!(state.right, [0.0, 0.0]);
        assert_eq!(state.triggers, [0.0, 0.0]);
    }

    #[test]
    fn face_buttons_map_positionally() {
        let mut profile = GamepadProfile::idle();
        profile.button_a = true;
        profile.button_b = true;
        profile.button_x = true;
        profile.button_y = true;
        let state = read_state(&profile);
        assert!(state.held(Button::South));
        assert!(state.held(Button::East));
        assert!(state.held(Button::West));
        assert!(state.held(Button::North));
    }

    #[test]
    fn menu_and_options_map_to_start_and_select() {
        let mut profile = GamepadProfile::idle();
        profile.button_menu = true;
        profile.button_options = true;
        let state = read_state(&profile);
        assert!(state.held(Button::Start));
        assert!(state.held(Button::Select));
    }

    #[test]
    fn dpad_maps_to_four_buttons() {
        let mut profile = GamepadProfile::idle();
        profile.dpad_up = true;
        profile.dpad_down = true;
        profile.dpad_left = true;
        profile.dpad_right = true;
        let state = read_state(&profile);
        assert!(state.held(Button::DPadUp));
        assert!(state.held(Button::DPadDown));
        assert!(state.held(Button::DPadLeft));
        assert!(state.held(Button::DPadRight));
    }

    #[test]
    fn shoulders_and_stick_buttons_map() {
        let mut profile = GamepadProfile::idle();
        profile.left_shoulder = true;
        profile.right_shoulder = true;
        profile.left_stick_button = true;
        profile.right_stick_button = true;
        let state = read_state(&profile);
        assert!(state.held(Button::LeftBumper));
        assert!(state.held(Button::RightBumper));
        assert!(state.held(Button::LeftStick));
        assert!(state.held(Button::RightStick));
    }

    #[test]
    fn trigger_values_map_and_clamp() {
        let mut profile = GamepadProfile::idle();
        profile.left_trigger = 0.25;
        profile.right_trigger = 1.0;
        assert_eq!(read_state(&profile).triggers, [0.25, 1.0]);

        profile.left_trigger = -0.5;
        profile.right_trigger = 1.75;
        assert_eq!(read_state(&profile).triggers, [0.0, 1.0]);

        profile.left_trigger = f32::NAN;
        profile.right_trigger = f32::INFINITY;
        assert_eq!(read_state(&profile).triggers, [0.0, 1.0]);
    }

    #[test]
    fn stick_axes_keep_sign_and_sanitize() {
        let mut profile = GamepadProfile::idle();
        profile.left_stick_x = 0.5;
        profile.left_stick_y = -1.0;
        profile.right_stick_x = -0.25;
        profile.right_stick_y = 0.75;
        let state = read_state(&profile);
        assert_eq!(state.left, [0.5, -1.0]);
        assert_eq!(state.right, [-0.25, 0.75]);

        profile.left_stick_x = 1.5;
        profile.left_stick_y = -2.0;
        profile.right_stick_x = f32::NAN;
        profile.right_stick_y = f32::NEG_INFINITY;
        let clamped = read_state(&profile);
        assert_eq!(clamped.left, [1.0, -1.0]);
        assert_eq!(clamped.right, [0.0, -1.0]);
    }
}
