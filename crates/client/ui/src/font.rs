//! Clean-room proportional 8px-tall Minecraft-style bitmap pixel font (full uppercase & lowercase
//! with proper descenders and variable glyph widths) plus optional runtime loader for the player's
//! own local `minecraft/textures/font/ascii.png`. Zero Mojang font files are bundled.

use crate::UiVertex;
use std::sync::OnceLock;

/// Compact `8x8` bitmask + proportional pixel advance width table for ASCII `0x00..=0x7F`.
pub type AsciiFontTable = [([u8; 8], u8); 128];

/// Optional runtime-loaded glyph table from the player's local `ascii.png` (`0x00..=0x7F`).
static RUNTIME_ASCII_FONT: OnceLock<Box<AsciiFontTable>> = OnceLock::new();

/// Installs a runtime-loaded `ascii.png` bitmap table (`([row_bits; 8], pixel_width)` per ASCII byte).
/// Bit `7` is the leftmost pixel (`x = 0`), bit `0` is `x = 7`. Calling more than once is a no-op.
pub fn set_runtime_ascii_font(glyphs: Box<AsciiFontTable>) {
    let _ = RUNTIME_ASCII_FONT.set(glyphs);
}

/// Returns true if a runtime `ascii.png` font from the player's local installation is active.
pub fn has_runtime_ascii_font() -> bool {
    RUNTIME_ASCII_FONT.get().is_some()
}

/// Legacy clean-room 5x7 uppercase glyph helper kept for Unicode/UI compatibility tests.
pub const fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '&' => [
            0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101,
        ],
        ' ' => [0; 7],
        'é' | 'É' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' => [
            0b00100, 0b01000, 0b11111, 0b10000, 0b11110, 0b10000, 0b11111,
        ],
        'á' | 'Á' | 'à' | 'À' | 'â' | 'Â' | 'ä' | 'Ä' => [
            0b00100, 0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001,
        ],
        'ñ' | 'Ñ' => [
            0b01110, 0b00000, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001,
        ],
        'ó' | 'Ó' | 'ò' | 'Ò' | 'ô' | 'Ô' | 'ö' | 'Ö' => [
            0b00100, 0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'ú' | 'Ú' | 'ù' | 'Ù' | 'û' | 'Û' | 'ü' | 'Ü' => [
            0b01010, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'ç' | 'Ç' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10001, 0b01110, 0b00100,
        ],
        '★' | '☆' => [
            0b00100, 0b00100, 0b11111, 0b01110, 0b01010, 0b10001, 0b00000,
        ],
        '♥' | '❤' => [
            0b01010, 0b11111, 0b11111, 0b11111, 0b01110, 0b00100, 0b00000,
        ],
        '→' => [
            0b00000, 0b00100, 0b00010, 0b11111, 0b00010, 0b00100, 0b00000,
        ],
        '←' => [
            0b00000, 0b00100, 0b01000, 0b11111, 0b01000, 0b00100, 0b00000,
        ],
        '↑' => [
            0b00100, 0b01110, 0b10101, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '↓' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b10101, 0b01110, 0b00100,
        ],
        '✓' => [
            0b00000, 0b00001, 0b00010, 0b10100, 0b01000, 0b00000, 0b00000,
        ],
        '•' => [
            0b00000, 0b00000, 0b01110, 0b01110, 0b01110, 0b00000, 0b00000,
        ],
        _ if (ch as u32) > 0x7F => [
            0b11111, 0b10001, 0b10101, 0b10001, 0b10101, 0b10001, 0b11111,
        ],
        _ => [
            0b11111, 0b10001, 0b00010, 0b00100, 0b00000, 0b00100, 0b00000,
        ],
    }
}

/// Returns `(rows_8px, advance_width_px)` for our clean-room proportional Minecraft-style 8px font.
/// Bit `7` is the leftmost column (`x = 0`). Baseline sits at row `6`; row `7` is for descenders.
pub fn glyph_mc_8px(ch: char) -> ([u8; 8], u8) {
    if ch.is_ascii()
        && (ch as usize) >= 0x20
        && (ch as usize) <= 0x7E
        && let Some(rt) = RUNTIME_ASCII_FONT.get()
    {
        return rt[ch as usize];
    }
    cleanroom_glyph_mc_8px(ch)
}

