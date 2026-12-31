//! The narrator: vanilla's text-to-speech (`GameNarrator` over
//! `com.mojang.text2speech.Narrator` 1.19.12) and the screen narration state
//! (`ScreenNarrationCollector` and `Screen`'s narration timing, [`screen`]).
//!
//! One narrator per process, as `Minecraft.narrator`: [`init`] opens the
//! platform's speech on its own thread (SAPI on Windows, NSSpeechSynthesizer
//! on macOS, flite on Linux, as text2speech does), and the free functions are
//! `GameNarrator`'s methods. Speaking never blocks the caller: the speech
//! thread takes the calls in order. Until [`init`] (the dedicated server,
//! tests) the narrator is inactive, as text2speech's `Narrator.EMPTY`.

mod narrator;
pub mod screen;
mod speech;
mod status;

use std::sync::{Mutex, MutexGuard};

pub use narrator::{GameNarrator, Sink};
pub use status::{Status, toast};

static NARRATOR: Mutex<GameNarrator> = Mutex::new(GameNarrator::new());

fn global() -> MutexGuard<'static, GameNarrator> {
    NARRATOR.lock().unwrap_or_else(|e| e.into_inner())
}

/// `new GameNarrator`: opens the platform's speech on its own thread. With
/// `HORIZON_NO_AUDIO` set the narrator is active but silent, so scripted runs
/// still narrate into [`recent`]. Calling it again does nothing.
pub fn init() {
    let mut narrator = global();
    if narrator.sink.is_none() {
        narrator.sink = Some(Box::new(speech::Thread::spawn(
            std::env::var_os("HORIZON_NO_AUDIO").is_some(),
        )));
    }
}

/// `destroy`: stops speaking and closes the speech.
pub fn destroy() {
    if let Some(mut sink) = global().sink.take() {
        sink.clear();
    }
}

pub fn set_status(status: Status) {
    global().set_status(status);
}

pub fn status() -> Status {
    global().status()
}

pub fn set_volume(volume: f32) {
    global().set_volume(volume);
}

pub fn is_active() -> bool {
    global().is_active()
}

pub fn say_chat_queued(message: &str) {
    global().say_chat_queued(message);
}

pub fn say_system_chat_queued(message: &str) {
    global().say_system_chat_queued(message);
}

pub fn say_system_queued(message: &str) {
    global().say_system_queued(message);
}

pub fn say_system_now(message: &str) {
    global().say_system_now(message);
}

pub fn update_status(status: Status, announcement: &str) {
    global().update_status(status, announcement);
}

pub fn clear() {
    global().clear();
}

/// The last messages the narrator was asked to say, oldest first.
pub fn recent() -> Vec<String> {
    global().recent()
}

/// Runs `f` on the game's narrator under one lock: a mod's line is checked
/// against the option and the speech and said without another caller between.
pub fn with_narrator<R>(f: impl FnOnce(&mut GameNarrator) -> R) -> R {
    f(&mut global())
}

/// Solara-Rust's text-to-speech & screen narration facade.
pub mod solara_narrator {
    pub use super::{
        GameNarrator, Sink, Status, clear, destroy, init, is_active, recent, say_chat_queued,
        say_system_chat_queued, say_system_now, say_system_queued, screen, set_status, set_volume,
        status, toast, update_status, with_narrator,
    };
}
