//! Byte decoding, logical-line scanning, and key/value splitting for `.properties` files.

/// Decodes bytes as UTF-8 when valid, otherwise falls back to ISO-8859-1 for the entire slice.
pub(crate) fn decode_utf8_or_latin1(bytes: &[u8]) -> Vec<char> {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.chars().collect(),
        Err(_) => decode_latin1(bytes),
    }
}

/// Decodes bytes unconditionally as ISO-8859-1.
pub(crate) fn decode_latin1(bytes: &[u8]) -> Vec<char> {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Splits a logical line into raw `(key_slice, value_slice)` before escape decoding.
pub(crate) fn split_entry(line: &[char]) -> (&[char], &[char]) {
    let mut key_end = 0;
    let mut value_start = line.len();
    let mut saw_delimiter = false;
    let mut escaped = false;

    while key_end < line.len() {
        let ch = line[key_end];
        if !escaped && (ch == '=' || ch == ':') {
            value_start = key_end + 1;
            saw_delimiter = true;
            break;
        }
        if !escaped && is_ws(ch) {
            value_start = key_end + 1;
            break;
        }
        escaped = if ch == '\\' { !escaped } else { false };
        key_end += 1;
    }

    while value_start < line.len() {
        let ch = line[value_start];
        if is_ws(ch) {
            value_start += 1;
            continue;
        }
        if !saw_delimiter && (ch == '=' || ch == ':') {
            saw_delimiter = true;
            value_start += 1;
            continue;
        }
        break;
    }

    (&line[..key_end], &line[value_start..])
}

/// Counts the 1-based physical line number at the end of `consumed`.
pub(crate) fn line_number_at(consumed: &[char]) -> usize {
    let mut breaks = 0usize;
    let mut idx = 0;
    while idx < consumed.len() {
        match consumed[idx] {
            '\n' => breaks += 1,
            '\r' if consumed.get(idx + 1) != Some(&'\n') => breaks += 1,
            _ => {}
        }
        idx += 1;
    }
    match consumed.last() {
        Some('\n' | '\r') => breaks,
        _ => breaks + 1,
    }
}

/// Iterates over logical entries in a properties character slice, dropping comments and blank lines
/// and joining backslash-continued physical lines.
pub(crate) struct LogicalLines<'a> {
    input: &'a [char],
    cursor: usize,
}

impl<'a> LogicalLines<'a> {
    pub(crate) fn new(input: &'a [char]) -> Self {
        Self { input, cursor: 0 }
    }

    pub(crate) fn cursor(&self) -> usize {
        self.cursor
    }

    pub(crate) fn next_line(&mut self) -> Option<Vec<char>> {
        let mut buf = Vec::new();
        let mut skipping_leading_ws = true;
        let mut continued = false;
        let mut trailing_escape = false;

        loop {
            if self.cursor >= self.input.len() {
                if buf.is_empty() {
                    return None;
                }
                if trailing_escape {
                    buf.pop();
                }
                return Some(buf);
            }

            let ch = self.input[self.cursor];
            self.cursor += 1;

            if skipping_leading_ws {
                if is_ws(ch) {
                    continue;
                }
                if !continued && is_eol(ch) {
                    continue;
                }
                skipping_leading_ws = false;
                continued = false;
            }

            if buf.is_empty() && (ch == '#' || ch == '!') {
                self.skip_comment();
                skipping_leading_ws = true;
                continue;
            }

            if !is_eol(ch) {
                buf.push(ch);
                trailing_escape = if ch == '\\' { !trailing_escape } else { false };
                continue;
            }

            if buf.is_empty() {
                skipping_leading_ws = true;
                continue;
            }

            if self.cursor >= self.input.len() {
                if trailing_escape {
                    buf.pop();
                }
                return Some(buf);
            }

            if trailing_escape {
                buf.pop();
                if ch == '\r' && self.input[self.cursor] == '\n' {
                    self.cursor += 1;
                }
                skipping_leading_ws = true;
                continued = true;
                trailing_escape = false;
            } else {
                return Some(buf);
            }
        }
    }

    fn skip_comment(&mut self) {
        while let Some(&ch) = self.input.get(self.cursor) {
            self.cursor += 1;
            if is_eol(ch) {
                break;
            }
        }
    }
}

#[inline]
fn is_ws(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\u{000C}')
}

#[inline]
fn is_eol(ch: char) -> bool {
    matches!(ch, '\n' | '\r')
}