#[allow(clippy::too_many_arguments)]
const fn g8(
    r0: u8,
    r1: u8,
    r2: u8,
    r3: u8,
    r4: u8,
    r5: u8,
    r6: u8,
    r7: u8,
    w: u8,
) -> ([u8; 8], u8) {
    (
        [
            r0 << 3,
            r1 << 3,
            r2 << 3,
            r3 << 3,
            r4 << 3,
            r5 << 3,
            r6 << 3,
            r7 << 3,
        ],
        w,
    )
}

const fn cleanroom_glyph_mc_8px(ch: char) -> ([u8; 8], u8) {
    match ch {
        ' ' => ([0; 8], 3),
        '!' => g8(
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b00000, 0b10000, 0, 1,
        ),
        '"' => g8(0b10100, 0b10100, 0b10100, 0, 0, 0, 0, 0, 3),
        '#' => g8(
            0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010, 0, 5,
        ),
        '$' => g8(
            0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100, 0, 5,
        ),
        '%' => g8(
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011, 0, 5,
        ),
        '&' => g8(
            0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101, 0, 5,
        ),
        '\'' => g8(0b10000, 0b10000, 0b10000, 0, 0, 0, 0, 0, 1),
        '(' => g8(
            0b00100, 0b01000, 0b10000, 0b10000, 0b10000, 0b01000, 0b00100, 0, 3,
        ),
        ')' => g8(
            0b10000, 0b01000, 0b00100, 0b00100, 0b00100, 0b01000, 0b10000, 0, 3,
        ),
        '*' => g8(0, 0b10100, 0b01000, 0b11100, 0b01000, 0b10100, 0, 0, 3),
        '+' => g8(0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0, 0, 5),
        ',' => g8(0, 0, 0, 0, 0, 0b10000, 0b10000, 0b01000, 1),
        '-' => g8(0, 0, 0, 0b11111, 0, 0, 0, 0, 5),
        '.' => g8(0, 0, 0, 0, 0, 0, 0b10000, 0, 1),
        '/' => g8(
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000, 0, 5,
        ),
        '0' => g8(
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110, 0, 5,
        ),
        '1' => g8(
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0, 5,
        ),
        '2' => g8(
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111, 0, 5,
        ),
        '3' => g8(
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110, 0, 5,
        ),
        '4' => g8(
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010, 0, 5,
        ),
        '5' => g8(
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110, 0, 5,
        ),
        '6' => g8(
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110, 0, 5,
        ),
        '7' => g8(
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0, 5,
        ),
        '8' => g8(
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110, 0, 5,
        ),
        '9' => g8(
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110, 0, 5,
        ),
        ':' => g8(0, 0b10000, 0, 0, 0, 0b10000, 0, 0, 1),
        ';' => g8(0, 0b10000, 0, 0, 0, 0b10000, 0b10000, 0, 1),
        '<' => g8(
            0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010, 0, 4,
        ),
        '=' => g8(0, 0, 0b11111, 0, 0b11111, 0, 0, 0, 5),
        '>' => g8(
            0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000, 0, 4,
        ),
        '?' => g8(
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0, 0b00100, 0, 5,
        ),
        '@' => g8(
            0b01110, 0b10001, 0b10111, 0b10101, 0b10110, 0b10000, 0b01110, 0, 5,
        ),
        'A' => g8(
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0, 5,
        ),
        'B' => g8(
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110, 0, 5,
        ),
        'C' => g8(
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110, 0, 5,
        ),
        'D' => g8(
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100, 0, 5,
        ),
        'E' => g8(
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111, 0, 5,
        ),
        'F' => g8(
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0, 5,
        ),
        'G' => g8(
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110, 0, 5,
        ),
        'H' => g8(
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0, 5,
        ),
        'I' => g8(
            0b11100, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b11100, 0, 3,
        ),
        'J' => g8(
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100, 0, 5,
        ),
        'K' => g8(
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001, 0, 5,
        ),
        'L' => g8(
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111, 0, 5,
        ),
        'M' => g8(
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001, 0, 5,
        ),
        'N' => g8(
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001, 0, 5,
        ),
        'O' => g8(
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0, 5,
        ),
        'P' => g8(
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000, 0, 5,
        ),
        'Q' => g8(
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101, 0, 5,
        ),
        'R' => g8(
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001, 0, 5,
        ),
        'S' => g8(
            0b01110, 0b10001, 0b10000, 0b01110, 0b00001, 0b10001, 0b01110, 0, 5,
        ),
        'T' => g8(
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 5,
        ),
        'U' => g8(
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0, 5,
        ),
        'V' => g8(
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0, 5,
        ),
        'W' => g8(
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001, 0, 5,
        ),
        'X' => g8(
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001, 0, 5,
        ),
        'Y' => g8(
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100, 0, 5,
        ),
        'Z' => g8(
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111, 0, 5,
        ),
        '[' => g8(
            0b11100, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11100, 0, 3,
        ),
        '\\' => g8(
            0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001, 0, 5,
        ),
        ']' => g8(
            0b11100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11100, 0, 3,
        ),
        '^' => g8(0b00100, 0b01010, 0b10001, 0, 0, 0, 0, 0, 5),
        '_' => g8(0, 0, 0, 0, 0, 0, 0, 0b11111, 5),
        '`' => g8(0b10000, 0b01000, 0, 0, 0, 0, 0, 0, 2),
        'a' => g8(0, 0, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111, 0, 5),
        'b' => g8(
            0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110, 0, 5,
        ),
        'c' => g8(0, 0, 0b01110, 0b10001, 0b10000, 0b10001, 0b01110, 0, 5),
        'd' => g8(
            0b00001, 0b00001, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111, 0, 5,
        ),
        'e' => g8(0, 0, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110, 0, 5),
        'f' => g8(
            0b00110, 0b01001, 0b01000, 0b11110, 0b01000, 0b01000, 0b01000, 0, 4,
        ),
        'g' => g8(
            0, 0, 0b01111, 0b10001, 0b01111, 0b00001, 0b10001, 0b01110, 5,
        ),
        'h' => g8(
            0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0, 5,
        ),
        'i' => g8(
            0b10000, 0, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0, 1,
        ),
        'j' => g8(
            0b00010, 0, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100, 5,
        ),
        'k' => g8(
            0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0, 4,
        ),
        'l' => g8(
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01000, 0, 2,
        ),
        'm' => g8(0, 0, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001, 0, 5),
        'n' => g8(0, 0, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0, 5),
        'o' => g8(0, 0, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110, 0, 5),
        'p' => g8(
            0, 0, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000, 5,
        ),
        'q' => g8(
            0, 0, 0b01111, 0b10001, 0b01111, 0b00001, 0b00001, 0b00001, 5,
        ),
        'r' => g8(0, 0, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000, 0, 5),
        's' => g8(0, 0, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110, 0, 5),
        't' => g8(
            0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000, 0b00100, 0, 3,
        ),
        'u' => g8(0, 0, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101, 0, 5),
        'v' => g8(0, 0, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0, 5),
        'w' => g8(0, 0, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001, 0, 5),
        'x' => g8(0, 0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0, 5),
        'y' => g8(
            0, 0, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110, 5,
        ),
        'z' => g8(0, 0, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111, 0, 5),
        '{' => g8(
            0b00100, 0b01000, 0b01000, 0b10000, 0b01000, 0b01000, 0b00100, 0, 3,
        ),
        '|' => g8(
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0, 1,
        ),
        '}' => g8(
            0b10000, 0b01000, 0b01000, 0b00100, 0b01000, 0b01000, 0b10000, 0, 3,
        ),
        '~' => g8(0, 0b01001, 0b10110, 0, 0, 0, 0, 0, 5),
        '·' => g8(0, 0, 0, 0b10000, 0, 0, 0, 0, 1),
        _ => {
            let legacy = glyph_5x7(ch);
            g8(
                legacy[0], legacy[1], legacy[2], legacy[3], legacy[4], legacy[5], legacy[6], 0, 5,
            )
        }
    }
}

