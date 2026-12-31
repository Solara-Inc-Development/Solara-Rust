//! Live PvP/HUD metric trackers: combo counter, CPS window, horizontal speed, reach, and clock.

use std::collections::VecDeque;

/// Confirmed consecutive hit counter; resets on taking damage or after [`Combo::EXPIRE`] seconds.
#[derive(Default)]
pub struct Combo {
    count: u32,
    pending: Option<(i32, f64)>,
    last_confirmed: f64,
}

impl Combo {
    pub const CONFIRM: f64 = 1.0;
    pub const EXPIRE: f64 = 3.0;

    pub fn attacked(&mut self, entity_id: i32, now: f64) {
        self.pending = Some((entity_id, now));
    }

    /// Processes a damage event; if `by_me` is `None`, matches only the most recent pending swing.
    pub fn hurt(&mut self, entity_id: i32, by_me: Option<bool>, now: f64) {
        let mine = match by_me {
            Some(flag) => flag,
            None => self
                .pending
                .is_some_and(|(target, at)| target == entity_id && now - at <= Self::CONFIRM),
        };
        if mine {
            self.pending = None;
            self.count = self.count(now) + 1;
            self.last_confirmed = now;
        }
    }

    pub fn broken(&mut self) {
        self.count = 0;
        self.pending = None;
    }

    pub fn count(&mut self, now: f64) -> u32 {
        if now - self.last_confirmed > Self::EXPIRE {
            self.count = 0;
        }
        self.count
    }
}

/// Bounded sliding 1-second click-rate tracker (capped at 64 entries).
#[derive(Default)]
pub struct Clicks {
    timestamps: VecDeque<f64>,
}

impl Clicks {
    const KEEP: usize = 64;

    pub fn press(&mut self, now: f64) {
        if self.timestamps.len() == Self::KEEP {
            self.timestamps.pop_front();
        }
        self.timestamps.push_back(now);
    }

    pub fn per_second(&mut self, now: f64) -> u32 {
        while self.timestamps.front().is_some_and(|&t| now - t >= 1.0) {
            self.timestamps.pop_front();
        }
        self.timestamps.len() as u32
    }
}

/// Horizontal movement speed sampler returning tenths of a block per second.
#[derive(Default)]
pub struct Speed {
    prev: Option<([f64; 2], f64)>,
    tenths: u32,
}

impl Speed {
    pub const SAMPLE: f64 = 0.25;

    pub fn sample(&mut self, x: f64, z: f64, now: f64) -> u32 {
        match self.prev {
            Some((_, at)) if now - at < Self::SAMPLE => {}
            Some(([px, pz], at)) => {
                let dist = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
                let bps = dist / (now - at);
                self.tenths = if bps > 200.0 {
                    0
                } else {
                    (bps * 10.0).round() as u32
                };
                self.prev = Some(([x, z], now));
            }
            None => self.prev = Some(([x, z], now)),
        }
        self.tenths
    }
}

/// Most recent attack hit distance, retained for [`Reach::SHOWN`] seconds.
#[derive(Default)]
pub struct Reach {
    last: Option<(f64, f64)>,
}

impl Reach {
    pub const SHOWN: f64 = 3.0;

    pub fn hit(&mut self, distance: f64, now: f64) {
        self.last = Some((distance, now));
    }

    pub fn hundredths(&self, now: f64) -> Option<u32> {
        let (dist, at) = self.last?;
        (now - at <= Self::SHOWN).then(|| (dist * 100.0).round() as u32)
    }
}

/// Formats fixed-point hundredths (`305` → `"3.05"`).
pub fn hundredths(value: u32) -> String {
    format!("{}.{:02}", value / 100, value % 100)
}

/// Formats fixed-point tenths (`56` → `"5.6"`).
pub fn tenths(value: u32) -> String {
    format!("{}.{}", value / 10, value % 10)
}

/// Formats 24-hour clock time (`(14, 5)` → `"14:05"`).
pub fn clock(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}
