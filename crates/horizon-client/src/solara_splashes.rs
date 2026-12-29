//! Original yellow bouncing title-screen splash lines for Solara-Rust.
//!
//! Zero Mojang splash text is copied here. Lines are appended cleanly to the
//! title pool when vanilla's default `splashes.txt` is active; resource packs
//! that replace `assets/minecraft/texts/splashes.txt` still take full priority.

/// Curated Solara-Rust splashes shown alongside the classic title logo.
pub const SPLASHES: &[&str] = &[
    "Powered by Solara-Rust!",
    "Zero garbage collection pauses!",
    "Fearless concurrency!",
    "Written in pure Rust!",
    "Blazingly smooth frames!",
    "Vanilla feel, native speed!",
    "Solara-Rust Edition!",
    "No JVM warmup needed!",
    "Memory safe block crafting!",
    "Compiled ahead of time!",
    "Instant world loading!",
    "Owned by the borrow checker!",
    "Try Solara Launcher!",
    "Zero panics on bad packets!",
    "Native Linux & Windows!",
    "Freshly optimized!",
    "Now with 0% GC stutter!",
    "Built by Solara-Inc!",
    "Clean-room 3D stone banner!",
    "Crisp default pixels!",
    "Cargo build --release!",
    "Match arms exhaustive!",
    "No null pointer exceptions!",
    "Stay hydrated & mine smart!",
    "Don't dig straight down!",
    "Check your Y-level!",
    "Keep a water bucket handy!",
    "Torches save worlds!",
    "Light up those caves!",
    "Always sleep in a bed? Not in the Nether!",
    "Redstone obeys physics... mostly!",
    "Chunk meshing in parallel!",
    "SIMD goes brrrr!",
    "Frame pacing perfection!",
    "Respect the creeper hiss!",
    "Iron farm approved!",
    "Ready for 20 TPS!",
    "Low latency, high FPS!",
    "Open standards, native binary!",
    "No extra fonts bloated in!",
    "100% vanilla menu sprites!",
    "Sandboxed WASM mods!",
    "Fast startup, long nights!",
    "May your diamonds be plentiful!",
    "Remember to back up your worlds!",
    "Craft, explore, optimize!",
    "Solara shines bright!",
    "Rusty, trusty, and fast!",
];

/// Appends [`SPLASHES`] to `pool` (one per line) when a default vanilla pool is loaded.
pub fn append_to(pool: &mut String) {
    let extra: usize = SPLASHES.iter().map(|s| s.len() + 1).sum::<usize>() + 1;
    pool.reserve(extra);
    if !pool.is_empty() && !pool.ends_with('\n') {
        pool.push('\n');
    }
    for line in SPLASHES {
        pool.push_str(line);
        pool.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splashes_are_non_empty_unique_and_rebranded() {
        let mut seen = std::collections::HashSet::new();
        for &line in SPLASHES {
            assert!(!line.trim().is_empty(), "empty splash");
            assert!(
                !line.to_lowercase().contains("horizon"),
                "stale brand in splash: {line}"
            );
            assert!(seen.insert(line), "duplicate splash: {line}");
        }
        assert!(SPLASHES.len() >= 40);
    }

    #[test]
    fn append_to_preserves_existing_lines_first() {
        let mut pool = "First line!".to_owned();
        append_to(&mut pool);
        let lines: Vec<_> = pool.lines().collect();
        assert_eq!(lines[0], "First line!");
        assert_eq!(lines[1], SPLASHES[0]);
        assert_eq!(lines.len(), 1 + SPLASHES.len());
    }
}
