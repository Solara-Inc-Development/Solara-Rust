//! Pure formatting helpers for `/pregen` command feedback and progress messages.

use horizon_hooks::pregen::StallReport;

/// Formats a duration in seconds as `Xs`, `Xm YYs`, or `Xh YYm ZZs`.
pub(crate) fn format_duration(seconds: f64) -> String {
    let clamped = if seconds.is_finite() && seconds > 0.0 {
        seconds.round() as u64
    } else {
        0
    };
    let hours = clamped / 3_600;
    let minutes = (clamped / 60) % 60;
    let secs = clamped % 60;
    match (hours, minutes) {
        (0, 0) => format!("{secs}s"),
        (0, m) => format!("{m}m {secs:02}s"),
        (h, m) => format!("{h}h {m:02}m {secs:02}s"),
    }
}

/// Formats the initial message emitted when pregeneration starts.
pub(crate) fn start_message(
    total: u64,
    dim_id: &str,
    circle: bool,
    radius: i32,
    center: [i32; 2],
) -> String {
    let shape = if circle { "circle" } else { "square" };
    let [x, z] = center;
    format!("Pregenerating {total} chunks of {dim_id}: a {shape} of radius {radius} around {x} {z}")
}

/// Formats a single progress line using elapsed running time in seconds.
pub(crate) fn progress_message(dim_id: &str, done: u64, total: u64, elapsed_secs: f64) -> String {
    let rate = done as f64 / elapsed_secs.max(1e-3);
    let remaining_chunks = total.saturating_sub(done);
    let pct = 100.0 * done as f64 / total.max(1) as f64;
    let remaining_text = if done >= total {
        "nothing".to_owned()
    } else if rate > 0.0 {
        format_duration(remaining_chunks as f64 / rate)
    } else {
        "unknown".to_owned()
    };
    format!(
        "Pregenerating {dim_id}: {done} of {total} chunks ({pct:.1}%), {rate:.1} chunks/s, {remaining_text} left"
    )
}

/// Formats the stall warning when a row stops advancing for `STALL_THRESHOLD`.
pub(crate) fn stall_warning(first_chunk: Option<&(i32, i32)>, report: &StallReport) -> String {
    format!(
        "Solara-Rust: pregeneration waits on row {first_chunk:?}: {} not loaded, {} being lit, \
         {} unlit with no light job (queued again), {} not post-processed; {}",
        report.missing, report.lighting, report.unlit, report.waiting, report.stages,
    )
}
