//! Widget lines, icons, caching container, durability formatting, and cardinal facing helpers.

use horizon_client_core::text::Text;

/// Inner box padding in GUI pixels.
pub const PAD: f32 = 2.0;

const TEXT_HEIGHT: f32 = 8.0;
const ICON_GAP: f32 = 2.0;

/// Icon rendered to the left of a widget line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Icon {
    None,
    /// Armor slot index (`0` helmet through `3` boots).
    Armour(u8),
    /// Inventory slot index drawn without item stack count.
    Slot(usize),
    /// Atlas sprite identifier (`18x18` GUI pixels).
    Sprite(String),
}

impl Icon {
    /// Square icon edge size in GUI pixels.
    pub fn size(&self) -> f32 {
        match self {
            Icon::None => 0.0,
            Icon::Armour(_) | Icon::Slot(_) => 16.0,
            Icon::Sprite(_) => 18.0,
        }
    }
}

/// One pre-measured row inside a HUD widget box.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub icon: Icon,
    pub text: Text,
    /// Optional secondary line (e.g., remaining potion duration).
    pub detail: Option<Text>,
    /// Maximum measured width of `text` and `detail` in GUI pixels.
    pub text_width: f32,
    pub colour: u32,
}

impl Line {
    pub fn new(icon: Icon, text: String, measure: &dyn Fn(&str) -> f32) -> Self {
        Self {
            icon,
            text_width: measure(&text),
            text: Text::literal(text),
            detail: None,
            colour: 0xFFFF_FFFF,
        }
    }

    pub fn with_detail(mut self, detail: String, measure: &dyn Fn(&str) -> f32) -> Self {
        self.text_width = self.text_width.max(measure(&detail));
        self.detail = Some(Text::literal(detail));
        self
    }

    pub fn height(&self) -> f32 {
        let text_h = if self.detail.is_some() {
            2.0 * TEXT_HEIGHT + 2.0
        } else {
            TEXT_HEIGHT
        };
        text_h.max(self.icon.size()) + 2.0
    }

    /// Horizontal text offset from the line's left edge given the shared icon column width.
    pub fn text_x(&self, icon_col: f32) -> f32 {
        if icon_col > 0.0 {
            icon_col + ICON_GAP
        } else {
            0.0
        }
    }
}

/// Keyed widget cache: rebuilds `lines` and `size` only when `next` differs from the last render key.
#[derive(Default)]
pub struct Widget<K> {
    shown: Option<K>,
    pub next: K,
    pub lines: Vec<Line>,
    pub size: (f32, f32),
}

impl<K: PartialEq + Default> Widget<K> {
    /// Rebuilds lines via `build` if `self.next` changed; returns `true` when rebuilt.
    pub fn refresh(&mut self, build: impl FnOnce(&K, &mut Vec<Line>)) -> bool {
        if self.shown.as_ref() == Some(&self.next) {
            return false;
        }
        self.lines.clear();
        build(&self.next, &mut self.lines);
        self.size = size(&self.lines);
        let next_key = std::mem::take(&mut self.next);
        self.next = self.shown.replace(next_key).unwrap_or_default();
        true
    }

    /// Clears cached state and lines when the widget is disabled.
    pub fn clear(&mut self) {
        self.shown = None;
        self.lines.clear();
        self.size = (0.0, 0.0);
    }
}

/// Width of the shared icon column across all lines.
pub fn icon_column(lines: &[Line]) -> f32 {
    lines
        .iter()
        .map(|line| line.icon.size())
        .fold(0.0, f32::max)
}

/// Bounding box size `(width, height)` including [`PAD`] on each side.
pub fn size(lines: &[Line]) -> (f32, f32) {
    if lines.is_empty() {
        return (0.0, 0.0);
    }
    let icons = icon_column(lines);
    let max_w = lines
        .iter()
        .map(|line| line.text_x(icons) + line.text_width)
        .fold(0.0, f32::max);
    let total_h: f32 = lines.iter().map(Line::height).sum();
    (max_w + 2.0 * PAD, total_h + 2.0 * PAD - 2.0)
}

/// Display format for remaining item durability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    Number,
    Percent,
}

/// Formats remaining uses for an item (`None` if `max == 0`).
pub fn durability(damage: u32, max: u32, mode: Durability) -> Option<String> {
    if max == 0 {
        return None;
    }
    let remaining = max.saturating_sub(damage);
    Some(match mode {
        Durability::Number => remaining.to_string(),
        Durability::Percent => {
            let num = u64::from(remaining);
            let den = u64::from(max);
            format!("{}%", (num * 100 + den / 2) / den)
        }
    })
}

/// ARGB color ramp matching vanilla item durability bar hue (green full → yellow → red empty).
pub fn durability_colour(damage: u32, max: u32) -> u32 {
    if max == 0 {
        return 0xFFFF_FFFF;
    }
    let ratio = max.saturating_sub(damage) as f32 / max as f32;
    let (r, g) = if ratio >= 0.5 {
        ((2.0 - 2.0 * ratio) * 255.0, 255.0)
    } else {
        (255.0, 2.0 * ratio * 255.0)
    };
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8)
}

/// Horizontal cardinal direction matching `Direction.fromYRot`.
pub fn facing(yaw: f32) -> &'static str {
    match (f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3 {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}
