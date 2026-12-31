//! Pure viewport tiling math for 1–16 splitscreen players sharing one or more windows.

use winit::dpi::PhysicalSize;

/// Maximum supported local players (P1 plus up to 15 additional players).
pub const MAX_PLAYERS: usize = 16;

/// Placed viewport: `(window_index, [x, y], physical_size)`.
pub type View = (usize, [u32; 2], PhysicalSize<u32>);

/// Balanced row/column counts for 5–16 players sharing one window.
const BAND_LAYOUTS: [&[u32]; MAX_PLAYERS - 4] = [
    &[3, 2],
    &[3, 3],
    &[3, 2, 2],
    &[3, 3, 2],
    &[3, 3, 3],
    &[4, 3, 3],
    &[4, 4, 3],
    &[4, 4, 4],
    &[4, 3, 3, 3],
    &[4, 4, 3, 3],
    &[4, 4, 4, 3],
    &[4, 4, 4, 4],
];

/// Normalizes a partial player ordering into a permutation of `0..count`, preserving valid unique
/// entries in `preferred` and appending any remaining players in ascending order.
pub fn ordered(preferred: &[usize], count: usize) -> Vec<usize> {
    let mut perm = Vec::with_capacity(count);
    for &idx in preferred {
        if idx < count && !perm.contains(&idx) {
            perm.push(idx);
        }
    }
    for idx in 0..count {
        if !perm.contains(&idx) {
            perm.push(idx);
        }
    }
    perm
}

/// Computes each player's viewport while honoring `order` within each shared window.
/// Returned views remain indexed by player number.
pub fn place_ordered(
    windows: &[usize],
    order: &[usize],
    sizes: &[PhysicalSize<u32>],
    two: u8,
    three: u8,
) -> Vec<View> {
    let perm = ordered(order, windows.len());
    let reordered: Vec<usize> = perm.iter().map(|&player| windows[player]).collect();
    let placed = place(&reordered, sizes, two, three);
    let mut result = placed.clone();
    for (slot, &player) in perm.iter().enumerate() {
        result[player] = placed[slot];
    }
    result
}

/// Computes viewports for `windows[player]` given physical window `sizes`.
///
/// - `two`: `0` = auto (side-by-side when `width >= height`), `1` = horizontal, `2` = vertical.
/// - `three`: `0` = wide top + 2 bottom, `1` = tall left + 2 right, `2` = 3 columns.
pub fn place(windows: &[usize], sizes: &[PhysicalSize<u32>], two: u8, three: u8) -> Vec<View> {
    windows
        .iter()
        .enumerate()
        .map(|(player, &win_idx)| {
            let group_size = windows.iter().filter(|&&w| w == win_idx).count();
            let slot = windows[..player].iter().filter(|&&w| w == win_idx).count() as u32;
            let size = sizes
                .get(win_idx)
                .copied()
                .unwrap_or(PhysicalSize::new(1, 1));
            let [x0, x1, y0, y1] =
                split_cell(group_size, slot, size.width, size.height, two, three);
            (
                win_idx,
                [x0, y0],
                PhysicalSize::new(x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1)),
            )
        })
        .collect()
}

fn frac(w: u32, h: u32, x0: u32, x1: u32, y0: u32, y1: u32, denom: u32) -> [u32; 4] {
    let scale = |dim: u32, num: u32| (u64::from(dim) * u64::from(num) / u64::from(denom)) as u32;
    [scale(w, x0), scale(w, x1), scale(h, y0), scale(h, y1)]
}

fn split_cell(group_size: usize, slot: u32, w: u32, h: u32, two: u8, three: u8) -> [u32; 4] {
    match group_size {
        0 | 1 => frac(w, h, 0, 1, 0, 1, 1),
        2 => {
            let horizontal = match two {
                1 => true,
                2 => false,
                _ => w >= h,
            };
            if horizontal {
                frac(w, h, slot, slot + 1, 0, 2, 2)
            } else {
                frac(w, h, 0, 2, slot, slot + 1, 2)
            }
        }
        3 => match (three, slot) {
            (2, s) => frac(w, h, s, s + 1, 0, 3, 3),
            (1, 0) => frac(w, h, 0, 1, 0, 2, 2),
            (1, s) => frac(w, h, 1, 2, s - 1, s, 2),
            (_, 0) => frac(w, h, 0, 2, 0, 1, 2),
            (_, s) => frac(w, h, s - 1, s, 1, 2, 2),
        },
        4 => frac(w, h, slot % 2, slot % 2 + 1, slot / 2, slot / 2 + 1, 2),
        n => split_banded(n, slot, w, h),
    }
}

fn split_banded(count: usize, slot: u32, w: u32, h: u32) -> [u32; 4] {
    let counts = BAND_LAYOUTS[count.clamp(5, MAX_PLAYERS) - 5];
    let num_bands = counts.len() as u32;
    let mut band = 0u32;
    let mut col = slot;
    while band + 1 < num_bands && col >= counts[band as usize] {
        col -= counts[band as usize];
        band += 1;
    }
    let band_len = counts[band as usize];
    let (primary, secondary) = if w >= h { (w, h) } else { (h, w) };
    let (p0, p1) = (primary * col / band_len, primary * (col + 1) / band_len);
    let (s0, s1) = (
        secondary * band / num_bands,
        secondary * (band + 1) / num_bands,
    );
    if w >= h {
        [p0, p1, s0, s1]
    } else {
        [s0, s1, p0, p1]
    }
}
