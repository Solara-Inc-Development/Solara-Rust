//! Clean-room Vanilla MC `26.3` redstone signal graph, dust propagation (`0..=15`),
//! torches (+ burnout), repeaters (delay `1..=4` + side-locking), comparators (compare/subtract
//! and container readout), levers, buttons, pressure plates, daylight detectors, target blocks,
//! redstone lamps, and redstone-driven doors/trapdoors/fence gates.

use crate::generated_blocks::{
    default_state_by_name, is_air_state, state_property, with_state_property,
};
use crate::placement::{
    BlockEdit, Coord3, HorizDir, bare_block_name, is_door_name, is_fence_gate_name,
    is_replaceable_state, is_sturdy_horizontal_face, is_sturdy_top_support, is_trapdoor_name,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub const TORCH_TICK_DELAY: u64 = 2;
pub const TORCH_BURNOUT_WINDOW: u64 = 60;
pub const TORCH_BURNOUT_MAX_TOGGLES: usize = 8;
pub const TORCH_BURNOUT_COOLDOWN: u64 = 160;
pub const COMPARATOR_TICK_DELAY: u64 = 2;
pub const LAMP_OFF_DELAY: u64 = 4;
pub const TARGET_ARROW_DELAY: u64 = 8;
pub const BUTTON_STONE_DELAY: u64 = 20;
pub const BUTTON_WOOD_DELAY: u64 = 30;
pub const PRESSURE_PLATE_DELAY: u64 = 20;
pub const MAX_WIRE_COMPONENT_NODES: usize = 4096;
pub const MAX_QUEUED_REDSTONE_TICKS: usize = 65_536;

/// Trait/closure alias for reading block state IDs from the world.
pub type BlockReader<'a> = dyn Fn(i32, i32, i32) -> u32 + 'a;

/// Optional external context used when evaluating redstone ticks (containers, entities, sky).
pub struct RedstoneQuery<'a> {
    pub get_block: &'a dyn Fn(i32, i32, i32) -> u32,
    pub container_power: &'a dyn Fn(Coord3) -> Option<u8>,
    pub entity_count_on: &'a dyn Fn(Coord3, bool) -> u32,
    pub day_time: i64,
    pub is_raining: bool,
    pub is_nether_or_end: bool,
    pub sky_light_at: &'a dyn Fn(Coord3) -> u8,
}

#[inline]
pub fn is_redstone_wire(state_id: u32) -> bool {
    bare_block_name(state_id) == "redstone_wire"
}

#[inline]
pub fn is_redstone_torch(state_id: u32) -> bool {
    matches!(
        bare_block_name(state_id),
        "redstone_torch" | "redstone_wall_torch"
    )
}

#[inline]
pub fn is_redstone_block(state_id: u32) -> bool {
    bare_block_name(state_id) == "redstone_block"
}

#[inline]
pub fn is_redstone_lamp(state_id: u32) -> bool {
    bare_block_name(state_id) == "redstone_lamp"
}

#[inline]
pub fn is_repeater(state_id: u32) -> bool {
    bare_block_name(state_id) == "repeater"
}

#[inline]
pub fn is_comparator(state_id: u32) -> bool {
    bare_block_name(state_id) == "comparator"
}

#[inline]
pub fn is_lever(state_id: u32) -> bool {
    bare_block_name(state_id) == "lever"
}

#[inline]
pub fn is_button(state_id: u32) -> bool {
    bare_block_name(state_id).ends_with("_button")
}

#[inline]
pub fn is_wooden_button(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    bare.ends_with("_button") && !matches!(bare, "stone_button" | "polished_blackstone_button")
}

#[inline]
pub fn is_pressure_plate(state_id: u32) -> bool {
    bare_block_name(state_id).ends_with("_pressure_plate")
}

#[inline]
pub fn is_weighted_pressure_plate(state_id: u32) -> bool {
    matches!(
        bare_block_name(state_id),
        "light_weighted_pressure_plate" | "heavy_weighted_pressure_plate"
    )
}

#[inline]
pub fn is_wooden_pressure_plate(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    bare.ends_with("_pressure_plate")
        && !matches!(
            bare,
            "stone_pressure_plate"
                | "polished_blackstone_pressure_plate"
                | "light_weighted_pressure_plate"
                | "heavy_weighted_pressure_plate"
        )
}

#[inline]
pub fn is_daylight_detector(state_id: u32) -> bool {
    bare_block_name(state_id) == "daylight_detector"
}

#[inline]
pub fn is_target_block(state_id: u32) -> bool {
    bare_block_name(state_id) == "target"
}

#[inline]
pub fn is_redstone_openable(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    is_door_name(bare) || is_trapdoor_name(bare) || is_fence_gate_name(bare)
}

#[inline]
pub fn is_redstone_component(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    matches!(
        bare,
        "redstone_wire"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "redstone_block"
            | "redstone_lamp"
            | "repeater"
            | "comparator"
            | "lever"
            | "daylight_detector"
            | "target"
            | "piston"
            | "sticky_piston"
            | "observer"
            | "hopper"
            | "dropper"
            | "dispenser"
            | "crafter"
            | "note_block"
            | "jukebox"
    ) || is_button(state_id)
        || is_pressure_plate(state_id)
        || is_redstone_openable(state_id)
}

/// Returns `true` if `state_id` is a full opaque conductive block that relays strong power as weak power.
pub fn is_conductive_block(state_id: u32) -> bool {
    if is_air_state(state_id) || is_replaceable_state(state_id) {
        return false;
    }
    let bare = bare_block_name(state_id);
    !(matches!(
        bare,
        "redstone_block"
            | "glass"
            | "tinted_glass"
            | "ice"
            | "packed_ice"
            | "blue_ice"
            | "slime_block"
            | "honey_block"
            | "observer"
            | "redstone_wire"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "repeater"
            | "comparator"
            | "lever"
            | "daylight_detector"
            | "torch"
            | "wall_torch"
            | "soul_torch"
            | "soul_wall_torch"
            | "lantern"
            | "soul_lantern"
            | "ladder"
            | "chest"
            | "trapped_chest"
            | "ender_chest"
            | "brewing_stand"
            | "enchanting_table"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "grindstone"
            | "beacon"
            | "water"
            | "lava"
            | "fire"
            | "soul_fire"
    ) || bare.ends_with("_stained_glass")
        || bare.ends_with("_leaves")
        || bare.ends_with("_glass_pane")
        || bare.ends_with("_bars")
        || bare.ends_with("_button")
        || bare.ends_with("_pressure_plate")
        || bare.ends_with("_bed")
        || bare.ends_with("_fence")
        || bare.ends_with("_fence_gate")
        || bare.ends_with("_wall")
        || bare.ends_with("_door")
        || bare.ends_with("_trapdoor")
        || bare.ends_with("_stairs")
        || bare.ends_with("_slab")
        || bare.ends_with("_rail")
        || bare == "rail"
        || bare.ends_with("_carpet")
        || bare.ends_with("_shulker_box"))
}

