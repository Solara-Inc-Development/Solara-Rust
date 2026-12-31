//! Keystrokes widget geometry, persistent HUD widget layout serialization, and edge snapping.

use std::fmt::Write as _;

/// Keystrokes widget key slots in draw order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Forward,
    Left,
    Back,
    Right,
    Attack,
    Use,
    Jump,
}

impl Key {
    pub const ALL: [Key; 7] = [
        Key::Forward,
        Key::Left,
        Key::Back,
        Key::Right,
        Key::Attack,
        Key::Use,
        Key::Jump,
    ];

    pub fn mapping(self) -> &'static str {
        match self {
            Key::Forward => "key.forward",
            Key::Left => "key.left",
            Key::Back => "key.back",
            Key::Right => "key.right",
            Key::Attack => "key.attack",
            Key::Use => "key.use",
            Key::Jump => "key.jump",
        }
    }
}

pub const KEY: f32 = 22.0;
pub const KEY_GAP: f32 = 2.0;
pub const SPACE: f32 = 12.0;

/// Returns `(x, y, width, height)` for a key slot inside the keystrokes widget.
pub fn key_rect(key: Key) -> (f32, f32, f32, f32) {
    let step = KEY + KEY_GAP;
    let total_w = 3.0 * KEY + 2.0 * KEY_GAP;
    let half_w = (total_w - KEY_GAP) * 0.5;
    match key {
        Key::Forward => (step, 0.0, KEY, KEY),
        Key::Left => (0.0, step, KEY, KEY),
        Key::Back => (step, step, KEY, KEY),
        Key::Right => (2.0 * step, step, KEY, KEY),
        Key::Attack => (0.0, 2.0 * step, half_w, KEY),
        Key::Use => (half_w + KEY_GAP, 2.0 * step, half_w, KEY),
        Key::Jump => (0.0, 3.0 * step, total_w, SPACE),
    }
}

/// Overall `(width, height)` of the keystrokes widget box.
pub fn keys_size() -> (f32, f32) {
    let (_, y, w, h) = key_rect(Key::Jump);
    (w, y + h)
}

/// Identifiers for all configurable HUD widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetId {
    Armour,
    Effects,
    Held,
    Ping,
    Coords,
    Server,
    Combo,
    Fps,
    Cps,
    Keys,
    Clock,
    Reach,
    Speed,
}

impl WidgetId {
    pub const ALL: [WidgetId; 13] = [
        WidgetId::Armour,
        WidgetId::Effects,
        WidgetId::Held,
        WidgetId::Ping,
        WidgetId::Coords,
        WidgetId::Server,
        WidgetId::Combo,
        WidgetId::Fps,
        WidgetId::Cps,
        WidgetId::Keys,
        WidgetId::Clock,
        WidgetId::Reach,
        WidgetId::Speed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            WidgetId::Armour => "armour",
            WidgetId::Effects => "effects",
            WidgetId::Held => "held",
            WidgetId::Ping => "ping",
            WidgetId::Coords => "coords",
            WidgetId::Server => "server",
            WidgetId::Combo => "combo",
            WidgetId::Fps => "fps",
            WidgetId::Cps => "cps",
            WidgetId::Keys => "keys",
            WidgetId::Clock => "clock",
            WidgetId::Reach => "reach",
            WidgetId::Speed => "speed",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Saved position (fractional screen slack or corner default) and scale percentage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: Option<(f32, f32)>,
    pub scale: u8,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            at: None,
            scale: 100,
        }
    }
}

pub const SCALES: (u8, u8) = (50, 200);

/// Position and scale table indexed by [`WidgetId`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout(pub [Place; 13]);

impl Layout {
    pub fn get(&self, id: WidgetId) -> Place {
        self.0[id.index()]
    }

    pub fn get_mut(&mut self, id: WidgetId) -> &mut Place {
        &mut self.0[id.index()]
    }

    /// Parses one `hudPlace` value (`id,x,y,scale` or `id,corner,,scale`), ignoring invalid entries.
    pub fn parse(&mut self, value: &str) {
        let mut fields = value.split(',');
        let Some(id) = fields
            .next()
            .and_then(|name| WidgetId::ALL.into_iter().find(|w| w.name() == name))
        else {
            return;
        };
        let (x_raw, y_raw, scale_raw) = (fields.next(), fields.next(), fields.next());
        let parse_frac = |opt: Option<&str>| {
            opt.and_then(|s| s.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, 1.0))
        };
        let place = self.get_mut(id);
        place.at = parse_frac(x_raw).zip(parse_frac(y_raw));
        if let Some(scale) = scale_raw.and_then(|s| s.parse::<u8>().ok()) {
            place.scale = scale.clamp(SCALES.0, SCALES.1);
        }
    }

    /// Writes `hudPlace:` lines only for widgets differing from their default corner/scale.
    pub fn serialize(&self, out: &mut String) {
        for id in WidgetId::ALL {
            let place = self.get(id);
            if place == Place::default() {
                continue;
            }
            let _ = match place.at {
                Some((x, y)) => {
                    writeln!(out, "hudPlace:{},{x:.4},{y:.4},{}", id.name(), place.scale)
                }
                None => writeln!(out, "hudPlace:{},corner,,{}", id.name(), place.scale),
            };
        }
    }
}

/// Converts normalized slack fractions into rounded screen coordinates.
pub fn from_fractions((fx, fy): (f32, f32), (w, h): (f32, f32), screen: (f32, f32)) -> (f32, f32) {
    (
        (fx * (screen.0 - w).max(0.0)).round(),
        (fy * (screen.1 - h).max(0.0)).round(),
    )
}

/// Converts screen coordinates into clamped normalized slack fractions.
pub fn to_fractions((x, y): (f32, f32), (w, h): (f32, f32), screen: (f32, f32)) -> (f32, f32) {
    let ratio = |coord: f32, slack: f32| {
        if slack > 0.0 {
            (coord / slack).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    (ratio(x, screen.0 - w), ratio(y, screen.1 - h))
}

/// Maximum snap distance in GUI pixels.
pub const SNAP: f32 = 4.0;

/// Snaps a 1D interval `[pos, pos + len]` to screen margins, center, or neighbor edges within [`SNAP`].
pub fn snap(pos: f32, len: f32, screen: f32, others: &[(f32, f32)]) -> (f32, Option<f32>) {
    let mut best: Option<(f32, f32, f32)> = None;
    let mut consider = |target: f32, guide: f32| {
        let dist = (target - pos).abs();
        if dist <= SNAP && best.is_none_or(|(prev, _, _)| dist < prev) {
            best = Some((dist, target, guide));
        }
    };

    consider(2.0, 0.0);
    consider(screen - 2.0 - len, screen);
    consider((screen - len) * 0.5, screen * 0.5);
    for &(other_pos, other_len) in others {
        consider(other_pos + other_len, other_pos + other_len);
        consider(other_pos - len, other_pos);
        consider(other_pos, other_pos);
        consider(other_pos + other_len - len, other_pos + other_len);
    }

    let max_pos = (screen - len).max(0.0);
    match best {
        Some((_, target, guide)) => (target.clamp(0.0, max_pos), Some(guide)),
        None => (pos.clamp(0.0, max_pos), None),
    }
}
