//! Controller platform utilities for Solara-Rust.
//!
//! Currently exposes the inventory pointer cursor geometry and sprite asset (`pad_cursor`);
//! additional gamepad subsystems migrate here incrementally as engine input hooks stabilize.
#![forbid(unsafe_code)]

pub mod pad_cursor;

/// Solara-Rust facade for controller platform primitives.
pub mod solara_controllers {
    pub use super::pad_cursor;
}
