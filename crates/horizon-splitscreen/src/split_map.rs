//! Projects a splitscreen [`Draft`] onto the Setup screen map and computes clickable tile regions.

use crate::split_layout::{Draft, Monitor, Placement};

/// Top inset (UI coordinates) below the Setup screen title.
pub const TOP: f32 = 30.0;
/// Bottom inset (UI coordinates) above the move row and footer buttons.
pub const BOTTOM: f32 = 80.0;

const SHELF_GAP: f64 = 16.0;
const ROW_GAIN: f64 = 1.05;
const MIN_TILE: [f32; 2] = [24.0, 14.0];

pub type Rect = [f32; 4];
pub type Map = (Vec<Rect>, Vec<(u8, Rect)>, Vec<(u8, Rect)>);

#[inline]
fn rects_overlap([ax, ay, aw, ah]: [f64; 4], [bx, by, bw, bh]: [f64; 4]) -> bool {
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

fn shelf_layout(
    sizes: &[[f64; 2]],
    rows: usize,
    origin: [f64; 2],
    occupied: &[[f64; 4]],
) -> Vec<[f64; 4]> {
    let per_row = sizes.len().div_ceil(rows).max(1);
    let mut y = origin[1];
    let mut placed = Vec::with_capacity(sizes.len());

    for row in sizes.chunks(per_row) {
        let mut x = origin[0];
        let mut next_y = y;
        for &[w, h] in row {
            let mut candidate = [x, y, w, h];
            while let Some(block) = occupied.iter().find(|occ| rects_overlap(candidate, **occ)) {
                candidate[0] = block[0] + block[2] + SHELF_GAP;
            }
            x = candidate[0] + w + SHELF_GAP;
            next_y = next_y.max(y + h + SHELF_GAP);
            placed.push(candidate);
        }
        y = next_y;
    }

    placed
}

fn union_bounds(rects: impl Iterator<Item = [f64; 4]>) -> [f64; 4] {
    let mut out = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for [x, y, w, h] in rects {
        out = [
            out[0].min(x),
            out[1].min(y),
            out[2].max(x + w),
            out[3].max(y + h),
        ];
    }
    out
}

fn map_viewport(width: f32, height: f32) -> [f64; 4] {
    [
        20.0,
        f64::from(TOP) + 4.0,
        f64::from(width) - 40.0,
        (f64::from(height - TOP - BOTTOM) - 18.0).max(10.0),
    ]
}

/// Projects monitors, windows, and player tiles into UI coordinates.
///
/// When `unplaced` is `true` (e.g., Wayland compositors that hide window positions), free windows
/// are arranged in shelves beside any monitor occupied by a fullscreen window.
pub fn project(
    draft: &Draft,
    monitors: &[Monitor],
    main: &str,
    unplaced: bool,
    width: f32,
    height: f32,
) -> Map {
    let monitor_rects: Vec<[f64; 4]> = monitors.iter().map(Monitor::desktop).collect();
    let window_rects = draft.rects(monitors, main);

    let mut desktop_windows: Vec<(u8, [f64; 4])> = draft
        .windows
        .iter()
        .zip(&window_rects)
        .filter_map(|(win, rect_opt)| {
            let ([x, y], [pw, ph]) = (*rect_opt)?;
            let (fx, fy) = (f64::from(x), f64::from(y));
            let px_scale = monitors
                .iter()
                .find(|m| {
                    let [mx, my, mw, mh] = m.desktop();
                    fx >= mx && fx < mx + mw && fy >= my && fy < my + mh
                })
                .or_else(|| monitors.iter().find(|m| m.name == main))
                .map_or(1.0, |m| m.desktop()[2] / f64::from(m.size[0].max(1)));
            Some((
                win.number,
                [fx, fy, f64::from(pw) * px_scale, f64::from(ph) * px_scale],
            ))
        })
        .collect();

    let filled_rects: Vec<[f64; 4]> = draft
        .windows
        .iter()
        .filter(|win| matches!(win.placement, Placement::Fill(_)))
        .filter_map(|win| desktop_windows.iter().find(|(n, _)| *n == win.number))
        .map(|&(_, rect)| rect)
        .collect();

    let shelf_origin = monitor_rects
        .iter()
        .find(|m| !filled_rects.iter().any(|f| rects_overlap(**m, *f)))
        .or_else(|| monitor_rects.first())
        .map_or([0.0; 2], |m| [m[0], m[1]]);

    let unplaced_indices: Vec<usize> = (0..desktop_windows.len())
        .filter(|&i| {
            let (number, rect) = desktop_windows[i];
            let placement = draft.windows.iter().find(|w| w.number == number);
            unplaced
                && match placement.map(|w| &w.placement) {
                    Some(Placement::Free(Some(_))) => true,
                    Some(Placement::Free(None)) => {
                        filled_rects.iter().any(|f| rects_overlap(rect, *f))
                    }
                    Some(Placement::Fill(_)) | None => false,
                }
        })
        .collect();

    let [left, top, avail_w, avail_h] = map_viewport(width, height);
    let fit_scale = |[x0, y0, x1, y1]: [f64; 4]| (avail_w / (x1 - x0)).min(avail_h / (y1 - y0));

    let unplaced_sizes: Vec<[f64; 2]> = unplaced_indices
        .iter()
        .map(|&i| [desktop_windows[i].1[2], desktop_windows[i].1[3]])
        .collect();
    let known_rects: Vec<[f64; 4]> = (0..desktop_windows.len())
        .filter(|i| !unplaced_indices.contains(i))
        .map(|i| desktop_windows[i].1)
        .collect();

    let mut best_shelf: Option<(f64, Vec<[f64; 4]>)> = None;
    for rows in 1..=unplaced_sizes.len() {
        let candidate = shelf_layout(&unplaced_sizes, rows, shelf_origin, &filled_rects);
        let scale = fit_scale(union_bounds(
            monitor_rects
                .iter()
                .chain(&known_rects)
                .chain(&candidate)
                .copied(),
        ));
        if best_shelf
            .as_ref()
            .is_none_or(|(best, _)| scale > best * ROW_GAIN)
        {
            best_shelf = Some((scale, candidate));
        }
    }

    if let Some((_, shelf)) = best_shelf {
        for (&idx, rect) in unplaced_indices.iter().zip(shelf) {
            desktop_windows[idx].1 = rect;
        }
    }

    let bounds = union_bounds(
        monitor_rects
            .iter()
            .copied()
            .chain(desktop_windows.iter().map(|(_, rect)| *rect)),
    );
    let [min_x, min_y, max_x, max_y] = bounds;
    if monitor_rects.is_empty() || max_x <= min_x || max_y <= min_y {
        return Default::default();
    }

    let scale = fit_scale(bounds);
    let ox = left + (avail_w - (max_x - min_x) * scale) * 0.5;
    let oy = top + (avail_h - (max_y - min_y) * scale) * 0.5;
    let to_ui = |[x, y, dw, dh]: [f64; 4]| {
        [
            (ox + (x - min_x) * scale) as f32,
            (oy + (y - min_y) * scale) as f32,
            (dw * scale) as f32,
            (dh * scale) as f32,
        ]
    };

    let ui_monitors = monitor_rects.iter().copied().map(to_ui).collect();
    let ui_windows: Vec<(u8, Rect)> = desktop_windows
        .iter()
        .map(|&(number, rect)| (number, to_ui(rect)))
        .collect();
    let ui_tiles = draft
        .preview(monitors, main)
        .iter()
        .map(|&(win_idx, [vx, vy], view_size)| {
            let number = draft.windows.get(win_idx).map_or(1, |w| w.number);
            let Some(&(_, [wx, wy, ww, wh])) = ui_windows.iter().find(|(n, _)| *n == number) else {
                return (number, [0.0; 4]);
            };
            let [pw, ph] = window_rects[win_idx]
                .map_or([1, 1], |r| r.1)
                .map(|v| v.max(1) as f32);
            (
                number,
                [
                    wx + vx as f32 / pw * ww,
                    wy + vy as f32 / ph * wh,
                    view_size.width as f32 / pw * ww,
                    view_size.height as f32 / ph * wh,
                ],
            )
        })
        .collect();

    (ui_monitors, ui_windows, ui_tiles)
}

/// Returns the largest axis-aligned sub-rectangle of `rect` not covered by any rectangle in `covers`.
pub fn uncovered(mut rect: Rect, covers: impl Iterator<Item = Rect>) -> Rect {
    for [cx, cy, cw, ch] in covers {
        let [x, y, w, h] = rect;
        if cx >= x + w || cx + cw <= x || cy >= y + h || cy + ch <= y {
            continue;
        }
        let candidates = [
            [x, y, cx - x, h],
            [cx + cw, y, x + w - (cx + cw), h],
            [x, y, w, cy - y],
            [x, cy + ch, w, y + h - (cy + ch)],
        ];
        rect = candidates
            .into_iter()
            .map(|[sx, sy, sw, sh]| [sx, sy, sw.max(0.0), sh.max(0.0)])
            .max_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])))
            .unwrap_or([x, y, 0.0, 0.0]);
    }
    rect
}