/// Measures the exact horizontal pixel width of `text` at pixel scale `scale`.
pub fn measure_text_px(scale: f32, text: &str) -> f32 {
    let mut w = 0.0f32;
    for ch in text.chars() {
        let (_, gw) = glyph_mc_8px(ch);
        w += (f32::from(gw) + 1.0) * scale;
    }
    w
}

/// Returns the Minecraft-style drop shadow color (`RGB / 4`, preserving alpha).
#[inline]
pub fn mc_shadow_color(color: [u8; 4]) -> [u8; 4] {
    [color[0] / 4, color[1] / 4, color[2] / 4, color[3]]
}

pub fn push_rect_px(
    out: &mut Vec<UiVertex>,
    screen_w: f32,
    screen_h: f32,
    rect_px: [f32; 4],
    color: [u8; 4],
) {
    let [x, y, w, h] = rect_px;
    let x0 = (x / screen_w) * 2.0 - 1.0;
    let x1 = ((x + w) / screen_w) * 2.0 - 1.0;
    let y0 = 1.0 - (y / screen_h) * 2.0;
    let y1 = 1.0 - ((y + h) / screen_h) * 2.0;

    let v0 = UiVertex {
        pos_ndc: [x0, y1],
        color,
    };
    let v1 = UiVertex {
        pos_ndc: [x1, y1],
        color,
    };
    let v2 = UiVertex {
        pos_ndc: [x1, y0],
        color,
    };
    let v3 = UiVertex {
        pos_ndc: [x0, y0],
        color,
    };
    out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

/// Draws a filled rectangle rotated around `(pivot_x, pivot_y)` by `angle_rad`.
pub fn push_rotated_rect_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    pivot: (f32, f32),
    local_rect: [f32; 4],
    angle_rad: f32,
    color: [u8; 4],
) {
    let (sw, sh) = screen;
    let (px, py) = pivot;
    let [lx, ly, w, h] = local_rect;
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let xf = |x: f32, y: f32| -> [f32; 2] {
        let sx = px + x * cos_a - y * sin_a;
        let sy = py + x * sin_a + y * cos_a;
        [(sx / sw) * 2.0 - 1.0, 1.0 - (sy / sh) * 2.0]
    };
    let p0 = xf(lx, ly + h);
    let p1 = xf(lx + w, ly + h);
    let p2 = xf(lx + w, ly);
    let p3 = xf(lx, ly);
    out.extend_from_slice(&[
        UiVertex { pos_ndc: p0, color },
        UiVertex { pos_ndc: p1, color },
        UiVertex { pos_ndc: p2, color },
        UiVertex { pos_ndc: p0, color },
        UiVertex { pos_ndc: p2, color },
        UiVertex { pos_ndc: p3, color },
    ]);
}

