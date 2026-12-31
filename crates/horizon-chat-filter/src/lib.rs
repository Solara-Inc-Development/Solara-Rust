//! Bounded, Unicode-safe chat moderation filter for Solara-Rust dedicated servers.
#![forbid(unsafe_code)]

mod config;
mod filter;
mod guard;
mod log;
mod normalise;

pub use config::Config;
pub use filter::{DEFAULT_WORDS, Filter};
pub use guard::{Guard, MUTES_FILE, install, load};
pub use horizon_server_files::chat_guard::{Action, Mute};
pub use horizon_server_files::duration::{duration_text, now_millis};
pub use log::{append_log, log_line, utc};
pub use normalise::{Run, Text};

#[cfg(test)]
use guard::MutesFile;
#[cfg(test)]
use std::path::Path;

#[cfg(test)]
mod tests;

/// Solara-Rust facade for Unicode-safe chat moderation.
pub mod solara_chat_filter {
    pub use super::{
        Action, Config, DEFAULT_WORDS, Filter, Guard, MUTES_FILE, Mute, Run, Text, append_log,
        duration_text, install, load, log_line, now_millis, utc,
    };
}