#[inline]
pub fn wire_power(state_id: u32) -> u8 {
    if !is_redstone_wire(state_id) {
        return 0;
    }
    state_property(state_id, "power")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0)
        .min(15)
}

#[inline]
pub fn set_wire_power(state_id: u32, power: u8) -> u32 {
    let p = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
    ][usize::from(power.min(15))];
    with_state_property(state_id, "power", p).unwrap_or(state_id)
}

#[inline]
pub fn block_power_prop(state_id: u32) -> u8 {
    state_property(state_id, "power")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0)
        .min(15)
}

#[inline]
pub fn set_block_power_prop(state_id: u32, power: u8) -> u32 {
    let p = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
    ][usize::from(power.min(15))];
    with_state_property(state_id, "power", p).unwrap_or(state_id)
}

#[inline]
pub fn is_powered_prop(state_id: u32) -> bool {
    state_property(state_id, "powered") == Some("true")
}

#[inline]
pub fn is_lit_prop(state_id: u32) -> bool {
    state_property(state_id, "lit") == Some("true")
}

#[inline]
pub fn is_diode_locked(state_id: u32) -> bool {
    state_property(state_id, "locked") == Some("true")
}

#[inline]
pub fn repeater_delay_gt(state_id: u32) -> u64 {
    let d = state_property(state_id, "delay")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1)
        .clamp(1, 4);
    d * 2
}

/// Returns the direction vector `(dx, dy, dz)` pointing from a `lever`/`*_button` into its support block.
pub fn attached_support_offset(state_id: u32) -> Option<(i32, i32, i32)> {
    let bare = bare_block_name(state_id);
    if bare == "redstone_torch" {
        return Some((0, -1, 0));
    }
    if bare == "redstone_wall_torch" {
        let dir = HorizDir::parse(state_property(state_id, "facing")?)?;
        return Some(dir.opposite().offset());
    }
    if is_lever(state_id) || is_button(state_id) {
        return match state_property(state_id, "face").unwrap_or("wall") {
            "floor" => Some((0, -1, 0)),
            "ceiling" => Some((0, 1, 0)),
            _ => {
                let dir = HorizDir::parse(state_property(state_id, "facing")?)?;
                Some(dir.opposite().offset())
            }
        };
    }
    if is_pressure_plate(state_id) {
        return Some((0, -1, 0));
    }
    None
}

/// Computes `(north, south, east, west)` visual connection properties for `redstone_wire` at `pos`.
pub fn compute_wire_connections(
    pos: Coord3,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> [&'static str; 4] {
    let above_pos = (pos.0, pos.1 + 1, pos.2);
    let above_conductive = is_conductive_block(get_block(above_pos.0, above_pos.1, above_pos.2));

    let dirs = [
        HorizDir::North,
        HorizDir::South,
        HorizDir::East,
        HorizDir::West,
    ];
    let mut conns = ["none"; 4];
    for (i, dir) in dirs.iter().enumerate() {
        let (dx, _, dz) = dir.offset();
        let nx = pos.0 + dx;
        let nz = pos.2 + dz;
        let side_st = get_block(nx, pos.1, nz);
        if connects_to_wire(side_st, *dir) {
            conns[i] = "side";
            continue;
        }
        if !above_conductive && is_redstone_wire(get_block(nx, pos.1 + 1, nz)) {
            conns[i] = "up";
            continue;
        }
        if !is_conductive_block(side_st) && is_redstone_wire(get_block(nx, pos.1 - 1, nz)) {
            conns[i] = "side";
        }
    }

    // Straight-line rule: when exactly one side connects, extend the opposite side as well.
    let active: Vec<usize> = conns
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| (c != "none").then_some(i))
        .collect();
    if active.len() == 1 {
        let opp = match active[0] {
            0 => 1, // N -> S
            1 => 0, // S -> N
            2 => 3, // E -> W
            _ => 2, // W -> E
        };
        conns[opp] = "side";
    }
    conns
}

/// Applies wire connection properties (`north`, `south`, `east`, `west`) onto a `redstone_wire` state.
pub fn apply_wire_connections(state_id: u32, conns: [&'static str; 4]) -> u32 {
    let mut s = state_id;
    for (prop, val) in [
        ("north", conns[0]),
        ("south", conns[1]),
        ("east", conns[2]),
        ("west", conns[3]),
    ] {
        s = with_state_property(s, prop, val).unwrap_or(s);
    }
    s
}

#[inline]
fn connects_to_wire(state_id: u32, dir_from_wire: HorizDir) -> bool {
    let bare = bare_block_name(state_id);
    if matches!(
        bare,
        "redstone_wire"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "redstone_block"
            | "lever"
            | "comparator"
            | "target"
            | "daylight_detector"
    ) || is_button(state_id)
        || is_pressure_plate(state_id)
    {
        return true;
    }
    if bare == "observer"
        && let Some(facing) = state_property(state_id, "facing").and_then(HorizDir::parse)
    {
        return facing.opposite() == dir_from_wire;
    }
    if bare == "repeater"
        && let Some(facing) = state_property(state_id, "facing").and_then(HorizDir::parse)
    {
        return facing == dir_from_wire || facing.opposite() == dir_from_wire;
    }
    false
}

/// Strong power emitted directly by block at `src` toward offset `out_dir = target - src`.
/// Conductive blocks return `0` here because they only relay strong power as weak power.
pub fn strong_power_emitted(
    src: Coord3,
    out_dir: (i32, i32, i32),
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let st = get_block(src.0, src.1, src.2);
    let bare = bare_block_name(st);
    match bare {
        "redstone_torch" | "redstone_wall_torch" => {
            if is_lit_prop(st) && out_dir == (0, 1, 0) {
                15
            } else {
                0
            }
        }
        "lever" => {
            if is_powered_prop(st) && attached_support_offset(st) == Some(out_dir) {
                15
            } else {
                0
            }
        }
        "observer" => {
            if is_powered_prop(st)
                && let Some(facing) =
                    state_property(st, "facing").and_then(crate::automation::Dir6::parse)
                && facing.opposite().offset() == out_dir
            {
                15
            } else {
                0
            }
        }
        "repeater" => {
            if is_powered_prop(st)
                && let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse)
                && facing.opposite().offset() == out_dir
            {
                15
            } else {
                0
            }
        }
        "comparator" => {
            if is_powered_prop(st)
                && let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse)
                && facing.opposite().offset() == out_dir
            {
                comparator_power.get(&src).copied().unwrap_or(15).min(15)
            } else {
                0
            }
        }
        _ if is_button(st) => {
            if is_powered_prop(st) && attached_support_offset(st) == Some(out_dir) {
                15
            } else {
                0
            }
        }
        _ if is_weighted_pressure_plate(st) => {
            if out_dir == (0, -1, 0) {
                block_power_prop(st)
            } else {
                0
            }
        }
        _ if is_pressure_plate(st) && is_powered_prop(st) && out_dir == (0, -1, 0) => 15,
        _ => 0,
    }
}

