//! Apple's GameController framework for macOS: the framework's read of a gamepad.
//!
//! Some Bluetooth gamepads (a Switch-mode pad in particular) arrive through an HID path
//! gilrs' macOS IOHID reader never sees, while Apple's GameController reads the same pad
//! fine. When a connected pad has been silent, the client adopts the first attached
//! controller and polls it once per frame; its input plays exactly like gilrs' own.
//!
//! The crate holds the mapping to a [`horizon_client_input::gamepad::PadState`] and the
//! framework's read; the read only runs on the main thread.
#![cfg_attr(not(target_os = "macos"), forbid(unsafe_code))]

#[cfg(target_os = "macos")]
mod macos;
mod profile;

use horizon_client_input::gamepad::PadState;

#[cfg(target_os = "macos")]
pub use macos::{log_adopted, poll};
pub use profile::{GamepadProfile, read_state};

#[cfg(not(target_os = "macos"))]
/// Non-macOS: the GameController framework is not here, so nothing is polled.
pub fn poll() -> Option<(GamepadProfile, Option<String>)> {
    None
}

#[cfg(not(target_os = "macos"))]
/// Non-macOS: no framework to adopt, so nothing is logged.
pub fn log_adopted(_name: Option<&str>) {}

/// The GameController backend: the engine's fallback extension point, implemented.
/// Off macOS the framework is not here, so poll() reports no pad and the fallback stays idle.
pub struct GameControllerBackend;

impl horizon_client_input::gamepad::fallback::FallbackBackend for GameControllerBackend {
    fn poll(&self) -> Option<(PadState, Option<String>)> {
        poll().map(|(profile, name)| (read_state(&profile), name))
    }

    fn log_adopted(&self, name: Option<&str>) {
        log_adopted(name)
    }
}

/// Registers the GameController fallback with the engine, before the game runs.
pub fn register() {
    if let Err(e) = horizon_client_input::gamepad::fallback::register(&GameControllerBackend) {
        log::warn!("Controller input via GameController did not register: {e}");
    }
}

/// Solara-Rust's macOS GameController fallback facade.
pub mod solara_gamecontroller {
    pub use super::{
        GameControllerBackend, GamepadProfile, log_adopted, poll, read_state, register,
    };
}
