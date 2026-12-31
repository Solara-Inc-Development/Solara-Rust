//! macOS `GameController.framework` reader via `objc2`.

use objc2::rc::autoreleasepool;

use crate::profile::GamepadProfile;

/// Read the first attached controller's buttons and axes, or `None` if none reports one.
/// GameController wants the main thread, which the game's poll is.
pub fn poll() -> Option<(GamepadProfile, Option<String>)> {
    let _main_thread = objc2::MainThreadMarker::new()?;
    // SAFETY: every object here is retained through the getter that returned it, and the
    // calls only read their state.
    unsafe {
        let controllers = objc2_game_controller::GCController::controllers();
        for index in 0..controllers.count() {
            let controller = controllers.objectAtIndex(index);
            // No isAttachedToDevice() check: it reports closeness to the host device,
            // not connection, and controllers() already lists connected controllers.
            if let Some(ext) = controller.extendedGamepad() {
                return Some((read_extended(&ext), describe(&controller)));
            }
        }
    }
    None
}

/// One extended gamepad's profile: every button and axis, with the elements GameController
/// guarantees present (triggers, shoulders, sticks, dpad, face buttons).
fn read_extended(pad: &objc2_game_controller::GCExtendedGamepad) -> GamepadProfile {
    // SAFETY: every element is retained through the getter that returned it and is read
    // only while this profile is being built.
    unsafe {
        let mut profile = GamepadProfile {
            left_trigger: value(&pad.leftTrigger()),
            right_trigger: value(&pad.rightTrigger()),
            left_shoulder: pressed(&pad.leftShoulder()),
            right_shoulder: pressed(&pad.rightShoulder()),
            ..GamepadProfile::default()
        };
        profile.dpad_up = pressed(&pad.dpad().up());
        profile.dpad_down = pressed(&pad.dpad().down());
        profile.dpad_left = pressed(&pad.dpad().left());
        profile.dpad_right = pressed(&pad.dpad().right());
        profile.left_stick_x = pad.leftThumbstick().xAxis().value();
        profile.left_stick_y = pad.leftThumbstick().yAxis().value();
        profile.right_stick_x = pad.rightThumbstick().xAxis().value();
        profile.right_stick_y = pad.rightThumbstick().yAxis().value();
        // The menu button is always there; options and the stick buttons may not be.
        profile.button_menu = pressed(&pad.buttonMenu());
        if let Some(button) = pad.buttonOptions() {
            profile.button_options = pressed(&button);
        }
        profile.button_a = pressed(&pad.buttonA());
        profile.button_b = pressed(&pad.buttonB());
        profile.button_x = pressed(&pad.buttonX());
        profile.button_y = pressed(&pad.buttonY());
        if let Some(button) = pad.leftThumbstickButton() {
            profile.left_stick_button = pressed(&button);
        }
        if let Some(button) = pad.rightThumbstickButton() {
            profile.right_stick_button = pressed(&button);
        }
        profile
    }
}

fn pressed(button: &objc2_game_controller::GCControllerButtonInput) -> bool {
    // SAFETY: the element is retained by its getter and only read here.
    unsafe { button.isPressed() }
}

fn value(button: &objc2_game_controller::GCControllerButtonInput) -> f32 {
    // SAFETY: the element is retained by its getter and only read here.
    unsafe { button.value().clamp(0.0, 1.0) }
}

/// The one log line when the fallback takes over, naming the controller it reads.
pub fn log_adopted(name: Option<&str>) {
    match name {
        Some(name) => {
            log::info!("Controller input via GameController (gilrs silent): {name}");
        }
        None => {
            log::info!("Controller input via GameController (gilrs silent)");
        }
    }
}

/// Use the controller we polled. A fresh list may have a different pad at this index or none.
fn describe(controller: &objc2_game_controller::GCController) -> Option<String> {
    // SAFETY: poll retains the controller, and the name strings are read inside the pool.
    unsafe {
        use objc2_game_controller::GCDevice;
        let vendor = controller.vendorName();
        let category = controller.productCategory();
        Some(autoreleasepool(|pool| {
            let category = category.to_str(pool).to_owned();
            match vendor {
                Some(vendor) => {
                    let vendor = vendor.to_str(pool).to_owned();
                    format!("{vendor} ({category})")
                }
                None => category,
            }
        }))
    }
}