/// Renders crisp proportional Minecraft-style bitmap text at `(x, y)` with authentic `+1,+1` drop shadow.
pub fn push_text_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    origin_px: (f32, f32),
    scale: f32,
    text: &str,
    color: [u8; 4],
) {
    push_text_shadow_px(
        out,
        screen,
        origin_px,
        scale,
        text,
        color,
        mc_shadow_color(color),
    );
}

/// Renders crisp proportional Minecraft-style bitmap text with an explicit shadow color.
pub fn push_text_shadow_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    origin_px: (f32, f32),
    scale: f32,
    text: &str,
    color: [u8; 4],
    shadow: [u8; 4],
) {
    let (sw, sh) = screen;
    let (mut cx, cy) = origin_px;
    let draw_shadow = shadow[3] > 0;

    for ch in text.chars() {
        let (rows, gw) = glyph_mc_8px(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            let mut col = 0usize;
            while col < 8 {
                if ((bits >> (7 - col)) & 1) == 0 {
                    col += 1;
                    continue;
                }
                let mut run = 1usize;
                while col + run < 8 && ((bits >> (7 - (col + run))) & 1) != 0 {
                    run += 1;
                }
                let px = cx + (col as f32) * scale;
                let py = cy + (ry as f32) * scale;
                let pw = (run as f32) * scale;
                if draw_shadow {
                    push_rect_px(out, sw, sh, [px + scale, py + scale, pw, scale], shadow);
                }
                push_rect_px(out, sw, sh, [px, py, pw, scale], color);
                col += run;
            }
        }
        cx += (f32::from(gw) + 1.0) * scale;
    }
}

/// Renders horizontally centered text at `(center_x, y)` with authentic Minecraft drop shadow.
pub fn push_text_centered_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    center_x: f32,
    y: f32,
    scale: f32,
    text: &str,
    color: [u8; 4],
) {
    let tw = measure_text_px(scale, text);
    push_text_px(
        out,
        screen,
        ((center_x - tw * 0.5).floor(), y),
        scale,
        text,
        color,
    );
}