fn min_clickable([_, _, w, h]: Rect) -> [f32; 2] {
    [w.min(MIN_TILE[0]), h.min(MIN_TILE[1])]
}

fn is_sliver(shown: Rect, full: Rect) -> bool {
    let [mw, mh] = min_clickable(full);
    shown != full && (shown[2] < mw || shown[3] < mh)
}

fn reserve_handle(tile: Rect, exposed: Rect, taken: &[Rect], viewport: Rect) -> Rect {
    let [mw, mh] = min_clickable(tile);
    let clamp_inside = |[x, y, rw, rh]: Rect, [px, py]: [f32; 2]| {
        let max_x = x.max(x + rw - mw);
        let max_y = y.max(y + rh - mh);
        [px.clamp(x, max_x), py.clamp(y, max_y), mw, mh]
    };
    let grid = |[x, y, rw, rh]: Rect| {
        let cols = (rw / mw).ceil() as usize;
        let rows = (rh / mh).ceil() as usize;
        (0..rows).flat_map(move |r| (0..cols).map(move |c| [x + c as f32 * mw, y + r as f32 * mh]))
    };
    let is_clear = |cand: &Rect| {
        taken
            .iter()
            .all(|t| uncovered(*cand, [*t].into_iter()) == *cand)
    };
    let anchor = clamp_inside(tile, [exposed[0], exposed[1]]);
    let dist_sq = |[x, y, ..]: Rect| (x - anchor[0]).powi(2) + (y - anchor[1]).powi(2);
    let nearest_in = |region: Rect| {
        grid(region)
            .map(|pt| clamp_inside(region, pt))
            .filter(is_clear)
            .min_by(|a, b| dist_sq(*a).total_cmp(&dist_sq(*b)))
    };

    Some(anchor)
        .filter(is_clear)
        .or_else(|| nearest_in(tile))
        .or_else(|| nearest_in(viewport))
        .unwrap_or(anchor)
}

