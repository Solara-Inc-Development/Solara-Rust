//! The dev-only reader for `.hzperf` captures (docs/perf-platform.md §2.2).

pub mod attach;
pub mod bare;
pub mod bench_diff;
pub mod cli;
pub mod diff;
mod diff_calls;
pub mod error;
pub mod export;
pub mod follow;
mod health;
pub mod ids;
mod inflate;
pub mod mcp;
pub mod names;
pub mod ops;
pub mod query;
pub mod read;
pub mod request;
pub mod samples;
pub mod stats;
pub mod summary;
pub mod view;
#[cfg(feature = "wasm")]
pub mod wasm;
pub mod watch;
pub mod wire;

pub use error::Error;
pub use follow::{Entry, Follower};
pub use read::read_capture;
pub use summary::{Baseline, DEFAULT_BUDGET, SummaryOptions, summarize};

/// Solara-Rust's `.hzperf` capture reader & analyzer facade.
pub mod solara_perf {
    #[cfg(feature = "wasm")]
    pub use super::wasm;
    pub use super::{
        Baseline, DEFAULT_BUDGET, Entry, Error, Follower, SummaryOptions, attach, bare, bench_diff,
        cli, diff, error, export, follow, ids, mcp, names, ops, query, read, read_capture, request,
        samples, stats, summarize, summary, view, watch, wire,
    };
}