/// Renders right-aligned text ending at `right_x` with authentic Minecraft drop shadow.
pub fn push_text_right_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    right_x: f32,
    y: f32,
    scale: f32,
    text: &str,
    color: [u8; 4],
) {
    let tw = measure_text_px(scale, text);
    push_text_px(out, screen, ((right_x - tw).floor(), y), scale, text, color);
}

/// Renders centered rotated text (used for the classic tilted bouncing yellow Minecraft splash text).
pub fn push_text_rotated_centered_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    pivot: (f32, f32),
    scale: f32,
    angle_rad: f32,
    text: &str,
    color: [u8; 4],
) {
    let tw = measure_text_px(scale, text);
    let mut lx = -tw * 0.5;
    let ly = -4.0 * scale;
    let shadow = mc_shadow_color(color);

    for ch in text.chars() {
        let (rows, gw) = glyph_mc_8px(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            let mut col = 0usize;
            while col < 8 {
                if ((bits >> (7 - col)) & 1) == 0 {
                    col += 1;
                    continue;
                }
                let mut run = 1usize;
                while col + run < 8 && ((bits >> (7 - (col + run))) & 1) != 0 {
                    run += 1;
                }
                let px = lx + (col as f32) * scale;
                let py = ly + (ry as f32) * scale;
                let pw = (run as f32) * scale;
                push_rotated_rect_px(
                    out,
                    screen,
                    pivot,
                    [px + scale, py + scale, pw, scale],
                    angle_rad,
                    shadow,
                );
                push_rotated_rect_px(out, screen, pivot, [px, py, pw, scale], angle_rad, color);
                col += run;
            }
        }
        lx += (f32::from(gw) + 1.0) * scale;
    }
}

/// Draws a classic Minecraft beveled stone button at `rect` with pixel unit `u` (= GUI scale).
pub fn push_mc_button_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    u: f32,
    enabled: bool,
    hovered: bool,
    focused_accent: bool,
) {
    let (sw, sh) = screen;
    let [x, y, w, h] = rect;

    // Outer 1px border (pure white on hover just like modern MC 1.20+, black otherwise)
    let outer = if enabled && hovered {
        [255, 255, 255, 255]
    } else {
        [0, 0, 0, 255]
    };
    push_rect_px(out, sw, sh, [x, y, w, h], outer);

    let ix = x + u;
    let iy = y + u;
    let iw = (w - 2.0 * u).max(u);
    let ih = (h - 2.0 * u).max(u);

    if !enabled {
        push_rect_px(out, sw, sh, [ix, iy, iw, ih], [45, 45, 45, 255]);
        return;
    }

    // Classic stone-gray gradient body (slightly brighter cool slate when hovered/focused)
    let (top_hi, body_a, body_b, bot_sh) = if hovered {
        (
            [170, 178, 200, 255],
            [122, 130, 152, 255],
            [104, 112, 134, 255],
            [68, 72, 86, 255],
        )
    } else if focused_accent {
        (
            [178, 178, 178, 255],
            [126, 126, 126, 255],
            [110, 110, 110, 255],
            [76, 76, 76, 255],
        )
    } else {
        (
            [166, 166, 166, 255],
            [116, 116, 116, 255],
            [102, 102, 102, 255],
            [78, 78, 78, 255],
        )
    };

    let half_h = (ih * 0.5).floor();
    push_rect_px(out, sw, sh, [ix, iy, iw, half_h], body_a);
    push_rect_px(out, sw, sh, [ix, iy + half_h, iw, ih - half_h], body_b);

    // Subtle stone grain specks across the button face
    let step = (u * 4.0).max(4.0);
    let mut sx = ix + u;
    let mut col_i = 0u32;
    while sx + u * 2.0 < ix + iw - u {
        let hsh = col_i.wrapping_mul(2_654_435_761);
        let dy = ((hsh >> 24) % 4) as f32 * (ih * 0.22);
        let grain = if (hsh & 1) == 0 {
            [255, 255, 255, 14]
        } else {
            [0, 0, 0, 16]
        };
        push_rect_px(out, sw, sh, [sx, iy + u + dy, (u * 2.0).min(iw), u], grain);
        sx += step;
        col_i += 1;
    }

    // Crisp classic MC bevel: top + left light edge, bottom + right dark edge
    push_rect_px(out, sw, sh, [ix, iy, iw, u], top_hi);
    push_rect_px(out, sw, sh, [ix, iy, u, ih], top_hi);
    push_rect_px(out, sw, sh, [ix, iy + ih - u, iw, u], bot_sh);
    push_rect_px(out, sw, sh, [ix + iw - u, iy, u, ih], bot_sh);
    // Double-thick bottom bevel matching Minecraft's widget/button.png
    if ih >= 4.0 * u {
        push_rect_px(
            out,
            sw,
            sh,
            [ix + u, iy + ih - 2.0 * u, (iw - 2.0 * u).max(0.0), u],
            [
                bot_sh[0].saturating_add(12),
                bot_sh[1].saturating_add(12),
                bot_sh[2].saturating_add(12),
                255,
            ],
        );
    }
}