/// Direct (non-relayed) weak power emitted by `src` toward offset `out_dir = target - src`.
/// Note: `for_wire` excludes wire-to-wire coupling so wire BFS can handle decay accurately.
pub fn weak_power_emitted(
    src: Coord3,
    out_dir: (i32, i32, i32),
    for_wire: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let st = get_block(src.0, src.1, src.2);
    let bare = bare_block_name(st);
    match bare {
        "redstone_block" => 15,
        "redstone_torch" => {
            if is_lit_prop(st) && out_dir != (0, -1, 0) {
                15
            } else {
                0
            }
        }
        "redstone_wall_torch" => {
            if is_lit_prop(st) && attached_support_offset(st) != Some(out_dir) {
                15
            } else {
                0
            }
        }
        "lever" => {
            if is_powered_prop(st) {
                15
            } else {
                0
            }
        }
        "observer" => {
            if is_powered_prop(st)
                && let Some(facing) =
                    state_property(st, "facing").and_then(crate::automation::Dir6::parse)
                && facing.opposite().offset() == out_dir
            {
                15
            } else {
                0
            }
        }
        "repeater" => {
            if is_powered_prop(st)
                && let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse)
                && facing.opposite().offset() == out_dir
            {
                15
            } else {
                0
            }
        }
        "comparator" => {
            if is_powered_prop(st)
                && let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse)
                && facing.opposite().offset() == out_dir
            {
                comparator_power.get(&src).copied().unwrap_or(15).min(15)
            } else {
                0
            }
        }
        "daylight_detector" | "target" => block_power_prop(st),
        "redstone_wire" if !for_wire => {
            let p = wire_power(st);
            if p == 0 {
                return 0;
            }
            if out_dir == (0, -1, 0) {
                return p;
            }
            if out_dir.1 != 0 {
                return 0;
            }
            let prop = match out_dir {
                (0, 0, -1) => "north",
                (0, 0, 1) => "south",
                (1, 0, 0) => "east",
                (-1, 0, 0) => "west",
                _ => return 0,
            };
            let conns = compute_wire_connections(src, get_block);
            let idx = match prop {
                "north" => 0,
                "south" => 1,
                "east" => 2,
                _ => 3,
            };
            let all_none = conns.iter().all(|&c| c == "none");
            if all_none || conns[idx] != "none" {
                p
            } else {
                0
            }
        }
        _ if is_button(st) => {
            if is_powered_prop(st) {
                15
            } else {
                0
            }
        }
        _ if is_weighted_pressure_plate(st) => block_power_prop(st),
        _ if is_pressure_plate(st) && is_powered_prop(st) => 15,
        _ => 0,
    }
}

const CARDINAL_OFFSETS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

/// Maximum strong power entering `pos` from any directly adjacent strong source.
pub fn received_strong_power(
    pos: Coord3,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let mut best = 0u8;
    for (dx, dy, dz) in CARDINAL_OFFSETS {
        let (Some(sx), Some(sy), Some(sz)) = (
            pos.0.checked_add(dx),
            pos.1.checked_add(dy),
            pos.2.checked_add(dz),
        ) else {
            continue;
        };
        let src = (sx, sy, sz);
        let out_dir = (-dx, -dy, -dz);
        best = best.max(strong_power_emitted(
            src,
            out_dir,
            get_block,
            comparator_power,
        ));
        if best == 15 {
            break;
        }
    }
    best
}

/// Maximum total power (direct weak + relayed strong via conductive neighbors) entering `pos`.
pub fn received_power(
    pos: Coord3,
    for_wire: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let mut best = 0u8;
    for (dx, dy, dz) in CARDINAL_OFFSETS {
        let (Some(sx), Some(sy), Some(sz)) = (
            pos.0.checked_add(dx),
            pos.1.checked_add(dy),
            pos.2.checked_add(dz),
        ) else {
            continue;
        };
        let src = (sx, sy, sz);
        let out_dir = (-dx, -dy, -dz);
        best = best.max(weak_power_emitted(
            src,
            out_dir,
            for_wire,
            get_block,
            comparator_power,
        ));
        let src_st = get_block(src.0, src.1, src.2);
        if is_conductive_block(src_st) {
            best = best.max(received_strong_power(src, get_block, comparator_power));
        }
        if best == 15 {
            break;
        }
    }
    best
}

/// Power entering `pos` strictly from neighbor in direction `dir` (for repeaters & comparators).
pub fn received_power_from_dir(
    pos: Coord3,
    dir: HorizDir,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let (dx, dy, dz) = dir.offset();
    let src = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
    let out_dir = (-dx, -dy, -dz);
    let src_st = get_block(src.0, src.1, src.2);
    if is_redstone_wire(src_st) {
        return wire_power(src_st);
    }
    let mut p = weak_power_emitted(src, out_dir, false, get_block, comparator_power);
    if is_conductive_block(src_st) {
        p = p.max(received_strong_power(src, get_block, comparator_power));
    }
    p
}

