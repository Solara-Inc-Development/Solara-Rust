//! Scoreboards, Teams, Bossbars, Tab List, Titles & World Border state for Solara-Server.

use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

const MAX_OBJECTIVES: usize = 256;
const MAX_SCORES_PER_OBJECTIVE: usize = 10_000;
const MAX_TEAMS: usize = 256;
const MAX_TEAM_MEMBERS: usize = 10_000;
const MAX_BOSSBARS: usize = 256;
const MAX_ID_BYTES: usize = 256;
const MAX_DISPLAY_TEXT_BYTES: usize = 4096;

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisplaySlot {
    List = 0,
    Sidebar = 1,
    BelowName = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreObjective {
    pub name: String,
    pub criterion: String,
    pub display_name: String,
    pub scores: BTreeMap<String, i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerTeam {
    pub name: String,
    pub display_name: String,
    pub prefix: String,
    pub suffix: String,
    pub color_rgba: [u8; 4],
    pub friendly_fire: bool,
    pub members: HashSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ScoreboardSystem {
    pub objectives: HashMap<String, ScoreObjective>,
    pub display_slots: HashMap<DisplaySlot, String>,
    pub teams: HashMap<String, PlayerTeam>,
}

impl ScoreboardSystem {
    pub fn add_objective(&mut self, name: &str, criterion: &str, display_name: &str) -> bool {
        if name.is_empty()
            || name.len() > MAX_ID_BYTES
            || self.objectives.len() >= MAX_OBJECTIVES
            || self.objectives.contains_key(name)
        {
            return false;
        }
        self.objectives.insert(
            name.to_string(),
            ScoreObjective {
                name: name.to_string(),
                criterion: truncate_utf8(criterion, MAX_ID_BYTES),
                display_name: truncate_utf8(display_name, MAX_DISPLAY_TEXT_BYTES),
                scores: BTreeMap::new(),
            },
        );
        true
    }

    pub fn remove_objective(&mut self, name: &str) -> bool {
        let removed = self.objectives.remove(name).is_some();
        if removed {
            self.display_slots.retain(|_, v| v != name);
        }
        removed
    }

    pub fn set_display(&mut self, slot: DisplaySlot, objective: Option<&str>) {
        match objective {
            Some(name) if self.objectives.contains_key(name) => {
                self.display_slots.insert(slot, name.to_string());
            }
            _ => {
                self.display_slots.remove(&slot);
            }
        }
    }

    pub fn set_score(&mut self, objective: &str, holder: &str, value: i32) -> bool {
        if holder.is_empty() || holder.len() > MAX_ID_BYTES {
            return false;
        }
        let Some(obj) = self.objectives.get_mut(objective) else {
            return false;
        };
        if !obj.scores.contains_key(holder) && obj.scores.len() >= MAX_SCORES_PER_OBJECTIVE {
            return false;
        }
        obj.scores.insert(holder.to_string(), value);
        true
    }

    pub fn add_score(&mut self, objective: &str, holder: &str, delta: i32) -> Option<i32> {
        if holder.is_empty() || holder.len() > MAX_ID_BYTES {
            return None;
        }
        let obj = self.objectives.get_mut(objective)?;
        if !obj.scores.contains_key(holder) && obj.scores.len() >= MAX_SCORES_PER_OBJECTIVE {
            return None;
        }
        let entry = obj.scores.entry(holder.to_string()).or_insert(0);
        *entry = entry.saturating_add(delta);
        Some(*entry)
    }

    pub fn sidebar_snapshot(&self) -> Option<(String, Vec<(String, i32)>)> {
        let obj_name = self.display_slots.get(&DisplaySlot::Sidebar)?;
        let obj = self.objectives.get(obj_name)?;
        let mut entries: Vec<(String, i32)> =
            obj.scores.iter().map(|(k, &v)| (k.clone(), v)).collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        entries.truncate(15);
        Some((obj.display_name.clone(), entries))
    }

    pub fn add_team(&mut self, name: &str, display_name: &str, color_rgba: [u8; 4]) -> bool {
        if name.is_empty()
            || name.len() > MAX_ID_BYTES
            || self.teams.len() >= MAX_TEAMS
            || self.teams.contains_key(name)
        {
            return false;
        }
        self.teams.insert(
            name.to_string(),
            PlayerTeam {
                name: name.to_string(),
                display_name: truncate_utf8(display_name, MAX_DISPLAY_TEXT_BYTES),
                prefix: String::new(),
                suffix: String::new(),
                color_rgba,
                friendly_fire: true,
                members: HashSet::new(),
            },
        );
        true
    }

    pub fn join_team(&mut self, team_name: &str, member: &str) -> bool {
        if member.is_empty() || member.len() > MAX_ID_BYTES {
            return false;
        }
        let Some(target) = self.teams.get(team_name) else {
            return false;
        };
        if target.members.contains(member) {
            return true;
        }
        if target.members.len() >= MAX_TEAM_MEMBERS {
            return false;
        }
        for t in self.teams.values_mut() {
            t.members.remove(member);
        }
        if let Some(t) = self.teams.get_mut(team_name) {
            t.members.insert(member.to_string());
        }
        true
    }

    pub fn team_of(&self, member: &str) -> Option<&PlayerTeam> {
        self.teams.values().find(|t| t.members.contains(member))
    }

    pub fn format_player_name(&self, name: &str) -> String {
        if let Some(t) = self.team_of(name) {
            format!("{}{name}{}", t.prefix, t.suffix)
        } else {
            name.to_string()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomBossBar {
    pub id: String,
    pub uuid: Uuid,
    pub title: String,
    pub value: i32,
    pub max_value: i32,
    pub color: u8,
    pub overlay: u8,
    pub visible: bool,
}

impl CustomBossBar {
    pub fn progress(&self) -> f32 {
        if self.max_value <= 0 {
            0.0
        } else {
            let ratio = f64::from(self.value.max(0)) / f64::from(self.max_value);
            if ratio.is_finite() {
                ratio.clamp(0.0, 1.0) as f32
            } else {
                0.0
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BossBarSystem {
    pub bars: HashMap<String, CustomBossBar>,
}

impl BossBarSystem {
    pub fn add(&mut self, id: &str, title: &str) -> bool {
        if id.is_empty()
            || id.len() > MAX_ID_BYTES
            || self.bars.len() >= MAX_BOSSBARS
            || self.bars.contains_key(id)
        {
            return false;
        }
        self.bars.insert(
            id.to_string(),
            CustomBossBar {
                id: id.to_string(),
                uuid: Uuid::new_v4(),
                title: truncate_utf8(title, MAX_DISPLAY_TEXT_BYTES),
                value: 100,
                max_value: 100,
                color: 0, // Pink
                overlay: 0,
                visible: true,
            },
        );
        true
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.bars.remove(id).is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabListState {
    pub header: String,
    pub footer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleState {
    pub title: String,
    pub subtitle: String,
    pub action_bar: String,
    pub fade_in: u32,
    pub stay: u32,
    pub fade_out: u32,
    pub ticks_remaining: u32,
    pub action_bar_ticks: u32,
}

impl Default for TitleState {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            action_bar: String::new(),
            fade_in: 10,
            stay: 70,
            fade_out: 20,
            ticks_remaining: 0,
            action_bar_ticks: 0,
        }
    }
}

impl TitleState {
    pub fn show_title(&mut self, title: &str) {
        self.title = truncate_utf8(title, MAX_DISPLAY_TEXT_BYTES);
        self.ticks_remaining = self
            .fade_in
            .saturating_add(self.stay)
            .saturating_add(self.fade_out);
    }

    pub fn show_subtitle(&mut self, subtitle: &str) {
        self.subtitle = truncate_utf8(subtitle, MAX_DISPLAY_TEXT_BYTES);
    }

    pub fn show_action_bar(&mut self, text: &str) {
        self.action_bar = truncate_utf8(text, MAX_DISPLAY_TEXT_BYTES);
        self.action_bar_ticks = 60;
    }

    pub fn clear(&mut self) {
        self.title.clear();
        self.subtitle.clear();
        self.action_bar.clear();
        self.ticks_remaining = 0;
        self.action_bar_ticks = 0;
    }

    pub fn tick(&mut self) {
        self.ticks_remaining = self.ticks_remaining.saturating_sub(1);
        self.action_bar_ticks = self.action_bar_ticks.saturating_sub(1);
        if self.ticks_remaining == 0 {
            self.title.clear();
            self.subtitle.clear();
        }
        if self.action_bar_ticks == 0 {
            self.action_bar.clear();
        }
    }
}

/// Official MC `26.3` World Border state with smooth linear size interpolation and warning distance.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldBorderState {
    pub center_x: f64,
    pub center_z: f64,
    pub diameter: f64,
    pub target_diameter: f64,
    pub lerp_ticks_remaining: u64,
    pub warning_distance: f64,
    pub warning_time_secs: u32,
    pub damage_buffer: f64,
    pub damage_per_block: f64,
}

impl Default for WorldBorderState {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_z: 0.0,
            diameter: 59_999_968.0,
            target_diameter: 59_999_968.0,
            lerp_ticks_remaining: 0,
            warning_distance: 5.0,
            warning_time_secs: 15,
            damage_buffer: 5.0,
            damage_per_block: 0.2,
        }
    }
}

impl WorldBorderState {
    pub fn set_size(&mut self, diameter: f64, lerp_ticks: u64) {
        if diameter.is_nan() {
            return;
        }
        let clamped = diameter.clamp(1.0, 59_999_968.0);
        if lerp_ticks == 0 {
            self.diameter = clamped;
            self.target_diameter = clamped;
            self.lerp_ticks_remaining = 0;
        } else {
            self.target_diameter = clamped;
            self.lerp_ticks_remaining = lerp_ticks;
        }
    }

    pub fn tick(&mut self) {
        if !self.diameter.is_finite() || !self.target_diameter.is_finite() {
            self.diameter = 59_999_968.0;
            self.target_diameter = 59_999_968.0;
            self.lerp_ticks_remaining = 0;
            return;
        }
        if self.lerp_ticks_remaining > 0 {
            let step = (self.target_diameter - self.diameter) / self.lerp_ticks_remaining as f64;
            if step.is_finite() {
                self.diameter = (self.diameter + step).clamp(1.0, 59_999_968.0);
            }
            self.lerp_ticks_remaining -= 1;
            if self.lerp_ticks_remaining == 0 {
                self.diameter = self.target_diameter;
            }
        }
    }

    pub fn distance_to_edge(&self, x: f64, z: f64) -> f64 {
        if !x.is_finite()
            || !z.is_finite()
            || !self.center_x.is_finite()
            || !self.center_z.is_finite()
            || !self.diameter.is_finite()
            || self.diameter < 0.0
        {
            return f64::NEG_INFINITY;
        }
        let half = self.diameter * 0.5;
        let dx = half - (x - self.center_x).abs();
        let dz = half - (z - self.center_z).abs();
        dx.min(dz)
    }

    pub fn is_inside(&self, x: f64, z: f64) -> bool {
        self.distance_to_edge(x, z) >= 0.0
    }

    pub fn outside_damage_per_sec(&self, x: f64, z: f64) -> f64 {
        if !x.is_finite()
            || !z.is_finite()
            || !self.damage_buffer.is_finite()
            || !self.damage_per_block.is_finite()
        {
            return 0.0;
        }
        let dist = self.distance_to_edge(x, z);
        let buf = self.damage_buffer.max(0.0);
        let dpb = self.damage_per_block.max(0.0);
        if dist < -buf {
            let dmg = (-dist - buf) * dpb;
            if dmg.is_finite() {
                dmg.clamp(0.0, 1_000_000_000.0)
            } else {
                1_000_000_000.0
            }
        } else {
            0.0
        }
    }
}
