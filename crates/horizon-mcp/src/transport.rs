//! Line-delimited JSON-RPC 2.0 transport over any `BufRead` / `Write` pair.

use serde_json::Value;
use std::io::{BufRead, Write};

/// Processes one JSON-RPC message per non-empty line until EOF or reader error.
pub(crate) fn run_line_loop<R, W, H>(reader: R, mut writer: W, mut handle: H) -> Result<(), String>
where
    R: BufRead,
    W: Write,
    H: FnMut(&str) -> Option<Value>,
{
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line) {
            writeln!(writer, "{reply}")
                .and_then(|()| writer.flush())
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}