/// Side-input signal used for repeater locking & comparator side comparison.
/// Accepts strictly diodes (`repeater`/`comparator`) for locking, or also dust/`redstone_block` for comparators.
fn side_input_power(
    pos: Coord3,
    side_dir: HorizDir,
    diodes_only: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> u8 {
    let (dx, dy, dz) = side_dir.offset();
    let src = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
    let src_st = get_block(src.0, src.1, src.2);
    let bare = bare_block_name(src_st);
    if bare == "repeater" || bare == "comparator" {
        return weak_power_emitted(src, (-dx, -dy, -dz), false, get_block, comparator_power);
    }
    if diodes_only {
        return 0;
    }
    if bare == "redstone_block" {
        return 15;
    }
    if bare == "redstone_wire" {
        return wire_power(src_st);
    }
    0
}

/// Computes Vanilla comparator fill level `0..=15` from normalized slot fullness.
/// `slots` yields `(count, max_stack_size)` for each slot in the container.
pub fn comparator_level_from_slots(slots: impl IntoIterator<Item = (u32, u32)>) -> u8 {
    let mut total_slots = 0u32;
    let mut non_empty = false;
    let mut fill_sum = 0.0f32;
    for (count, max_stack) in slots {
        total_slots += 1;
        if count > 0 && max_stack > 0 {
            non_empty = true;
            fill_sum += (count as f32 / max_stack as f32).min(1.0);
        }
    }
    if total_slots == 0 || !non_empty {
        return 0;
    }
    let avg = fill_sum / (total_slots as f32);
    ((avg * 14.0).floor() as u8 + 1).min(15)
}

/// Computes Daylight Detector output power (`0..=15`) for Overworld `day_time`.
pub fn compute_daylight_power(day_time: i64, sky_light: u8, raining: bool, inverted: bool) -> u8 {
    let time = day_time.rem_euclid(24000) as f64;
    // Solar elevation angle: 0.0 at sunrise (0), PI/2 at noon (6000), PI at sunset (12000)
    let day_phase = ((time + 1000.0) / 24000.0) * std::f64::consts::TAU;
    let sun_raw = day_phase.sin();
    let base_sky = if raining {
        (sky_light as f64) * 0.72
    } else {
        sky_light as f64
    };
    let factor = ((sun_raw + 0.1) / 1.1).clamp(0.0, 1.0);
    let raw_day = (base_sky * factor).round().clamp(0.0, 15.0) as u8;
    if inverted {
        15u8.saturating_sub(raw_day)
    } else {
        raw_day
    }
}

/// Returns neighboring wire coordinates directly connected to `pos` (including step-up and step-down).
pub fn neighbor_wire_positions(
    pos: Coord3,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Vec<Coord3> {
    let mut out = Vec::with_capacity(8);
    let above_blocked = is_conductive_block(get_block(pos.0, pos.1 + 1, pos.2));
    for dir in HorizDir::ALL {
        let (dx, _, dz) = dir.offset();
        let nx = pos.0 + dx;
        let nz = pos.2 + dz;
        let side_st = get_block(nx, pos.1, nz);
        if is_redstone_wire(side_st) {
            out.push((nx, pos.1, nz));
            continue;
        }
        if !above_blocked && is_redstone_wire(get_block(nx, pos.1 + 1, nz)) {
            out.push((nx, pos.1 + 1, nz));
        }
        if !is_conductive_block(side_st) && is_redstone_wire(get_block(nx, pos.1 - 1, nz)) {
            out.push((nx, pos.1 - 1, nz));
        }
    }
    out
}

/// Recomputes power & visual connections for the entire connected `redstone_wire` network
/// reachable from `seeds`. Returns changed `(pos, new_state_id)` pairs (capped at `4096` wires).
pub fn propagate_wire_network(
    seeds: &[Coord3],
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> Vec<BlockEdit> {
    let mut component: HashSet<Coord3> = HashSet::new();
    let mut bfs = VecDeque::new();
    for &seed in seeds {
        if is_redstone_wire(get_block(seed.0, seed.1, seed.2)) && component.insert(seed) {
            bfs.push_back(seed);
        }
    }
    while let Some(pos) = bfs.pop_front() {
        if component.len() >= MAX_WIRE_COMPONENT_NODES {
            break;
        }
        for n in neighbor_wire_positions(pos, get_block) {
            if component.len() < MAX_WIRE_COMPONENT_NODES && component.insert(n) {
                bfs.push_back(n);
            }
        }
    }
    if component.is_empty() {
        return Vec::new();
    }

    // Seed every wire with its non-wire external power (`0..=15`).
    let mut powers: HashMap<Coord3, u8> = HashMap::with_capacity(component.len());
    let mut relax = VecDeque::new();
    for &pos in &component {
        let ext = received_power(pos, true, get_block, comparator_power);
        powers.insert(pos, ext);
        if ext > 1 {
            relax.push_back(pos);
        }
    }

    // Relax wire-to-wire signal decay (`-1` per step).
    while let Some(pos) = relax.pop_front() {
        let cur = powers.get(&pos).copied().unwrap_or(0);
        if cur <= 1 {
            continue;
        }
        let next_p = cur - 1;
        for n in neighbor_wire_positions(pos, get_block) {
            if let Some(np) = powers.get_mut(&n)
                && next_p > *np
            {
                *np = next_p;
                relax.push_back(n);
            }
        }
    }

    let mut edits = Vec::new();
    for pos in component {
        let old_st = get_block(pos.0, pos.1, pos.2);
        let new_p = powers.get(&pos).copied().unwrap_or(0);
        let conns = compute_wire_connections(pos, get_block);
        let new_st = apply_wire_connections(set_wire_power(old_st, new_p), conns);
        if new_st != old_st {
            edits.push((pos, new_st));
        }
    }
    edits
}

/// Computes edits to set `open` and `powered` on a door (both halves), trapdoor, or fence gate.
pub fn compute_openable_edits(
    pos: Coord3,
    powered: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
    comparator_power: &HashMap<Coord3, u8>,
) -> Vec<BlockEdit> {
    let st = get_block(pos.0, pos.1, pos.2);
    let bare = bare_block_name(st);
    let open_str = if powered { "true" } else { "false" };
    if is_door_name(bare) {
        let half = state_property(st, "half").unwrap_or("lower");
        let (low_pos, high_pos) = if half == "upper" {
            ((pos.0, pos.1 - 1, pos.2), pos)
        } else {
            (pos, (pos.0, pos.1 + 1, pos.2))
        };
        let low_st = get_block(low_pos.0, low_pos.1, low_pos.2);
        let high_st = get_block(high_pos.0, high_pos.1, high_pos.2);
        // Door responds to power on EITHER half!
        let any_powered = received_power(low_pos, false, get_block, comparator_power) > 0
            || received_power(high_pos, false, get_block, comparator_power) > 0;
        let p_str = if any_powered { "true" } else { "false" };
        let mut edits = Vec::new();
        for (p, s) in [(low_pos, low_st), (high_pos, high_st)] {
            if bare_block_name(s) == bare {
                let mut ns = with_state_property(s, "powered", p_str).unwrap_or(s);
                if is_powered_prop(s) != any_powered {
                    ns = with_state_property(ns, "open", p_str).unwrap_or(ns);
                }
                if ns != s {
                    edits.push((p, ns));
                }
            }
        }
        return edits;
    }
    if is_trapdoor_name(bare) || is_fence_gate_name(bare) {
        let mut ns = with_state_property(st, "powered", open_str).unwrap_or(st);
        if is_powered_prop(st) != powered {
            ns = with_state_property(ns, "open", open_str).unwrap_or(ns);
        }
        if ns != st {
            return vec![(pos, ns)];
        }
    }
    Vec::new()
}

/// Result of toggling an interactive redstone component: `(block_edits, scheduled_ticks)`.
pub type ToggleOutcome = (Vec<BlockEdit>, Vec<(Coord3, u64)>);

/// Interactive right-click handler for redstone components (`lever`, `*_button`, `repeater`,
/// `comparator`, `daylight_detector`).
pub fn toggle_redstone_component(
    pos: Coord3,
    state_id: u32,
    q: &RedstoneQuery<'_>,
) -> Option<ToggleOutcome> {
    let bare = bare_block_name(state_id);
    if bare == "lever" {
        let next = if is_powered_prop(state_id) {
            "false"
        } else {
            "true"
        };
        let ns = with_state_property(state_id, "powered", next)?;
        return Some((vec![(pos, ns)], Vec::new()));
    }
    if is_button(state_id) {
        if is_powered_prop(state_id) {
            return Some((Vec::new(), Vec::new()));
        }
        let ns = with_state_property(state_id, "powered", "true")?;
        let delay = if is_wooden_button(state_id) {
            BUTTON_WOOD_DELAY
        } else {
            BUTTON_STONE_DELAY
        };
        return Some((vec![(pos, ns)], vec![(pos, delay)]));
    }
    if bare == "repeater" {
        let cur = state_property(state_id, "delay")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(1)
            .clamp(1, 4);
        let next = match cur {
            1 => "2",
            2 => "3",
            3 => "4",
            _ => "1",
        };
        let ns = with_state_property(state_id, "delay", next)?;
        return Some((vec![(pos, ns)], Vec::new()));
    }
    if bare == "comparator" {
        let cur = state_property(state_id, "mode").unwrap_or("compare");
        let next = if cur == "subtract" {
            "compare"
        } else {
            "subtract"
        };
        let ns = with_state_property(state_id, "mode", next)?;
        return Some((vec![(pos, ns)], vec![(pos, COMPARATOR_TICK_DELAY)]));
    }
    if bare == "daylight_detector" {
        let inv = state_property(state_id, "inverted") != Some("true");
        let mut ns = with_state_property(state_id, "inverted", if inv { "true" } else { "false" })?;
        if !q.is_nether_or_end {
            let p = compute_daylight_power(q.day_time, (q.sky_light_at)(pos), q.is_raining, inv);
            ns = set_block_power_prop(ns, p);
        }
        return Some((vec![(pos, ns)], Vec::new()));
    }
    None
}

/// Resolves placement of Phase 26 redstone items (`redstone`, `repeater`, `comparator`, `lever`,
/// `*_button`, `*_pressure_plate`, `daylight_detector`).
pub fn resolve_redstone_placement(
    bare_item: &str,
    target_pos: Coord3,
    face_direction: i32,
    player_facing: HorizDir,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<Vec<BlockEdit>> {
    let existing = get_block(target_pos.0, target_pos.1, target_pos.2);
    if !is_replaceable_state(existing) {
        return None;
    }
    let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);

    if bare_item == "redstone" {
        if !is_sturdy_top_support(below, false) {
            return None;
        }
        let base = default_state_by_name("redstone_wire")?;
        let conns = compute_wire_connections(target_pos, get_block);
        let st = apply_wire_connections(base, conns);
        return Some(vec![(target_pos, st)]);
    }

    if bare_item == "repeater" || bare_item == "comparator" {
        if !is_sturdy_top_support(below, false) {
            return None;
        }
        let base = default_state_by_name(bare_item)?;
        // Vanilla convention: facing points from output toward input (opposite player look dir).
        let st = with_state_property(base, "facing", player_facing.opposite().as_str())?;
        return Some(vec![(target_pos, st)]);
    }

    if bare_item == "lever" || bare_item.ends_with("_button") {
        let base = default_state_by_name(bare_item)?;
        let (face_str, facing_dir, check_off) = match face_direction {
            0 => ("ceiling", player_facing.opposite(), (0, 1, 0)),
            1 => ("floor", player_facing.opposite(), (0, -1, 0)),
            d => {
                let wall_dir = HorizDir::from_packet_face(d).unwrap_or(player_facing.opposite());
                ("wall", wall_dir, wall_dir.opposite().offset())
            }
        };
        let support = get_block(
            target_pos.0 + check_off.0,
            target_pos.1 + check_off.1,
            target_pos.2 + check_off.2,
        );
        if !is_sturdy_horizontal_face(support) {
            return None;
        }
        let mut st = with_state_property(base, "face", face_str)?;
        st = with_state_property(st, "facing", facing_dir.as_str())?;
        return Some(vec![(target_pos, st)]);
    }

    if bare_item.ends_with("_pressure_plate") || bare_item == "daylight_detector" {
        if !is_sturdy_top_support(below, bare_item.ends_with("_pressure_plate")) {
            return None;
        }
        let st = default_state_by_name(bare_item)?;
        return Some(vec![(target_pos, st)]);
    }

    None
}

/// Deduplicated priority queue for scheduled redstone ticks + torch burnout tracking + analog comparator memory.
#[derive(Debug, Default)]
pub struct RedstoneEngine {
    by_tick: BTreeMap<u64, Vec<Coord3>>,
    queued: HashSet<(u64, Coord3)>,
    torch_toggles: HashMap<Coord3, VecDeque<u64>>,
    pub comparator_power: HashMap<Coord3, u8>,
    pub active_pressure_plates: HashSet<Coord3>,
    pub active_daylight_detectors: HashSet<Coord3>,
}

impl RedstoneEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(&mut self, tick: u64, pos: Coord3) {
        if self.queued.len() >= MAX_QUEUED_REDSTONE_TICKS {
            return;
        }
        if self.queued.insert((tick, pos)) {
            self.by_tick.entry(tick).or_default().push(pos);
        }
    }

    pub fn pop_due(&mut self, now_tick: u64, max_items: usize) -> Vec<Coord3> {
        let mut out = Vec::new();
        while out.len() < max_items {
            let Some(&next_tick) = self.by_tick.keys().next() else {
                break;
            };
            if next_tick > now_tick {
                break;
            }
            if let Some(mut list) = self.by_tick.remove(&next_tick) {
                let remaining = max_items - out.len();
                if list.len() > remaining {
                    let tail = list.split_off(remaining);
                    for p in &list {
                        self.queued.remove(&(next_tick, *p));
                    }
                    out.extend(list);
                    self.by_tick.insert(next_tick, tail);
                } else {
                    for p in &list {
                        self.queued.remove(&(next_tick, *p));
                    }
                    out.extend(list);
                }
            }
        }
        out
    }

    pub fn register_if_tracked(&mut self, pos: Coord3, state_id: u32) {
        if is_pressure_plate(state_id) {
            self.active_pressure_plates.insert(pos);
        } else {
            self.active_pressure_plates.remove(&pos);
        }
        if is_daylight_detector(state_id) {
            self.active_daylight_detectors.insert(pos);
        } else {
            self.active_daylight_detectors.remove(&pos);
        }
        if !is_comparator(state_id) {
            self.comparator_power.remove(&pos);
        }
        if !is_redstone_torch(state_id) {
            self.torch_toggles.remove(&pos);
        }
    }

    /// Evaluates whether a torch toggle should trigger burnout (`>= 8` toggles within `60` gt).
    fn record_torch_toggle(&mut self, pos: Coord3, now_tick: u64) -> bool {
        let hist = self.torch_toggles.entry(pos).or_default();
        while let Some(&t) = hist.front() {
            if now_tick.saturating_sub(t) > TORCH_BURNOUT_WINDOW {
                hist.pop_front();
            } else {
                break;
            }
        }
        hist.push_back(now_tick);
        hist.len() >= TORCH_BURNOUT_MAX_TOGGLES
    }

    /// Schedules updates for `pos` and its 6 orthogonal neighbors (+ diagonals up/down for dust).
    pub fn schedule_around(
        &mut self,
        pos: Coord3,
        now_tick: u64,
        get_block: &dyn Fn(i32, i32, i32) -> u32,
    ) {
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                for dz in -1i32..=1 {
                    let dist = dx.abs() + dy.abs() + dz.abs();
                    if dist > 2 {
                        continue;
                    }
                    let (Some(px), Some(py), Some(pz)) = (
                        pos.0.checked_add(dx),
                        pos.1.checked_add(dy),
                        pos.2.checked_add(dz),
                    ) else {
                        continue;
                    };
                    let p = (px, py, pz);
                    let st = get_block(p.0, p.1, p.2);
                    if is_redstone_torch(st) {
                        self.schedule(now_tick.saturating_add(TORCH_TICK_DELAY), p);
                    } else if is_repeater(st) {
                        self.schedule(now_tick.saturating_add(repeater_delay_gt(st)), p);
                    } else if is_comparator(st) {
                        self.schedule(now_tick.saturating_add(COMPARATOR_TICK_DELAY), p);
                    } else if is_redstone_lamp(st) {
                        let wants = received_power(p, false, get_block, &self.comparator_power) > 0;
                        let delay = if wants { 0 } else { LAMP_OFF_DELAY };
                        self.schedule(now_tick.saturating_add(delay), p);
                    } else if is_redstone_openable(st)
                        || is_pressure_plate(st)
                        || is_daylight_detector(st)
                    {
                        self.register_if_tracked(p, st);
                        self.schedule(now_tick, p);
                    }
                }
            }
        }
    }

    /// Evaluates a single scheduled redstone component at `pos`, returning edits & torch burnout flag.
    pub fn step_component_at(
        &mut self,
        pos: Coord3,
        now_tick: u64,
        q: &RedstoneQuery<'_>,
    ) -> (Vec<BlockEdit>, bool) {
        let st = (q.get_block)(pos.0, pos.1, pos.2);
        let bare = bare_block_name(st);
        let mut edits = Vec::new();
        let mut burned_out = false;

        match bare {
            "redstone_torch" | "redstone_wall_torch" => {
                if let Some(off) = attached_support_offset(st) {
                    let (Some(sx), Some(sy), Some(sz)) = (
                        pos.0.checked_add(off.0),
                        pos.1.checked_add(off.1),
                        pos.2.checked_add(off.2),
                    ) else {
                        return (edits, burned_out);
                    };
                    let sup = (sx, sy, sz);
                    let powered =
                        received_power(sup, false, q.get_block, &self.comparator_power) > 0;
                    let is_lit = is_lit_prop(st);
                    let should_lit = !powered;
                    if should_lit != is_lit {
                        if should_lit && self.record_torch_toggle(pos, now_tick) {
                            burned_out = true;
                            self.schedule(now_tick.saturating_add(TORCH_BURNOUT_COOLDOWN), pos);
                        } else {
                            let _ = self.record_torch_toggle(pos, now_tick);
                            if let Some(ns) = with_state_property(
                                st,
                                "lit",
                                if should_lit { "true" } else { "false" },
                            ) {
                                edits.push((pos, ns));
                            }
                        }
                    }
                }
            }
            "repeater" => {
                if let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse) {
                    let left_p = side_input_power(
                        pos,
                        facing.rotate_ccw(),
                        true,
                        q.get_block,
                        &self.comparator_power,
                    );
                    let right_p = side_input_power(
                        pos,
                        facing.rotate_cw(),
                        true,
                        q.get_block,
                        &self.comparator_power,
                    );
                    let locked = left_p > 0 || right_p > 0;
                    let mut ns =
                        with_state_property(st, "locked", if locked { "true" } else { "false" })
                            .unwrap_or(st);
                    if !locked {
                        let inp = received_power_from_dir(
                            pos,
                            facing,
                            q.get_block,
                            &self.comparator_power,
                        );
                        let should_pow = inp > 0;
                        ns = with_state_property(
                            ns,
                            "powered",
                            if should_pow { "true" } else { "false" },
                        )
                        .unwrap_or(ns);
                    }
                    if ns != st {
                        edits.push((pos, ns));
                    }
                }
            }
            "comparator" => {
                if let Some(facing) = state_property(st, "facing").and_then(HorizDir::parse) {
                    let (dx, dy, dz) = facing.offset();
                    let rear_pos = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                    let rear_st = (q.get_block)(rear_pos.0, rear_pos.1, rear_pos.2);
                    let mut rear_p =
                        received_power_from_dir(pos, facing, q.get_block, &self.comparator_power);
                    if let Some(cp) = (q.container_power)(rear_pos) {
                        rear_p = rear_p.max(cp);
                    } else if is_conductive_block(rear_st)
                        && let Some(cp) =
                            (q.container_power)((rear_pos.0 + dx, rear_pos.1 + dy, rear_pos.2 + dz))
                    {
                        rear_p = rear_p.max(cp);
                    }
                    let left_p = side_input_power(
                        pos,
                        facing.rotate_ccw(),
                        false,
                        q.get_block,
                        &self.comparator_power,
                    );
                    let right_p = side_input_power(
                        pos,
                        facing.rotate_cw(),
                        false,
                        q.get_block,
                        &self.comparator_power,
                    );
                    let side_max = left_p.max(right_p);
                    let out_p = if state_property(st, "mode") == Some("subtract") {
                        rear_p.saturating_sub(side_max)
                    } else if rear_p >= side_max {
                        rear_p
                    } else {
                        0
                    };
                    let prev_out = self.comparator_power.get(&pos).copied().unwrap_or(0);
                    let should_pow = out_p > 0;
                    self.comparator_power.insert(pos, out_p);
                    if let Some(ns) = with_state_property(
                        st,
                        "powered",
                        if should_pow { "true" } else { "false" },
                    ) && (ns != st || prev_out != out_p)
                    {
                        edits.push((pos, ns));
                    }
                }
            }
            "redstone_lamp" => {
                let wants = received_power(pos, false, q.get_block, &self.comparator_power) > 0;
                if is_lit_prop(st) != wants
                    && let Some(ns) =
                        with_state_property(st, "lit", if wants { "true" } else { "false" })
                {
                    edits.push((pos, ns));
                }
            }
            "target" => {
                if block_power_prop(st) > 0 {
                    let ns = set_block_power_prop(st, 0);
                    if ns != st {
                        edits.push((pos, ns));
                    }
                }
            }
            "daylight_detector" => {
                if !q.is_nether_or_end {
                    let inv = state_property(st, "inverted") == Some("true");
                    let p = compute_daylight_power(
                        q.day_time,
                        (q.sky_light_at)(pos),
                        q.is_raining,
                        inv,
                    );
                    let ns = set_block_power_prop(st, p);
                    if ns != st {
                        edits.push((pos, ns));
                    }
                }
            }
            _ if is_button(st) => {
                if is_powered_prop(st)
                    && let Some(ns) = with_state_property(st, "powered", "false")
                {
                    edits.push((pos, ns));
                }
            }
            _ if is_pressure_plate(st) => {
                let count = (q.entity_count_on)(
                    pos,
                    is_wooden_pressure_plate(st) || is_weighted_pressure_plate(st),
                );
                if is_weighted_pressure_plate(st) {
                    let p = if bare == "light_weighted_pressure_plate" {
                        count.min(15) as u8
                    } else {
                        count.div_ceil(10).min(15) as u8
                    };
                    let ns = set_block_power_prop(st, p);
                    if ns != st {
                        edits.push((pos, ns));
                    }
                    if p > 0 {
                        self.schedule(now_tick + PRESSURE_PLATE_DELAY, pos);
                    }
                } else {
                    let should_pow = count > 0;
                    if is_powered_prop(st) != should_pow
                        && let Some(ns) = with_state_property(
                            st,
                            "powered",
                            if should_pow { "true" } else { "false" },
                        )
                    {
                        edits.push((pos, ns));
                    }
                    if should_pow {
                        self.schedule(now_tick + PRESSURE_PLATE_DELAY, pos);
                    }
                }
            }
            _ if is_redstone_openable(st) => {
                let pow = received_power(pos, false, q.get_block, &self.comparator_power) > 0;
                edits.extend(compute_openable_edits(
                    pos,
                    pow,
                    q.get_block,
                    &self.comparator_power,
                ));
            }
            _ => {}
        }

        (edits, burned_out)
    }
}

