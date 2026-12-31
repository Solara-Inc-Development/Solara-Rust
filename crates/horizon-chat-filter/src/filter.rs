//! Run-length compiled word list matcher supporting embedded, whole-word, spread, and allow rules.

use crate::normalise::{self, Run, Text};

/// Built-in word list used when `Config::words_file` is empty.
pub const DEFAULT_WORDS: &str = include_str!("../data/slurs.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MatchKind {
    Embedded,
    Whole,
    Spread,
}

#[derive(Debug)]
struct Rule {
    runs: Vec<Run>,
    kind: MatchKind,
}

/// Compiled chat filter indexed by first normalized letter (`a`..=`z`, plus `OTHER` bucket `26`).
#[derive(Debug)]
pub struct Filter {
    rules: Vec<Rule>,
    by_first: [Vec<usize>; 27],
    allow_rules: Vec<(Vec<Run>, bool)>,
}

impl Filter {
    /// Compiles a newline-delimited word list (`#` comment, `!word` / `!prefix*` allow,
    /// `=word` whole-word block, `~word` cross-word spread block, bare `word` embedded block).
    pub fn new(list: &str) -> Self {
        let mut filter = Self {
            rules: Vec::new(),
            by_first: Default::default(),
            allow_rules: Vec::new(),
        };

        for raw in list.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(allowed) = line.strip_prefix('!') {
                let (word, is_prefix) = match allowed.strip_suffix('*') {
                    Some(prefix) => (prefix, true),
                    None => (allowed, false),
                };
                let runs = normalise::word(word);
                if !runs.is_empty() {
                    filter.allow_rules.push((runs, is_prefix));
                }
                continue;
            }

            let (kind, body) = if let Some(rest) = line.strip_prefix('=') {
                (MatchKind::Whole, rest)
            } else if let Some(rest) = line.strip_prefix('~') {
                (MatchKind::Spread, rest)
            } else {
                (MatchKind::Embedded, line)
            };

            let runs = normalise::word(body);
            let Some(first) = runs.first() else {
                continue;
            };
            let idx = filter.rules.len();
            filter.by_first[usize::from(first.letter)].push(idx);
            filter.rules.push(Rule { runs, kind });
        }

        filter
    }

    /// Compiles the embedded default word list.
    pub fn default_list() -> Self {
        Self::new(DEFAULT_WORDS)
    }

    /// Number of compiled blocking rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Returns `true` when there are no blocking rules.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Returns `true` if `text` matches any active blocking rule after Unicode/leetspeak folding.
    pub fn matches(&self, text: &str) -> bool {
        let normalized = Text::new(text);
        let runs = &normalized.runs;

        for &(start, end) in normalized.words.iter().chain(&normalized.spaced) {
            if self.matches_word(&runs[start..end]) {
                return true;
            }
        }

        for (word_idx, &offset) in normalized.joined_at.iter().enumerate() {
            let bucket = usize::from(normalized.joined[offset].letter);
            for &rule_idx in &self.by_first[bucket] {
                let rule = &self.rules[rule_idx];
                if rule.kind == MatchKind::Spread
                    && runs_match(&rule.runs, &normalized.joined[offset..], false)
                    && normalized.spans_words(word_idx, rule.runs.len())
                {
                    return true;
                }
            }
        }

        false
    }

    fn matches_word(&self, word: &[Run]) -> bool {
        if self
            .allow_rules
            .iter()
            .any(|(pattern, is_prefix)| !*is_prefix && runs_match(pattern, word, true))
        {
            return false;
        }

        let longest_prefix = self
            .allow_rules
            .iter()
            .filter(|(pattern, is_prefix)| *is_prefix && runs_match(pattern, word, false))
            .map(|(pattern, _)| pattern.len())
            .max();

        if let Some(covered_len) = longest_prefix {
            return self.matches_embedded_tail(&word[covered_len..]);
        }

        for pos in 0..word.len() {
            let bucket = usize::from(word[pos].letter);
            for &rule_idx in &self.by_first[bucket] {
                let rule = &self.rules[rule_idx];
                let exact = rule.kind == MatchKind::Whole;
                if (!exact || pos == 0) && runs_match(&rule.runs, &word[pos..], exact) {
                    return true;
                }
            }
        }
        false
    }

    fn matches_embedded_tail(&self, tail: &[Run]) -> bool {
        for pos in 0..tail.len() {
            let bucket = usize::from(tail[pos].letter);
            if self.by_first[bucket].iter().any(|&rule_idx| {
                let rule = &self.rules[rule_idx];
                rule.kind != MatchKind::Whole && runs_match(&rule.runs, &tail[pos..], false)
            }) {
                return true;
            }
        }
        false
    }
}

#[inline]
fn runs_match(pattern: &[Run], target: &[Run], exact_len: bool) -> bool {
    if target.len() < pattern.len() || (exact_len && target.len() != pattern.len()) {
        return false;
    }
    pattern
        .iter()
        .zip(target)
        .all(|(p, t)| p.letter == t.letter && t.count >= p.count)
}
