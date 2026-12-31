//! Single-line log sanitization, ISO-8601 UTC formatting, and append-only log writer.

use crate::guard::format_uuid;
use horizon_server_files::chat_guard::Action;
use std::io::Write as _;
use std::path::Path;

const MAX_LOG_TEXT_CHARS: usize = 1_024;
const MAX_LOG_NAME_CHARS: usize = 64;

fn sanitize_single_line(input: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_chars));
    let mut truncated = false;
    for (count, ch) in input.chars().enumerate() {
        if count >= max_chars {
            truncated = true;
            break;
        }
        if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    if truncated {
        out.push_str("...[cut]");
    }
    out
}

/// Formats one moderation log entry without trailing newline.
pub fn log_line(
    now: i64,
    name: &str,
    uuid: u128,
    place: &str,
    count: u32,
    action: Action,
    text: &str,
) -> String {
    let safe_name = sanitize_single_line(name, MAX_LOG_NAME_CHARS);
    let safe_text = sanitize_single_line(text, MAX_LOG_TEXT_CHARS);
    format!(
        "{} {safe_name} {} {place} hit {count} {}: {safe_text}",
        utc(now),
        format_uuid(uuid),
        action.name(),
    )
}

pub(crate) fn parent_dir_to_create(path: &Path) -> Option<&Path> {
    path.parent().filter(|p| !p.as_os_str().is_empty())
}

/// Appends `line` to `path`, creating parent directories if needed.
pub fn append_log(path: &Path, line: &str) -> std::io::Result<()> {
    if let Some(parent) = parent_dir_to_create(path) {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{line}")
}

/// Formats epoch milliseconds as `YYYY-MM-DDTHH:MM:SSZ` (proleptic Gregorian calendar).
pub fn utc(millis: i64) -> String {
    let total_secs = millis.div_euclid(1_000);
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        (rem / 60) % 60,
        rem % 60,
    )
}