/// Draws a miniature `16x16`-style pixel-art grass block icon (used on world/server rows).
pub fn push_mc_grass_icon_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    size: f32,
) {
    let (sw, sh) = screen;
    let p = size / 8.0;
    push_rect_px(out, sw, sh, [x, y, size, size], [0, 0, 0, 255]);
    // Dirt base
    let dirt_a = [134, 96, 67, 255];
    let dirt_b = [108, 76, 51, 255];
    let dirt_c = [152, 110, 74, 255];
    let grass_a = [116, 180, 68, 255];
    let grass_b = [90, 152, 52, 255];
    let grass_c = [140, 204, 84, 255];
    let grass_depth = [2u32, 3, 2, 4, 3, 2, 3, 2];
    for gy in 0..8u32 {
        for gx in 0..8u32 {
            let hsh = gx.wrapping_mul(37).wrapping_add(gy.wrapping_mul(17));
            let col = if gy == 0 {
                if hsh % 3 == 0 { grass_c } else { grass_a }
            } else if gy < grass_depth[gx as usize] {
                if hsh % 2 == 0 { grass_a } else { grass_b }
            } else if hsh % 5 == 0 {
                dirt_c
            } else if hsh % 2 == 0 {
                dirt_a
            } else {
                dirt_b
            };
            push_rect_px(
                out,
                sw,
                sh,
                [x + gx as f32 * p, y + gy as f32 * p, p, p],
                col,
            );
        }
    }
    // Subtle dark inner border
    let brd = [0, 0, 0, 90];
    push_rect_px(out, sw, sh, [x, y + size - p * 0.5, size, p * 0.5], brd);
}

/// Draws the classic 5-bar Minecraft multiplayer server ping indicator.
pub fn push_mc_ping_bars_px(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    u: f32,
    latency_ms: Option<u64>,
) {
    let (sw, sh) = screen;
    let lit_bars = match latency_ms {
        None => 0usize,
        Some(ms) if ms < 100 => 5,
        Some(ms) if ms < 200 => 4,
        Some(ms) if ms < 350 => 3,
        Some(ms) if ms < 600 => 2,
        Some(_) => 1,
    };
    let lit_col = match lit_bars {
        5 | 4 => [0, 226, 40, 255],
        3 => [186, 226, 40, 255],
        2 => [244, 180, 40, 255],
        1 => [230, 62, 62, 255],
        _ => [92, 92, 92, 255],
    };
    for i in 0..5usize {
        let bh = ((i + 1) as f32) * 1.6 * u;
        let bx = x + (i as f32) * 2.0 * u;
        let by = y + 8.0 * u - bh;
        push_rect_px(
            out,
            sw,
            sh,
            [bx + u * 0.5, by + u * 0.5, u, bh],
            [0, 0, 0, 180],
        );
        let c = if i < lit_bars {
            lit_col
        } else {
            [82, 82, 82, 220]
        };
        push_rect_px(out, sw, sh, [bx, by, u, bh], c);
    }
    if latency_ms.is_none() {
        // Red X mark for offline/unpinged servers just like MC
        let rc = [196, 56, 56, 255];
        push_rect_px(out, sw, sh, [x + 2.0 * u, y + u, u, u], rc);
        push_rect_px(out, sw, sh, [x + 4.0 * u, y + 3.0 * u, u, u], rc);
        push_rect_px(out, sw, sh, [x + 6.0 * u, y + 5.0 * u, u, u], rc);
        push_rect_px(out, sw, sh, [x + 6.0 * u, y + u, u, u], rc);
        push_rect_px(out, sw, sh, [x + 2.0 * u, y + 5.0 * u, u, u], rc);
    }
}