/// Computes non-overlapping clickable rectangles for every tile and flags tiles raised above covers.
pub fn visible(
    windows: &[(u8, Rect)],
    tiles: &[(u8, Rect)],
    width: f32,
    height: f32,
) -> Vec<(Rect, bool)> {
    let viewport = map_viewport(width, height).map(|v| v as f32);
    let base_exposed: Vec<Rect> = tiles
        .iter()
        .map(|&(number, tile)| {
            let pos = windows.iter().position(|(n, _)| *n == number);
            let occluders = pos.map_or(&[][..], |idx| &windows[idx + 1..]);
            uncovered(tile, occluders.iter().map(|(_, r)| *r))
        })
        .collect();

    let mut elevated: Vec<Option<Rect>> = vec![None; tiles.len()];
    loop {
        let taken: Vec<Rect> = elevated.iter().flatten().copied().collect();
        let current = |i: usize| uncovered(base_exposed[i], taken.iter().copied());
        let Some(next_idx) =
            (0..tiles.len()).find(|&i| elevated[i].is_none() && is_sliver(current(i), tiles[i].1))
        else {
            return (0..tiles.len())
                .map(|i| elevated[i].map_or_else(|| (current(i), false), |r| (r, true)))
                .collect();
        };
        elevated[next_idx] = Some(reserve_handle(
            tiles[next_idx].1,
            base_exposed[next_idx],
            &taken,
            viewport,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::split_layout::{Spot, Window};

    fn hovered(cursor: (f32, f32), x: f32, y: f32, w: f32, h: f32) -> bool {
        cursor.0 >= x && cursor.0 < x + w && cursor.1 >= y && cursor.1 < y + h
    }

    fn monitor(name: &str, at: [i32; 2], size: [u32; 2]) -> Monitor {
        Monitor {
            name: name.into(),
            at,
            size,
            scale: 1.0,
        }
    }

    fn apart(shown: &[(Rect, bool)]) {
        for (i, (a, _)) in shown.iter().enumerate() {
            assert!(a[2] > 0.0 && a[3] > 0.0, "{i}: {a:?}");
            for (b, _) in &shown[i + 1..] {
                assert_eq!(uncovered(*a, [*b].into_iter()), *a, "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn a_window_of_unknown_place_never_sits_under_one_that_fills_a_monitor() {
        let monitors = [
            monitor("A", [0, 0], [1920, 1080]),
            monitor("B", [1920, 0], [1920, 1080]),
            monitor("C", [0, 1080], [1920, 1080]),
        ];
        let free = |size| Placement::Free(Some(([0, 0], size)));
        let fill = |name: &str| Placement::Fill(name.into());
        for names in [
            vec!["A"],
            vec!["B"],
            vec!["C"],
            vec!["A", "B"],
            vec!["A", "B", "C"],
        ] {
            let mut draft = Draft::everyone_here(2, free([1280, 720]), 0, 0);
            draft.windows.push(Window {
                number: 3,
                placement: free([1280, 720]),
            });
            draft.windows.push(Window {
                number: 4,
                placement: Placement::Free(None),
            });
            for (i, name) in names.iter().enumerate() {
                draft.windows.push(Window {
                    number: 5 + i as u8,
                    placement: fill(name),
                });
            }
            let (_, windows, _) = project(&draft, &monitors, "", true, 427.0, 300.0);
            let of = |n: u8| windows.iter().find(|w| w.0 == n).unwrap().1.map(f64::from);
            for n in [1, 3, 4] {
                for (k, name) in names.iter().enumerate() {
                    assert!(
                        !rects_overlap(of(n), of(5 + k as u8)),
                        "{n} under {name}, {names:?}"
                    );
                }
            }
            assert!(!rects_overlap(of(1), of(3)), "{names:?}");
        }
    }

    #[test]
    fn a_window_whose_place_is_known_stays_there() {
        let monitors = [
            monitor("A", [0, 0], [1920, 1080]),
            monitor("B", [1920, 0], [1920, 1080]),
        ];
        let mut draft =
            Draft::everyone_here(2, Placement::Free(Some(([100, 100], [1280, 720]))), 0, 0);
        let before = project(&draft, &monitors, "A", false, 427.0, 300.0).1[0];
        draft.place_player(1, Spot::Fill("B".into()));
        assert_eq!(
            project(&draft, &monitors, "A", false, 427.0, 300.0).1[0],
            before
        );
    }

    #[test]
    fn fifteen_windows_of_unknown_place_stay_big_enough_to_press() {
        for (count, w, h) in [(1, 427.0, 301.0), (3, 427.0, 301.0), (1, 320.0, 240.0)] {
            let monitors: Vec<Monitor> = (0..count)
                .map(|i| monitor(&format!("M{i}"), [1920 * i, 0], [1920, 1080]))
                .collect();
            let window = Placement::Free(Some(([0, 0], [854, 480])));
            let mut draft = Draft::everyone_here(16, window.clone(), 0, 0);
            draft.windows = (1..=15)
                .map(|number| Window {
                    number,
                    placement: window.clone(),
                })
                .collect();
            draft.windows.push(Window {
                number: 16,
                placement: Placement::Fill("M0".into()),
            });
            draft.players = (1..=16).collect();
            let (_, windows, tiles) = project(&draft, &monitors, "", true, w, h);
            let shown = visible(&windows, &tiles, w, h);
            assert_eq!(shown.len(), 16);
            for (rect, raised) in &shown {
                assert!(!raised && rect[2] >= MIN_TILE[0] && rect[3] >= MIN_TILE[1]);
            }
            apart(&shown);
        }
    }

    #[test]
    fn a_new_window_moves_aside_only_where_places_are_unknown() {
        let monitors = [
            monitor("A", [0, 0], [800, 600]),
            monitor("B", [800, 0], [1920, 1080]),
        ];
        let mut draft = Draft::everyone_here(3, Placement::Free(Some(([0, 0], [400, 300]))), 0, 0);
        draft.place_player(1, Spot::Fill("B".into()));
        draft.place_player(2, Spot::New);
        let new_x = |unplaced| {
            let (screens, windows, _) = project(&draft, &monitors, "A", unplaced, 427.0, 300.0);
            (windows[2].1[0] - screens[0][0]) / screens[0][2] * 800.0
        };
        assert!(new_x(false) < 800.0);
        assert!(new_x(true) >= 2720.0);
    }

    #[test]
    fn windows_on_the_very_same_place_leave_every_player_a_piece_of_its_own() {
        for at in [
            [100.0, 100.0, 80.0, 40.0],
            [100.0, 100.0, 26.0, 16.0],
            [20.0, 34.0, 387.0, 172.0],
        ] {
            for n in [2, 4, 16] {
                let windows: Vec<(u8, Rect)> = (1..=n).map(|i| (i, at)).collect();
                let shown = visible(&windows, &windows, 427.0, 300.0);
                apart(&shown);
                let [mw, mh] = min_clickable(at);
                for (rect, _) in &shown {
                    assert!(rect[2] >= mw && rect[3] >= mh);
                }
            }
        }
    }

    #[test]
    fn a_covered_tile_keeps_a_piece_to_press_over_the_window_that_covers_it() {
        let strip = [21.0, 85.0, 58.0, 76.0];
        let cover = [21.0, 85.0, 113.0, 72.0];
        for (tile, is_strip) in [(strip, true), ([30.0, 90.0, 60.0, 40.0], false)] {
            let windows = [(1, tile), (2, cover)];
            let shown = visible(&windows, &windows, 427.0, 300.0);
            let ([x, y, w, h], raised) = shown[0];
            assert!(raised && w >= MIN_TILE[0] && h >= MIN_TILE[1]);
            assert!(x >= tile[0] && x + w <= tile[0] + tile[2] + 0.01);
            assert!(y >= tile[1] && y + h <= tile[1] + tile[3] + 0.01);
            if is_strip {
                assert!((y + h - 161.0).abs() < 0.01);
            }
            let (other, raised) = shown[1];
            assert!(!raised);
            let middle = (other[0] + other[2] * 0.5, other[1] + other[3] * 0.5);
            assert!(!hovered(middle, x, y, w, h));
        }
        let half = [(1, [0.0, 0.0, 100.0, 60.0]), (2, [0.0, 0.0, 60.0, 60.0])];
        assert_eq!(
            visible(&half, &half, 427.0, 300.0),
            [([60.0, 0.0, 40.0, 60.0], false), (half[1].1, false)]
        );
        let small = [(1, [0.0, 0.0, 10.0, 6.0])];
        assert_eq!(visible(&small, &small, 427.0, 300.0), [(small[0].1, false)]);
    }

    #[test]
    fn preview_tiles_share_a_window_and_fallback_when_a_monitor_disappears() {
        let monitors = vec![
            monitor("Desk", [0, 0], [2000, 1200]),
            monitor("TV", [-1920, 0], [1920, 1080]),
        ];
        let mut draft =
            Draft::everyone_here(2, Placement::Free(Some(([0, 0], [2000, 1200]))), 0, 0);
        let (_, windows, tiles) = project(&draft, &monitors, "Desk", false, 427.0, 300.0);
        assert_eq!(windows.len(), 1);
        let (a, b) = (tiles[0].1, tiles[1].1);
        assert!((a[2] - b[2]).abs() < 0.01);
        assert!((a[0] + a[2] - b[0]).abs() < 0.01);
        draft.place_player(1, Spot::Fill("TV".into()));
        let (screens, windows, tiles) = project(&draft, &monitors, "Desk", false, 427.0, 300.0);
        assert!(screens[1][0] < screens[0][0]);
        assert_eq!(windows.len(), 2);
        assert_eq!((tiles[0].0, tiles[1].0), (1, 2));
        let (_, windows, tiles) = project(&draft, &monitors[..1], "Desk", false, 427.0, 300.0);
        assert_eq!(windows.len(), 1);
        assert_eq!((tiles[0].0, tiles[1].0), (1, 1));
        assert!(
            project(&draft, &[], "Desk", false, 427.0, 300.0)
                .0
                .is_empty()
        );
    }

    #[test]
    fn covered_tiles_only_expose_a_visible_side_for_clicks() {
        let tile = [0.0, 0.0, 100.0, 100.0];
        assert_eq!(
            uncovered(tile, [[0.0, 0.0, 60.0, 100.0]].into_iter()),
            [60.0, 0.0, 40.0, 100.0]
        );
        let hidden = uncovered(tile, [tile].into_iter());
        assert_eq!(hidden[2] * hidden[3], 0.0);
        assert_eq!(
            uncovered(tile, [[110.0, 0.0, 50.0, 50.0]].into_iter()),
            tile
        );
    }
}
