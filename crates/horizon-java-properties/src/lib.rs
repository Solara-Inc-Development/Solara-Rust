//! Pure-Rust implementation of the `java.util.Properties` file format and JDK UTC date formatting.
//!
//! Written as a zero-dependency crate (verified by unit test) so WASM and server-file crates can
//! parse and serialize Java `.properties` files without pulling in engine dependencies.
#![forbid(unsafe_code)]

mod calendar;
mod escape;
mod reader;

use std::collections::HashMap;

pub use calendar::{civil_from_days, date_string, days_from_civil, now_millis};
pub use escape::Malformed;

/// Key/value properties map matching `java.util.Properties` (last duplicate key wins).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Properties {
    pub map: HashMap<String, String>,
}

impl Properties {
    /// Looks up a key's value.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    /// Inserts or replaces a key/value entry.
    pub fn put(&mut self, key: &str, value: String) {
        self.map.insert(key.to_owned(), value);
    }

    /// Removes a key and returns its previous value, if present.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.map.remove(key)
    }

    /// Parses properties from already-decoded characters.
    pub fn load(text: &[char]) -> Result<Self, Malformed> {
        Self::load_with_line(text).map_err(|(err, _)| err)
    }

    /// Parses bytes as UTF-8, falling back to ISO-8859-1 if the input is not valid UTF-8.
    pub fn load_file(bytes: &[u8]) -> Result<Self, Malformed> {
        Self::load(&reader::decode_utf8_or_latin1(bytes))
    }

    /// Like [`Properties::load_file`], but also returns the 1-based physical line number of a
    /// malformed escape sequence (the last line of a multi-line continued entry).
    pub fn load_file_locating(bytes: &[u8]) -> Result<Self, (Malformed, usize)> {
        Self::load_with_line(&reader::decode_utf8_or_latin1(bytes))
    }

    /// Parses bytes unconditionally as ISO-8859-1 (matching `Properties.load(InputStream)`).
    pub fn load_latin1(bytes: &[u8]) -> Result<Self, Malformed> {
        Self::load(&reader::decode_latin1(bytes))
    }

    /// Serializes entries sorted by UTF-16 code-unit order, optionally preceded by a comment and
    /// always followed by the `#<date>` header line.
    pub fn store(&self, comment: Option<&str>, date: &str, esc_unicode: bool) -> String {
        let nl = line_separator();
        let mut out = String::new();
        if let Some(comment) = comment {
            escape::write_comment(&mut out, comment, nl);
        }
        out.push('#');
        out.push_str(date);
        out.push_str(nl);

        let mut keys: Vec<&String> = self.map.keys().collect();
        keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));

        for key in keys {
            out.push_str(&escape::encode_text(key, true, esc_unicode));
            out.push('=');
            out.push_str(&escape::encode_text(&self.map[key], false, esc_unicode));
            out.push_str(nl);
        }
        out
    }

    fn load_with_line(text: &[char]) -> Result<Self, (Malformed, usize)> {
        let mut props = Self::default();
        let mut lines = reader::LogicalLines::new(text);

        while let Some(line) = lines.next_line() {
            let (raw_key, raw_value) = reader::split_entry(&line);
            let line_no = || reader::line_number_at(&text[..lines.cursor()]);
            let key = escape::decode_escapes(raw_key).map_err(|err| (err, line_no()))?;
            let value = escape::decode_escapes(raw_value).map_err(|err| (err, line_no()))?;
            props.map.insert(key, value);
        }

        Ok(props)
    }
}

/// Platform line ending (`"\r\n"` on Windows, `"\n"` elsewhere).
pub fn line_separator() -> &'static str {
    if cfg!(windows) { "\r\n" } else { "\n" }
}

