//! Clean-room Vanilla MC `26.3` redstone automation blocks:
//! Pistons & Sticky Pistons (`12`-block push/pull solver with slime & honey stickiness),
//! Observers (`1`-redstone-tick pulse), Note Blocks (instrument & pitch), Jukeboxes,
//! Hoppers, Droppers, Dispensers, and Crafters.

use crate::generated_blocks::{
    default_state_by_name, is_air_state, state_property, with_state_property,
};
use crate::placement::{
    BlockEdit, Coord3, HorizDir, bare_block_name, is_door_name, is_replaceable_state,
};
use crate::redstone::{is_button, is_pressure_plate, is_redstone_wire, received_power};
use std::collections::{HashMap, HashSet, VecDeque};

pub const PISTON_PUSH_LIMIT: usize = 12;
pub const OBSERVER_PULSE_TICKS: u64 = 2;
pub const HOPPER_TRANSFER_COOLDOWN: u8 = 8;

/// 6-way block facing direction used by pistons, observers, dispensers, droppers, and hoppers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir6 {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Dir6 {
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    #[inline]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    #[inline]
    pub const fn offset(self) -> (i32, i32, i32) {
        match self {
            Self::Down => (0, -1, 0),
            Self::Up => (0, 1, 0),
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::East => (1, 0, 0),
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    #[inline]
    pub const fn from_packet_face(direction: i32) -> Option<Self> {
        match direction {
            0 => Some(Self::Down),
            1 => Some(Self::Up),
            2 => Some(Self::North),
            3 => Some(Self::South),
            4 => Some(Self::West),
            5 => Some(Self::East),
            _ => None,
        }
    }

    #[inline]
    pub fn from_player_look(player_facing: HorizDir, pitch_deg: f32) -> Self {
        if pitch_deg > 50.0 {
            Self::Down
        } else if pitch_deg < -50.0 {
            Self::Up
        } else {
            match player_facing {
                HorizDir::North => Self::North,
                HorizDir::South => Self::South,
                HorizDir::West => Self::West,
                HorizDir::East => Self::East,
            }
        }
    }

    #[inline]
    pub fn offset_pos(self, pos: Coord3) -> Coord3 {
        let (dx, dy, dz) = self.offset();
        (pos.0 + dx, pos.1 + dy, pos.2 + dz)
    }

    #[inline]
    pub fn offset_pos_by(self, pos: Coord3, dist: i32) -> Coord3 {
        let (dx, dy, dz) = self.offset();
        (pos.0 + dx * dist, pos.1 + dy * dist, pos.2 + dz * dist)
    }
}

#[inline]
pub fn is_piston(state_id: u32) -> bool {
    matches!(bare_block_name(state_id), "piston" | "sticky_piston")
}

#[inline]
pub fn is_sticky_piston(state_id: u32) -> bool {
    bare_block_name(state_id) == "sticky_piston"
}

#[inline]
pub fn is_piston_head(state_id: u32) -> bool {
    bare_block_name(state_id) == "piston_head"
}

#[inline]
pub fn is_slime_block(state_id: u32) -> bool {
    bare_block_name(state_id) == "slime_block"
}

#[inline]
pub fn is_honey_block(state_id: u32) -> bool {
    bare_block_name(state_id) == "honey_block"
}

#[inline]
pub fn is_sticky_block(state_id: u32) -> bool {
    is_slime_block(state_id) || is_honey_block(state_id)
}

#[inline]
pub fn is_hopper(state_id: u32) -> bool {
    bare_block_name(state_id) == "hopper"
}

#[inline]
pub fn is_dropper(state_id: u32) -> bool {
    bare_block_name(state_id) == "dropper"
}

#[inline]
pub fn is_dispenser(state_id: u32) -> bool {
    bare_block_name(state_id) == "dispenser"
}

#[inline]
pub fn is_crafter(state_id: u32) -> bool {
    bare_block_name(state_id) == "crafter"
}

#[inline]
pub fn is_observer(state_id: u32) -> bool {
    bare_block_name(state_id) == "observer"
}

#[inline]
pub fn is_note_block(state_id: u32) -> bool {
    bare_block_name(state_id) == "note_block"
}

#[inline]
pub fn is_jukebox(state_id: u32) -> bool {
    bare_block_name(state_id) == "jukebox"
}

/// Returns `true` if `state_id` cannot be pushed or pulled by a piston.
pub fn is_immovable_by_piston(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    if matches!(
        bare,
        "bedrock"
            | "obsidian"
            | "crying_obsidian"
            | "respawn_anchor"
            | "end_portal"
            | "end_portal_frame"
            | "end_gateway"
            | "nether_portal"
            | "beacon"
            | "ender_chest"
            | "enchanting_table"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "chest"
            | "trapped_chest"
            | "furnace"
            | "smoker"
            | "blast_furnace"
            | "brewing_stand"
            | "hopper"
            | "dropper"
            | "dispenser"
            | "crafter"
            | "jukebox"
            | "spawner"
            | "trial_spawner"
            | "vault"
            | "conduit"
            | "budding_amethyst"
            | "lodestone"
            | "barrel"
            | "lectern"
            | "campfire"
            | "soul_campfire"
            | "beehive"
            | "bee_nest"
            | "chiseled_bookshelf"
            | "decorated_pot"
            | "bell"
            | "daylight_detector"
            | "sculk_catalyst"
            | "sculk_shrieker"
            | "sculk_sensor"
            | "calibrated_sculk_sensor"
            | "structure_block"
            | "jigsaw"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "barrier"
            | "reinforced_deepslate"
            | "piston_head"
            | "moving_piston"
            | "dragon_egg"
            | "grindstone"
    ) || bare.ends_with("_shulker_box")
    {
        return true;
    }
    if is_piston(state_id) && state_property(state_id, "extended") == Some("true") {
        return true;
    }
    false
}

/// Returns `true` if a piston breaks/drops `state_id` instead of pushing it.
pub fn is_fragile_piston_destroy(state_id: u32) -> bool {
    if is_air_state(state_id) {
        return false;
    }
    let bare = bare_block_name(state_id);
    is_replaceable_state(state_id)
        || is_redstone_wire(state_id)
        || is_button(state_id)
        || is_pressure_plate(state_id)
        || is_door_name(bare)
        || bare.ends_with("_bed")
        || bare.ends_with("_trapdoor")
        || bare.ends_with("_fence_gate")
        || matches!(
            bare,
            "torch"
                | "wall_torch"
                | "soul_torch"
                | "soul_wall_torch"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "repeater"
                | "comparator"
                | "lever"
                | "ladder"
                | "lantern"
                | "soul_lantern"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "dandelion"
                | "poppy"
                | "rail"
                | "powered_rail"
                | "detector_rail"
                | "activator_rail"
        )
}

#[inline]
fn sticks_together(a: u32, b: u32) -> bool {
    if is_slime_block(a) && is_honey_block(b) {
        return false;
    }
    if is_honey_block(a) && is_slime_block(b) {
        return false;
    }
    is_sticky_block(a) || is_sticky_block(b)
}

/// Result of a valid piston extend/retract computation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PistonPlan {
    /// Block moves `(from, to, state_id)` ordered back-to-front so applying sequentially is safe.
    pub moved: Vec<(Coord3, Coord3, u32)>,
    /// Fragile blocks destroyed at `(pos, old_state_id)`.
    pub destroyed: Vec<(Coord3, u32)>,
    /// Piston base and head updates `(pos, new_state_id)`.
    pub piston_edits: Vec<BlockEdit>,
}

