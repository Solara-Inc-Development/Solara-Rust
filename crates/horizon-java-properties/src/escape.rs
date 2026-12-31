//! Escape decoding and encoding matching the `java.util.Properties` specification.

use std::fmt::Write as _;

/// Error returned when a `\uXXXX` escape sequence is truncated or contains non-hex characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed;

impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Malformed \\uxxxx encoding.")
    }
}

impl std::error::Error for Malformed {}

/// Decodes backslash and `\uXXXX` escapes inside a property key or value.
///
/// Consecutive `\uXXXX` code units are buffered and decoded together as UTF-16 so surrogate pairs
/// produce their combined Unicode scalar value, while unpaired surrogates map to `U+FFFD`.
pub(crate) fn decode_escapes(chars: &[char]) -> Result<String, Malformed> {
    let mut output = String::with_capacity(chars.len());
    let mut pending_utf16: Vec<u16> = Vec::new();
    let mut idx = 0;

    while idx < chars.len() {
        let ch = chars[idx];
        idx += 1;

        if ch != '\\' {
            flush_utf16(&mut pending_utf16, &mut output);
            output.push(ch);
            continue;
        }

        let Some(&escaped) = chars.get(idx) else {
            // Trailing lone backslash is discarded by the spec.
            break;
        };
        idx += 1;

        if escaped == 'u' {
            let unit = parse_hex_u16(chars, idx)?;
            idx += 4;
            pending_utf16.push(unit);
            continue;
        }

        flush_utf16(&mut pending_utf16, &mut output);
        output.push(match escaped {
            't' => '\t',
            'r' => '\r',
            'n' => '\n',
            'f' => '\u{000C}',
            literal => literal,
        });
    }

    flush_utf16(&mut pending_utf16, &mut output);
    Ok(output)
}

fn parse_hex_u16(chars: &[char], start: usize) -> Result<u16, Malformed> {
    let digits = chars.get(start..start + 4).ok_or(Malformed)?;
    let mut value = 0u16;
    for &digit in digits {
        let nibble = digit.to_digit(16).ok_or(Malformed)? as u16;
        value = (value << 4) | nibble;
    }
    Ok(value)
}

fn flush_utf16(units: &mut Vec<u16>, output: &mut String) {
    if units.is_empty() {
        return;
    }
    for decoded in char::decode_utf16(units.drain(..)) {
        output.push(decoded.unwrap_or(char::REPLACEMENT_CHARACTER));
    }
}

/// Escapes a key (`escape_all_spaces = true`) or value (`escape_all_spaces = false`).
pub(crate) fn encode_text(text: &str, escape_all_spaces: bool, escape_unicode: bool) -> String {
    let mut out = String::with_capacity(text.len().saturating_mul(2));
    for (index, ch) in text.chars().enumerate() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{000C}' => out.push_str("\\f"),
            ' ' => {
                if escape_all_spaces || index == 0 {
                    out.push('\\');
                }
                out.push(' ');
            }
            '=' | ':' | '#' | '!' => {
                out.push('\\');
                out.push(ch);
            }
            other => {
                let code = other as u32;
                if escape_unicode && !(0x20..=0x7E).contains(&code) {
                    let mut buf = [0u16; 2];
                    for unit in other.encode_utf16(&mut buf) {
                        let _ = write!(out, "\\u{unit:04X}");
                    }
                } else {
                    out.push(other);
                }
            }
        }
    }
    out
}

/// Formats a `#`-prefixed properties comment, handling line breaks and non-Latin-1 code units.
pub(crate) fn write_comment(out: &mut String, comment: &str, newline: &str) {
    out.push('#');
    let units: Vec<u16> = comment.encode_utf16().collect();
    let mut i = 0;

    while i < units.len() {
        let unit = units[i];
        if unit > 0x00FF {
            let _ = write!(out, "\\u{unit:04X}");
            i += 1;
            continue;
        }
        if unit == u16::from(b'\r') || unit == u16::from(b'\n') {
            out.push_str(newline);
            if unit == u16::from(b'\r') && units.get(i + 1) == Some(&u16::from(b'\n')) {
                i += 1;
            }
            let next = units.get(i + 1).copied();
            if next != Some(u16::from(b'#')) && next != Some(u16::from(b'!')) {
                out.push('#');
            }
            i += 1;
            continue;
        }
        let start = i;
        while i < units.len()
            && units[i] <= 0x00FF
            && units[i] != u16::from(b'\r')
            && units[i] != u16::from(b'\n')
        {
            i += 1;
        }
        for &byte in &units[start..i] {
            out.push(char::from(byte as u8));
        }
    }

    out.push_str(newline);
}