/// Solara-Rust facade for strict `java.util.Properties` parsing and serialization.
pub mod solara_java_properties {
    pub use super::{
        Malformed, Properties, civil_from_days, date_string, days_from_civil, line_separator,
        now_millis,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(s: &str) -> Properties {
        Properties::load(&s.chars().collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn rejects_malformed_unicode_escapes_and_reports_line_numbers() {
        assert_eq!(
            Properties::load_file_locating(b"a=1\nb=\\u12\n"),
            Err((Malformed, 2))
        );
        assert_eq!(
            Properties::load_file_locating(b"a=\\uZZZZ\n"),
            Err((Malformed, 1))
        );
        assert_eq!(
            Properties::load_file_locating(b"a=1\\\n2\nb=\\u00GG\n"),
            Err((Malformed, 3))
        );
    }

    #[test]
    fn latin1_fallback_handles_non_utf8_bytes() {
        let p = Properties::load_file(b"motd=caf\xe9\n").unwrap();
        assert_eq!(p.get("motd"), Some("café"));
    }

    #[test]
    fn parses_like_java() {
        let p = load(
            "# comment\n  ! other\nkey=value\na:b\nc d\n e  =  f g \nmulti=one\\\n    two\nesc=\\u00e9\\t\\x\nempty\nlast=1\nlast=2\r\ncr=1\rnext=2",
        );
        assert_eq!(p.get("key"), Some("value"));
        assert_eq!(p.get("a"), Some("b"));
        assert_eq!(p.get("c"), Some("d"));
        assert_eq!(p.get("e"), Some("f g "));
        assert_eq!(p.get("multi"), Some("onetwo"));
        assert_eq!(p.get("esc"), Some("é\tx"));
        assert_eq!(p.get("empty"), Some(""));
        assert_eq!(p.get("last"), Some("2"));
        assert_eq!(p.get("cr"), Some("1"));
        assert_eq!(p.get("next"), Some("2"));
    }

    #[test]
    fn a_hash_on_an_empty_continued_line_is_a_comment() {
        let p = load("\\\n#x=1\n");
        assert_eq!(p.get("#x"), None);
        let p = load("  \\\r\n  !y=2\nz=3\n");
        assert_eq!((p.get("!y"), p.get("z")), (None, Some("3")));
        let p = load("\\\n\n#c=1\nk=v\n");
        assert_eq!((p.get("#c"), p.get("k")), (None, Some("v")));
        let p = load("k=\\\n#v\n");
        assert_eq!(p.get("k"), Some("#v"));
        let p = load("\\\n#note=\\uZZZZ\nk=v\n");
        assert_eq!(p.get("k"), Some("v"));
    }

    #[test]
    fn stores_sorted_and_escaped() {
        let mut p = Properties::default();
        p.put("level-type", "minecraft:normal".into());
        p.put("motd", " A=B#".into());
        p.put("b key", "é".into());
        let s = p.store(Some("Minecraft server properties"), "DATE", false);
        assert_eq!(
            s,
            "#Minecraft server properties\n#DATE\nb\\ key=é\nlevel-type=minecraft\\:normal\nmotd=\\ A\\=B\\#\n"
                .replace('\n', line_separator())
        );
        assert!(p.store(None, "D", true).contains("b\\ key=\\u00E9"));
    }

    #[test]
    fn a_nul_and_a_non_bmp_character_are_written_as_java_writes_them() {
        let p = load("k=\\u0000\\uD83D\\uDE00x");
        assert_eq!(p.get("k"), Some("\u{0}\u{1F600}x"));
        assert_eq!(
            p.store(None, "D", false),
            format!("#D{nl}k=\u{0}\u{1F600}x{nl}", nl = line_separator())
        );
        assert!(
            p.store(None, "D", true)
                .contains("k=\\u0000\\uD83D\\uDE00x")
        );
    }

    #[test]
    fn edge_cases_empty_escapes_surrogates_and_comments() {
        assert!(load("").map.is_empty());
        assert!(load("   \t\r\n# only comment").map.is_empty());

        let trailing = load("k=v\\");
        assert_eq!(trailing.get("k"), Some("v"));

        let escaped_sep = load("a\\=b=1\nc\\\\=2");
        assert_eq!(escaped_sep.get("a=b"), Some("1"));
        assert_eq!(escaped_sep.get("c\\"), Some("2"));

        let lone_surrogate = load("s=\\uD800");
        assert_eq!(lone_surrogate.get("s"), Some("\u{FFFD}"));

        let mut p = Properties::default();
        p.put("k", "v".into());
        let stored = p.store(Some("line1\r\n!kept\nline3\nπ"), "D", false);
        let nl = line_separator();
        assert_eq!(
            stored,
            format!("#line1{nl}!kept{nl}#line3{nl}#\\u03C0{nl}#D{nl}k=v{nl}")
        );
        assert_eq!(p.remove("k"), Some("v".into()));
        assert_eq!(p.remove("k"), None);
    }

    #[test]
    fn the_crate_has_no_dependency_beyond_the_standard_library() {
        let manifest = include_str!("../Cargo.toml");
        let mut table = "";
        for line in manifest.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                table = name;
            } else if table.contains("dependencies") && !line.is_empty() && !line.starts_with('#') {
                panic!("Cargo.toml lists a dependency in [{table}]: {line}");
            }
        }
    }

    #[test]
    fn dates() {
        assert_eq!(date_string(0), "Thu Jan 01 00:00:00 UTC 1970");
        assert_eq!(days_from_civil(2026, 10, 12), 20_738);
        assert_eq!(civil_from_days(20_738), (2026, 10, 12));
        // Pre-epoch date handling via Euclidean division.
        assert_eq!(date_string(-1_000), "Wed Dec 31 23:59:59 UTC 1969");
    }
}
