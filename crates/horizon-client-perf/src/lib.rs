//! Performance captures, network transfer, overlay, profiler pie chart, and
//! server health recording below `horizon-client-lib`.
#![forbid(unsafe_code)]

pub mod client_perf;
pub mod perf_net;
pub mod perf_overlay;
pub mod profiler_chart;
pub mod server_perf;

/// Solara-Rust's client performance overlay & profiler facade.
pub mod solara_client_perf {
    pub use super::{client_perf, perf_net, perf_overlay, profiler_chart, server_perf};
}