/// Checks whether a piston at `pos` facing `facing` receives power directly or via quasi-connectivity.
pub fn piston_should_extend(
    pos: Coord3,
    facing: Dir6,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> bool {
    // Check all faces EXCEPT the front push face
    for dir in Dir6::ALL {
        if dir == facing {
            continue;
        }
        let (dx, dy, dz) = dir.offset();
        let (Some(nx), Some(ny), Some(nz)) = (
            pos.0.checked_add(dx),
            pos.1.checked_add(dy),
            pos.2.checked_add(dz),
        ) else {
            continue;
        };
        let npos = (nx, ny, nz);
        let nst = get_block(npos.0, npos.1, npos.2);
        if crate::redstone::weak_power_emitted(
            npos,
            dir.opposite().offset(),
            false,
            get_block,
            comparator_power,
        ) > 0
        {
            return true;
        }
        if crate::redstone::is_conductive_block(nst)
            && crate::redstone::received_strong_power(npos, get_block, comparator_power) > 0
        {
            return true;
        }
    }
    // Quasi-connectivity: power at the block directly above the piston also energizes it
    if let Some(above_y) = pos.1.checked_add(1) {
        let above = (pos.0, above_y, pos.2);
        return received_power(above, false, get_block, comparator_power) > 0;
    }
    false
}

/// Solves a piston extend or retract operation honoring Vanilla's `12`-block limit,
/// slime/honey stickiness (never sticking to each other), immovable blocks, and fragile pops.
pub fn solve_piston_structure(
    piston_pos: Coord3,
    facing: Dir6,
    extending: bool,
    is_sticky: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<PistonPlan> {
    let piston_st = get_block(piston_pos.0, piston_pos.1, piston_pos.2);
    let air = default_state_by_name("air")?;

    if extending {
        let (hx, hy, hz) = facing.offset();
        let head_pos = (
            piston_pos.0.checked_add(hx)?,
            piston_pos.1.checked_add(hy)?,
            piston_pos.2.checked_add(hz)?,
        );
        if !(-64..320).contains(&head_pos.1) {
            return None;
        }
        let (moved_coords, destroyed) =
            collect_push_cluster(piston_pos, head_pos, facing, head_pos, get_block)?;

        let mut moved = Vec::with_capacity(moved_coords.len());
        for from in moved_coords {
            let st = get_block(from.0, from.1, from.2);
            moved.push((from, facing.offset_pos(from), st));
        }

        let new_base = with_state_property(piston_st, "extended", "true")?;
        let head_base = default_state_by_name("piston_head")?;
        let mut head_st = with_state_property(head_base, "facing", facing.as_str())?;
        head_st =
            with_state_property(head_st, "type", if is_sticky { "sticky" } else { "normal" })?;
        head_st = with_state_property(head_st, "short", "false")?;

        Some(PistonPlan {
            moved,
            destroyed,
            piston_edits: vec![(piston_pos, new_base), (head_pos, head_st)],
        })
    } else {
        let head_pos = facing.offset_pos(piston_pos);
        let new_base = with_state_property(piston_st, "extended", "false")?;
        let mut piston_edits = vec![(piston_pos, new_base)];
        if is_piston_head(get_block(head_pos.0, head_pos.1, head_pos.2)) {
            piston_edits.push((head_pos, air));
        }
        if !is_sticky {
            return Some(PistonPlan {
                moved: Vec::new(),
                destroyed: Vec::new(),
                piston_edits,
            });
        }
        let pull_start = facing.offset_pos_by(piston_pos, 2);
        let pull_st = get_block(pull_start.0, pull_start.1, pull_start.2);
        if is_air_state(pull_st)
            || is_immovable_by_piston(pull_st)
            || is_fragile_piston_destroy(pull_st)
        {
            return Some(PistonPlan {
                moved: Vec::new(),
                destroyed: Vec::new(),
                piston_edits,
            });
        }
        let pull_dir = facing.opposite();
        if let Some((moved_coords, destroyed)) =
            collect_push_cluster(piston_pos, pull_start, pull_dir, head_pos, get_block)
        {
            let mut moved = Vec::with_capacity(moved_coords.len());
            for from in moved_coords {
                let st = get_block(from.0, from.1, from.2);
                moved.push((from, pull_dir.offset_pos(from), st));
            }
            Some(PistonPlan {
                moved,
                destroyed,
                piston_edits,
            })
        } else {
            // Sticky retract still retracts head even if attached block cannot pull!
            Some(PistonPlan {
                moved: Vec::new(),
                destroyed: Vec::new(),
                piston_edits,
            })
        }
    }
}

type PushCluster = (Vec<Coord3>, Vec<(Coord3, u32)>);

/// Collects all movable block coordinates triggered by pushing `start` along `move_dir`.
/// Returns coordinates sorted farthest-first along `move_dir` for overwrite-free moves.
fn collect_push_cluster(
    piston_pos: Coord3,
    start: Coord3,
    move_dir: Dir6,
    head_pos: Coord3,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<PushCluster> {
    let start_st = get_block(start.0, start.1, start.2);
    if is_air_state(start_st) {
        return Some((Vec::new(), Vec::new()));
    }
    if is_fragile_piston_destroy(start_st) {
        return Some((Vec::new(), vec![(start, start_st)]));
    }
    if is_immovable_by_piston(start_st) {
        return None;
    }

    let mut to_move: HashSet<Coord3> = HashSet::new();
    let mut destroyed_map: HashMap<Coord3, u32> = HashMap::new();
    let mut queue: VecDeque<Coord3> = VecDeque::new();

    let push_node = |p: Coord3, to_move: &mut HashSet<Coord3>, queue: &mut VecDeque<Coord3>| {
        if to_move.len() > PISTON_PUSH_LIMIT {
            return false;
        }
        if to_move.insert(p) {
            queue.push_back(p);
        }
        to_move.len() <= PISTON_PUSH_LIMIT
    };

    if !push_node(start, &mut to_move, &mut queue) {
        return None;
    }

    while let Some(cur) = queue.pop_front() {
        let cur_st = get_block(cur.0, cur.1, cur.2);
        // Push target directly ahead of `cur`
        let (mdx, mdy, mdz) = move_dir.offset();
        let ahead = (
            cur.0.checked_add(mdx)?,
            cur.1.checked_add(mdy)?,
            cur.2.checked_add(mdz)?,
        );
        if ahead == piston_pos || !(-64..320).contains(&ahead.1) {
            return None;
        }
        let ahead_st = get_block(ahead.0, ahead.1, ahead.2);
        if !is_air_state(ahead_st) && ahead != head_pos {
            if is_fragile_piston_destroy(ahead_st) {
                destroyed_map.insert(ahead, ahead_st);
            } else if is_immovable_by_piston(ahead_st)
                || !push_node(ahead, &mut to_move, &mut queue)
            {
                return None;
            }
        } else if ahead == head_pos && !to_move.contains(&head_pos) {
            // Pulling a block directly back into the retracting piston_head position is allowed!
        }

        // Slime / honey lateral & rear stickiness
        if is_sticky_block(cur_st) {
            for sdir in Dir6::ALL {
                let (sdx, sdy, sdz) = sdir.offset();
                let (Some(ax), Some(ay), Some(az)) = (
                    cur.0.checked_add(sdx),
                    cur.1.checked_add(sdy),
                    cur.2.checked_add(sdz),
                ) else {
                    continue;
                };
                let adj = (ax, ay, az);
                if adj == piston_pos || adj == head_pos || to_move.contains(&adj) {
                    continue;
                }
                let adj_st = get_block(adj.0, adj.1, adj.2);
                if is_air_state(adj_st)
                    || is_fragile_piston_destroy(adj_st)
                    || is_immovable_by_piston(adj_st)
                {
                    continue;
                }
                if sticks_together(cur_st, adj_st) && !push_node(adj, &mut to_move, &mut queue) {
                    return None;
                }
            }
        }
    }

    if to_move.len() > PISTON_PUSH_LIMIT {
        return None;
    }

    let (dx, dy, dz) = move_dir.offset();
    let mut ordered: Vec<Coord3> = to_move.into_iter().collect();
    ordered.sort_by_key(|&(x, y, z)| {
        -(i64::from(x) * i64::from(dx)
            + i64::from(y) * i64::from(dy)
            + i64::from(z) * i64::from(dz))
    });
    let destroyed: Vec<(Coord3, u32)> = destroyed_map.into_iter().collect();
    Some((ordered, destroyed))
}

/// Vanilla Note Block pitch multiplier (`note = 0..=24` -> `0.5..=2.0`).
#[inline]
pub fn note_block_pitch(note: u8) -> f32 {
    let n = f32::from(note.min(24));
    2.0f32.powf((n - 12.0) / 12.0)
}

/// Maps the block directly beneath a `note_block` to its MC `26.3` instrument property name.
pub fn note_block_instrument_from_below(below_state_id: u32) -> &'static str {
    let bare = bare_block_name(below_state_id);
    if bare.contains("sand") || bare == "gravel" || bare.ends_with("_concrete_powder") {
        "snare"
    } else if bare == "glass"
        || bare.ends_with("_stained_glass")
        || bare == "sea_lantern"
        || bare == "beacon"
    {
        "hat"
    } else if bare.ends_with("_planks")
        || bare.ends_with("_log")
        || bare.ends_with("_wood")
        || bare.ends_with("_stem")
        || bare.ends_with("_hyphae")
        || bare == "crafting_table"
        || bare == "chest"
        || bare == "bookshelf"
        || bare == "note_block"
    {
        "bass"
    } else if bare == "gold_block" {
        "bell"
    } else if bare == "clay" || bare == "honeycomb_block" {
        "flute"
    } else if bare == "packed_ice" || bare == "blue_ice" {
        "chime"
    } else if bare.ends_with("_wool") {
        "guitar"
    } else if bare == "bone_block" {
        "xylophone"
    } else if bare == "iron_block" {
        "iron_xylophone"
    } else if bare == "soul_sand" || bare == "soul_soil" {
        "cow_bell"
    } else if bare == "pumpkin" {
        "didgeridoo"
    } else if bare == "emerald_block" {
        "bit"
    } else if bare == "hay_block" {
        "banjo"
    } else if bare == "glowstone" {
        "pling"
    } else if bare.contains("stone")
        || bare.contains("deepslate")
        || bare.contains("bricks")
        || bare == "obsidian"
        || bare == "netherrack"
        || bare == "bedrock"
        || bare == "furnace"
        || bare == "observer"
    {
        "basedrum"
    } else {
        "harp"
    }
}

/// Resolves placement for Phase 27 automation blocks (`piston`, `sticky_piston`, `observer`,
/// `dropper`, `dispenser`, `hopper`, `crafter`, `note_block`, `jukebox`).
pub fn resolve_automation_placement(
    bare_item: &str,
    target_pos: Coord3,
    face_direction: i32,
    player_facing: HorizDir,
    player_pitch_deg: f32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<Vec<BlockEdit>> {
    let existing = get_block(target_pos.0, target_pos.1, target_pos.2);
    if !is_replaceable_state(existing) {
        return None;
    }

    match bare_item {
        "piston" | "sticky_piston" | "dispenser" | "dropper" => {
            let base = default_state_by_name(bare_item)?;
            let dir = Dir6::from_player_look(player_facing, player_pitch_deg).opposite();
            let st = with_state_property(base, "facing", dir.as_str())?;
            Some(vec![(target_pos, st)])
        }
        "observer" => {
            let base = default_state_by_name("observer")?;
            let dir = Dir6::from_player_look(player_facing, player_pitch_deg);
            let st = with_state_property(base, "facing", dir.as_str())?;
            Some(vec![(target_pos, st)])
        }
        "hopper" => {
            let base = default_state_by_name("hopper")?;
            let clicked = Dir6::from_packet_face(face_direction).unwrap_or(Dir6::Up);
            let facing = match clicked.opposite() {
                Dir6::Up => Dir6::Down,
                d => d,
            };
            let st = with_state_property(base, "facing", facing.as_str())?;
            Some(vec![(target_pos, st)])
        }
        "crafter" => {
            let base = default_state_by_name("crafter")?;
            let orient = match Dir6::from_player_look(player_facing, player_pitch_deg).opposite() {
                Dir6::Up => format!("up_{}", player_facing.opposite().as_str()),
                Dir6::Down => format!("down_{}", player_facing.as_str()),
                d => format!("{}_up", d.as_str()),
            };
            let st = with_state_property(base, "orientation", &orient)?;
            Some(vec![(target_pos, st)])
        }
        "note_block" => {
            let base = default_state_by_name("note_block")?;
            let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);
            let inst = note_block_instrument_from_below(below);
            let st = with_state_property(base, "instrument", inst)?;
            Some(vec![(target_pos, st)])
        }
        "jukebox" => {
            let st = default_state_by_name("jukebox")?;
            Some(vec![(target_pos, st)])
        }
        _ => None,
    }
}

/// Parses the front output direction of a `crafter` from its `orientation` property.
pub fn crafter_front_dir(state_id: u32) -> Dir6 {
    let raw = state_property(state_id, "orientation").unwrap_or("north_up");
    let first = raw.split('_').next().unwrap_or("north");
    Dir6::parse(first).unwrap_or(Dir6::North)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn piston_pushes_up_to_12_and_blocks_on_13_or_obsidian() {
        let stone = default_state_by_name("stone").unwrap();
        let obsidian = default_state_by_name("obsidian").unwrap();
        let piston =
            with_state_property(default_state_by_name("piston").unwrap(), "facing", "east")
                .unwrap();

        let world = RefCell::new(HashMap::new());
        world.borrow_mut().insert((0, 1, 0), piston);
        for x in 1..=12 {
            world.borrow_mut().insert((x, 1, 0), stone);
        }
        let plan12 = solve_piston_structure((0, 1, 0), Dir6::East, true, false, &|x, y, z| {
            world.borrow().get(&(x, y, z)).copied().unwrap_or(0)
        });
        assert!(plan12.is_some());
        assert_eq!(plan12.unwrap().moved.len(), 12);

        // 13th stone exceeds Vanilla 12-block limit
        world.borrow_mut().insert((13, 1, 0), stone);
        let plan13 = solve_piston_structure((0, 1, 0), Dir6::East, true, false, &|x, y, z| {
            world.borrow().get(&(x, y, z)).copied().unwrap_or(0)
        });
        assert!(plan13.is_none());

        // Obsidian blocks even 1 stone
        let obs_world = HashMap::from([
            ((0, 1, 0), piston),
            ((1, 1, 0), stone),
            ((2, 1, 0), obsidian),
        ]);
        assert!(
            solve_piston_structure((0, 1, 0), Dir6::East, true, false, &|x, y, z| {
                obs_world.get(&(x, y, z)).copied().unwrap_or(0)
            })
            .is_none()
        );
    }

    #[test]
    fn slime_and_honey_stick_to_blocks_but_not_each_other() {
        let stone = default_state_by_name("stone").unwrap();
        let slime = default_state_by_name("slime_block").unwrap();
        let honey = default_state_by_name("honey_block").unwrap();
        let sp = with_state_property(
            default_state_by_name("sticky_piston").unwrap(),
            "facing",
            "east",
        )
        .unwrap();

        let world = HashMap::from([
            ((0, 1, 0), sp),
            ((1, 1, 0), slime),
            ((1, 2, 0), stone), // sticks to slime
            ((1, 1, 1), honey), // must NOT stick to slime
        ]);
        let plan = solve_piston_structure((0, 1, 0), Dir6::East, true, true, &|x, y, z| {
            world.get(&(x, y, z)).copied().unwrap_or(0)
        })
        .expect("valid slime push");
        let moved_from: HashSet<Coord3> = plan.moved.iter().map(|&(f, _, _)| f).collect();
        assert!(moved_from.contains(&(1, 1, 0)));
        assert!(moved_from.contains(&(1, 2, 0)));
        assert!(!moved_from.contains(&(1, 1, 1)));
    }

    #[test]
    fn note_block_pitch_and_instruments_match_vanilla() {
        assert!((note_block_pitch(0) - 0.5).abs() < 1e-4);
        assert!((note_block_pitch(12) - 1.0).abs() < 1e-4);
        assert!((note_block_pitch(24) - 2.0).abs() < 1e-4);
        assert_eq!(
            note_block_instrument_from_below(default_state_by_name("stone").unwrap()),
            "basedrum"
        );
        assert_eq!(
            note_block_instrument_from_below(default_state_by_name("sand").unwrap()),
            "snare"
        );
        assert_eq!(
            note_block_instrument_from_below(default_state_by_name("gold_block").unwrap()),
            "bell"
        );
        assert_eq!(
            note_block_instrument_from_below(default_state_by_name("emerald_block").unwrap()),
            "bit"
        );
        assert_eq!(
            note_block_instrument_from_below(default_state_by_name("grass_block").unwrap()),
            "harp"
        );
    }

    #[test]
    fn sticky_piston_retracts_attached_block() {
        let sp_ext = with_state_property(
            with_state_property(
                default_state_by_name("sticky_piston").unwrap(),
                "facing",
                "east",
            )
            .unwrap(),
            "extended",
            "true",
        )
        .unwrap();
        let head = with_state_property(
            with_state_property(
                default_state_by_name("piston_head").unwrap(),
                "facing",
                "east",
            )
            .unwrap(),
            "type",
            "sticky",
        )
        .unwrap();
        let stone = default_state_by_name("stone").unwrap();
        let world = HashMap::from([((0, 1, 0), sp_ext), ((1, 1, 0), head), ((2, 1, 0), stone)]);
        let plan = solve_piston_structure((0, 1, 0), Dir6::East, false, true, &|x, y, z| {
            world.get(&(x, y, z)).copied().unwrap_or(0)
        })
        .expect("retract plan");
        assert_eq!(plan.moved.len(), 1);
        assert_eq!(plan.moved[0].0, (2, 1, 0));
        assert_eq!(plan.moved[0].1, (1, 1, 0));
    }

    #[test]
    fn piston_respects_build_height_and_new_immovable_blocks() {
        let piston_up =
            with_state_property(default_state_by_name("piston").unwrap(), "facing", "up").unwrap();
        let top_world = HashMap::from([((0, 319, 0), piston_up)]);
        assert!(
            solve_piston_structure((0, 319, 0), Dir6::Up, true, false, &|x, y, z| {
                top_world.get(&(x, y, z)).copied().unwrap_or(0)
            })
            .is_none()
        );
        assert!(is_immovable_by_piston(
            default_state_by_name("vault").unwrap()
        ));
        assert!(is_immovable_by_piston(
            default_state_by_name("trial_spawner").unwrap()
        ));
        assert!(is_immovable_by_piston(
            default_state_by_name("barrel").unwrap()
        ));
    }
}