/// Computes target block signal strength (`1..=15`) from normalized hit distance `[0.0..=1.0]`
/// away from the face center (`0.0` = dead bullseye -> `15`).
#[inline]
pub fn target_power_from_distance(norm_dist: f32) -> u8 {
    if !norm_dist.is_finite() {
        return 1;
    }
    let d = norm_dist.clamp(0.0, 1.0);
    ((1.0 - d) * 15.0).round().clamp(1.0, 15.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated_blocks;
    use std::cell::RefCell;

    fn make_world() -> RefCell<HashMap<Coord3, u32>> {
        let mut m = HashMap::new();
        let stone = default_state_by_name("stone").unwrap();
        for x in -4..=20 {
            for z in -4..=4 {
                m.insert((x, 0, z), stone);
            }
        }
        RefCell::new(m)
    }

    #[test]
    fn wire_signal_decays_15_to_0_and_turns_off_cleanly() {
        let world = make_world();
        let rb = default_state_by_name("redstone_block").unwrap();
        let wire = default_state_by_name("redstone_wire").unwrap();
        world.borrow_mut().insert((0, 1, 0), rb);
        for x in 1..=17 {
            world.borrow_mut().insert((x, 1, 0), wire);
        }
        let cmp = HashMap::new();
        let edits = propagate_wire_network(
            &[(1, 1, 0)],
            &|x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0),
            &cmp,
        );
        for (p, s) in edits {
            world.borrow_mut().insert(p, s);
        }
        assert_eq!(wire_power(*world.borrow().get(&(1, 1, 0)).unwrap()), 15);
        assert_eq!(wire_power(*world.borrow().get(&(15, 1, 0)).unwrap()), 1);
        assert_eq!(wire_power(*world.borrow().get(&(16, 1, 0)).unwrap()), 0);
        assert_eq!(wire_power(*world.borrow().get(&(17, 1, 0)).unwrap()), 0);

        // Remove power source -> entire line resets to 0
        world.borrow_mut().remove(&(0, 1, 0));
        let edits2 = propagate_wire_network(
            &[(1, 1, 0)],
            &|x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0),
            &cmp,
        );
        for (p, s) in edits2 {
            world.borrow_mut().insert(p, s);
        }
        for x in 1..=17 {
            assert_eq!(wire_power(*world.borrow().get(&(x, 1, 0)).unwrap()), 0);
        }
    }

    #[test]
    fn repeater_delay_locking_and_lamp_control() {
        let world = make_world();
        let mut eng = RedstoneEngine::new();
        let rb = default_state_by_name("redstone_block").unwrap();
        let rep = with_state_property(default_state_by_name("repeater").unwrap(), "facing", "west")
            .unwrap();
        let lock_rep = with_state_property(
            default_state_by_name("repeater").unwrap(),
            "facing",
            "north",
        )
        .unwrap();
        let lock_rep_on = with_state_property(lock_rep, "powered", "true").unwrap();
        let lamp = default_state_by_name("redstone_lamp").unwrap();

        world.borrow_mut().insert((0, 1, 0), rb);
        world.borrow_mut().insert((1, 1, 0), rep);
        world.borrow_mut().insert((2, 1, 0), lamp);

        let reader = |x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0);
        let q = RedstoneQuery {
            get_block: &reader,
            container_power: &|_| None,
            entity_count_on: &|_, _| 0,
            day_time: 6000,
            is_raining: false,
            is_nether_or_end: false,
            sky_light_at: &|_| 15,
        };

        let (edits, _) = eng.step_component_at((1, 1, 0), 10, &q);
        assert_eq!(edits.len(), 1);
        assert!(is_powered_prop(edits[0].1));
        for (p, s) in edits {
            world.borrow_mut().insert(p, s);
        }

        // Now lamp should turn on!
        let (lamp_edits, _) = eng.step_component_at((2, 1, 0), 12, &q);
        assert_eq!(lamp_edits.len(), 1);
        assert!(is_lit_prop(lamp_edits[0].1));

        // Side-lock the repeater while powered, then remove input: repeater stays locked & powered!
        world.borrow_mut().insert((1, 1, -1), lock_rep_on);
        world.borrow_mut().remove(&(0, 1, 0));
        let (lock_edits, _) = eng.step_component_at((1, 1, 0), 14, &q);
        assert_eq!(lock_edits.len(), 1);
        assert!(is_diode_locked(lock_edits[0].1));
        assert!(is_powered_prop(lock_edits[0].1));
    }

    #[test]
    fn comparator_subtract_and_container_readout() {
        assert_eq!(comparator_level_from_slots([]), 0);
        assert_eq!(comparator_level_from_slots([(0, 64); 27]), 0);
        assert_eq!(comparator_level_from_slots([(1, 64)]), 1);
        assert_eq!(comparator_level_from_slots([(64, 64); 27]), 15);

        let world = make_world();
        let mut eng = RedstoneEngine::new();
        let chest = default_state_by_name("chest").unwrap();
        let comp = generated_blocks::parse_block_state_spec(
            "minecraft:comparator[facing=west,mode=subtract,powered=false]",
        )
        .unwrap();
        let side_wire = set_wire_power(default_state_by_name("redstone_wire").unwrap(), 4);
        world.borrow_mut().insert((0, 1, 0), chest);
        world.borrow_mut().insert((1, 1, 0), comp);
        world.borrow_mut().insert((1, 1, -1), side_wire);

        let reader = |x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0);
        let q = RedstoneQuery {
            get_block: &reader,
            container_power: &|p| (p == (0, 1, 0)).then_some(10),
            entity_count_on: &|_, _| 0,
            day_time: 6000,
            is_raining: false,
            is_nether_or_end: false,
            sky_light_at: &|_| 15,
        };
        let (edits, _) = eng.step_component_at((1, 1, 0), 2, &q);
        assert!(!edits.is_empty());
        assert_eq!(eng.comparator_power.get(&(1, 1, 0)).copied(), Some(6));
        assert!(is_powered_prop(edits[0].1));
    }

    #[test]
    fn torch_inverts_and_burns_out() {
        let world = make_world();
        let mut eng = RedstoneEngine::new();
        let torch = default_state_by_name("redstone_torch").unwrap();
        let rb = default_state_by_name("redstone_block").unwrap();
        world.borrow_mut().insert((0, 1, 0), torch);
        // Strongly power the stone block beneath the torch via a lever
        let lever_on = generated_blocks::parse_block_state_spec(
            "minecraft:lever[face=wall,facing=east,powered=true]",
        )
        .unwrap();
        world.borrow_mut().insert((1, 0, 0), lever_on);

        let reader = |x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0);
        let q = RedstoneQuery {
            get_block: &reader,
            container_power: &|_| None,
            entity_count_on: &|_, _| 0,
            day_time: 6000,
            is_raining: false,
            is_nether_or_end: false,
            sky_light_at: &|_| 15,
        };
        let (edits, burned) = eng.step_component_at((0, 1, 0), 2, &q);
        assert!(!burned);
        assert_eq!(edits.len(), 1);
        assert!(!is_lit_prop(edits[0].1));

        // Verify rapid toggles trigger burnout
        let _ = rb;
        let mut saw_burnout = false;
        for i in 0..TORCH_BURNOUT_MAX_TOGGLES {
            if eng.record_torch_toggle((5, 1, 5), 100 + i as u64 * 2) {
                saw_burnout = true;
            }
        }
        assert!(saw_burnout);
    }

    #[test]
    fn daylight_detector_normal_and_inverted_and_iron_door() {
        assert!(compute_daylight_power(6000, 15, false, false) >= 13);
        assert_eq!(compute_daylight_power(18000, 15, false, false), 0);
        assert_eq!(compute_daylight_power(18000, 15, false, true), 15);
        assert_eq!(target_power_from_distance(0.0), 15);
        assert_eq!(target_power_from_distance(1.0), 1);

        let world = make_world();
        let door_low = generated_blocks::parse_block_state_spec(
            "minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        )
        .unwrap();
        let door_high = generated_blocks::parse_block_state_spec(
            "minecraft:iron_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        )
        .unwrap();
        let rb = default_state_by_name("redstone_block").unwrap();
        world.borrow_mut().insert((2, 1, 0), door_low);
        world.borrow_mut().insert((2, 2, 0), door_high);
        world.borrow_mut().insert((3, 1, 0), rb);
        let cmp = HashMap::new();
        let edits = compute_openable_edits(
            (2, 1, 0),
            true,
            &|x, y, z| world.borrow().get(&(x, y, z)).copied().unwrap_or(0),
            &cmp,
        );
        assert_eq!(edits.len(), 2);
        assert_eq!(state_property(edits[0].1, "open"), Some("true"));
        assert_eq!(state_property(edits[1].1, "open"), Some("true"));
    }

    #[test]
    fn redstone_guards_nan_target_and_overflow_coords() {
        assert_eq!(target_power_from_distance(f32::NAN), 1);
        assert_eq!(target_power_from_distance(f32::INFINITY), 1);
        let cmp = HashMap::new();
        assert_eq!(
            received_power((i32::MAX, i32::MIN, i32::MAX), false, &|_, _, _| 0, &cmp),
            0
        );
        let mut eng = RedstoneEngine::new();
        eng.schedule_around((i32::MAX, i32::MAX, i32::MIN), u64::MAX - 1, &|_, _, _| 0);
    }
}
