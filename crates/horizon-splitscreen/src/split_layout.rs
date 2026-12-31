//! Splitscreen viewport tiling and Setup draft model.

pub use crate::draft::{Draft, Monitor, NEW_WINDOW, Placement, Spot, Warning, Window, cascade};
pub use crate::tiling::{MAX_PLAYERS, View, ordered, place, place_ordered};

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalSize;

    fn size(w: u32, h: u32) -> PhysicalSize<u32> {
        PhysicalSize::new(w, h)
    }

    fn monitors() -> Vec<Monitor> {
        vec![
            Monitor {
                name: "Built-in".into(),
                at: [0, 0],
                size: [3024, 1964],
                scale: 2.0,
            },
            Monitor {
                name: "TV".into(),
                at: [3024, 0],
                size: [3840, 2160],
                scale: 1.0,
            },
        ]
    }

    fn here(players: usize) -> Draft {
        Draft::everyone_here(
            players,
            Placement::Free(Some(([100, 100], [2000, 1200]))),
            0,
            0,
        )
    }

    trait DeskAndTv {
        fn desk_and_tv(self, monitors: &[Monitor], main: &str) -> Option<Draft>;
    }
    impl DeskAndTv for Draft {
        fn desk_and_tv(mut self, monitors: &[Monitor], main: &str) -> Option<Draft> {
            let tv = monitors.iter().find(|m| m.name != main)?;
            self.windows.push(Window {
                number: 2,
                placement: Placement::Fill(tv.name.clone()),
            });
            for p in self.players.iter_mut().skip(1) {
                *p = 2;
            }
            Some(self)
        }
    }

    #[test]
    fn window_1_always_has_a_size_and_unknown_windows_take_nobody() {
        let m = [Monitor {
            name: "Main".into(),
            at: [0, 0],
            size: [1920, 1080],
            scale: 1.0,
        }];
        let mut d = Draft::everyone_here(2, Placement::Fill("Gone".into()), 0, 0);
        assert!(d.rects(&m, "Main")[0].is_some());
        assert!(d.preview(&m, "Main").iter().all(|v| v.2.width > 1));
        d.place_player(1, Spot::Window(9));
        assert_eq!(d.players, [1, 1]);
    }

    #[test]
    fn players_on_one_screen_share_it() {
        let wide = [size(1920, 1080)];
        assert_eq!(
            place(&[0, 0], &wide, 0, 0)[1],
            (0, [960, 0], size(960, 1080))
        );
        assert_eq!(
            place(&[0, 0], &wide, 2, 0)[1],
            (0, [0, 540], size(1920, 540))
        );
        assert_eq!(place(&[0, 0], &[size(1080, 1920)], 0, 0)[1].1, [0, 960]);
        assert_eq!(
            place(&[0; 4], &wide, 0, 0)[3],
            (0, [960, 540], size(960, 540))
        );
    }

    #[test]
    fn desk_and_couch() {
        let screens = [size(3024, 1964), size(3840, 2160)];
        let views = place(&[0, 1, 1], &screens, 0, 0);
        assert_eq!(views[0], (0, [0, 0], size(3024, 1964)));
        assert_eq!(views[1], (1, [0, 0], size(1920, 2160)));
        assert_eq!(views[2], (1, [1920, 0], size(1920, 2160)));
    }

    #[test]
    fn three_on_a_screen() {
        let tv = [size(1920, 1080)];
        let top = place(&[0; 3], &tv, 0, 0);
        assert_eq!(top[0], (0, [0, 0], size(1920, 540)));
        assert_eq!(top[2], (0, [960, 540], size(960, 540)));
        let left = place(&[0; 3], &tv, 0, 1);
        assert_eq!(left[0], (0, [0, 0], size(960, 1080)));
        assert_eq!(left[2], (0, [960, 540], size(960, 540)));
        assert_eq!(
            place(&[0; 3], &tv, 0, 2)[2],
            (0, [1280, 0], size(640, 1080))
        );
    }

    #[test]
    fn two_windows_two_players_each() {
        let screens = [size(3024, 1964), size(3840, 2160)];
        let views = place(&[0, 0, 1, 1], &screens, 0, 0);
        assert_eq!(views[1], (0, [1512, 0], size(1512, 1964)));
        assert_eq!(views[2], (1, [0, 0], size(1920, 2160)));
        assert_eq!(views[3], (1, [1920, 0], size(1920, 2160)));
    }

    #[test]
    fn five_to_eight_in_rows_of_three_and_two() {
        let tv = [size(1920, 1080)];
        let eight = place(&[0; 8], &tv, 0, 0);
        assert_eq!(eight[0], (0, [0, 0], size(640, 360)));
        assert_eq!(eight[5], (0, [1280, 360], size(640, 360)));
        assert_eq!(eight[7], (0, [960, 720], size(960, 360)));
        let seven = place(&[0; 7], &tv, 0, 0);
        assert_eq!(seven[3], (0, [0, 360], size(960, 360)));
        for n in 5..=MAX_PLAYERS {
            for screen in [size(1920, 1080), size(1080, 1920), size(1711, 997)] {
                let views = place(&vec![0; n], &[screen], 0, 0);
                for (i, (_, [x, y], s)) in views.iter().enumerate() {
                    assert!(x + s.width <= screen.width && y + s.height <= screen.height);
                    for (_, [ox, oy], other) in &views[..i] {
                        assert!(
                            x + s.width <= *ox
                                || ox + other.width <= *x
                                || y + s.height <= *oy
                                || oy + other.height <= *y,
                            "overlapping views for {n} in {screen:?}"
                        );
                    }
                }
                let area: u64 = views
                    .iter()
                    .map(|v| u64::from(v.2.width) * u64::from(v.2.height))
                    .sum();
                assert_eq!(area, u64::from(screen.width) * u64::from(screen.height));
            }
        }
        let tall = place(&[0; 5], &[size(1080, 1920)], 0, 0);
        assert_eq!(tall[0], (0, [0, 0], size(540, 640)));
        assert_eq!(tall[4], (0, [540, 960], size(540, 960)));
    }

    #[test]
    fn sixteen_players_form_a_four_by_four_grid() {
        let views = place(&[0; 16], &[size(3840, 2160)], 0, 0);
        for (i, view) in views.iter().enumerate() {
            assert_eq!(
                *view,
                (
                    0,
                    [(i as u32 % 4) * 960, (i as u32 / 4) * 540],
                    size(960, 540)
                )
            );
        }
        let mut draft = here(16);
        draft.place_player(15, Spot::New);
        let preview = draft.preview(&monitors(), "Built-in");
        assert_eq!(preview.len(), 16);
        assert_ne!(preview[0].0, preview[15].0);
    }

    #[test]
    fn presets() {
        let m = monitors();
        let views = here(4).preview(&m, "Built-in");
        assert_eq!(views[3], (0, [1000, 600], size(1000, 600)));
        let tv = here(4).desk_and_tv(&m, "Built-in").unwrap();
        assert_eq!(tv.players, [1, 2, 2, 2]);
        assert_eq!(tv.windows[1].placement, Placement::Fill("TV".into()));
        let tv_views = tv.preview(&m, "Built-in");
        assert_eq!(tv_views[0], (0, [0, 0], size(2000, 1200)));
        assert_eq!(tv_views[1], (1, [0, 0], size(3840, 1080)));
    }

    #[test]
    fn new_windows_cascade_instead_of_stacking() {
        let m = monitors();
        let mut d = here(3);
        d.place_player(1, Spot::New);
        d.place_player(2, Spot::New);
        let rects = d.rects(&m, "Built-in");
        let ((a, _), (b, _)) = (rects[1].unwrap(), rects[2].unwrap());
        assert!(b[0] > a[0] && b[0] - a[0] == b[1] - a[1]);
        assert_eq!((cascade(2), cascade(3), cascade(8)), (0.0, 32.0, 0.0));
    }

    #[test]
    fn put_at_a_place_among_a_window_s_players() {
        let mut d = here(3);
        d.put_at(2, 0);
        assert_eq!(d.order, [2, 0, 1]);
        d.put_at(2, 5);
        assert_eq!(d.order, [0, 1, 2]);
        d.players = vec![1, 2, 1];
        d.put_at(2, 0);
        assert_eq!(d.sharing(2, 1), [0]);
        assert_eq!(d.order, [2, 0, 1]);
    }

    #[test]
    fn an_order_names_each_player_once_and_the_others_come_last() {
        assert_eq!(ordered(&[], 3), [0, 1, 2]);
        assert_eq!(ordered(&[2, 0], 3), [2, 0, 1]);
        assert_eq!(ordered(&[5, 1, 1], 3), [1, 0, 2]);
    }

    #[test]
    fn players_sharing_a_window_fill_it_in_their_order() {
        let wide = [size(2000, 1000)];
        let views = place_ordered(&[0, 0], &[1, 0], &wide, 0, 0);
        assert_eq!(views[1].1, [0, 0]);
        assert_eq!(views[0].1, [1000, 0]);
        let views = place_ordered(&[0, 0, 0], &[2], &wide, 0, 0);
        assert_eq!(views[2].2, size(2000, 500));
    }

    #[test]
    fn two_players_swap_in_a_window_and_between_windows() {
        let m = monitors();
        let mut d = here(2);
        d.swap(0, 1);
        assert_eq!(d.order, [1, 0]);
        let views = d.preview(&m, "Built-in");
        assert!(views[1].1[0] < views[0].1[0]);
        let mut d = here(3);
        d.place_player(1, Spot::Fill("TV".into()));
        d.swap(1, 2);
        assert_eq!(d.players, [1, 1, 2]);
    }

    #[test]
    fn players_placed() {
        let m = monitors();
        let mut d = here(3);
        d.place_player(1, Spot::Fill("TV".into()));
        d.place_player(2, Spot::Window(2));
        assert_eq!(d.players, [1, 2, 2]);
        d.place_player(2, Spot::New);
        assert_eq!(d.players, [1, 2, 3]);
        assert!(d.warnings(&m, "Built-in").is_empty());
        d.place_player(1, Spot::Window(1));
        let nums = |d: &Draft| d.windows.iter().map(|w| w.number).collect::<Vec<_>>();
        assert_eq!(nums(&d), [1, 2, 3]);
        assert!(d.empty(2));
        d.drop_empty(&[]);
        assert_eq!(nums(&d), [1, 3]);
        assert!(d.warnings(&m, "Built-in").is_empty());
        d.place_player(0, Spot::Window(3));
        d.place_player(1, Spot::Window(3));
        assert_eq!(d.warnings(&m, "Built-in"), [Warning::Empty(1)]);
    }

    #[test]
    fn windows_numbered_lowest_free() {
        let mut d = here(3);
        assert_eq!(d.add_window(), 2);
        assert_eq!(d.add_window(), 3);
        d.windows.retain(|w| w.number != 2);
        assert_eq!(d.add_window(), 2);
        d.place_player(9, Spot::New);
        assert_eq!(d.windows.len(), 3);
    }

    #[test]
    fn a_window_over_window_1s_monitor() {
        let m = monitors();
        let mut d = here(2);
        d.place_player(1, Spot::Fill("Built-in".into()));
        assert_eq!(d.warnings(&m, "Built-in"), [Warning::OnWindow1(2)]);
        assert_eq!(d.preview(&m, "Built-in")[1].0, 0);
    }

    #[test]
    fn warnings_and_an_unplugged_monitor() {
        let m = monitors();
        let mut d = here(2).desk_and_tv(&m, "Built-in").unwrap();
        let three = d.add_window();
        assert_eq!(d.warnings(&m, "Built-in"), [Warning::Empty(three)]);
        assert_eq!(
            d.warnings(&m[..1], "Built-in"),
            [Warning::Unplugged(2, "TV".into()), Warning::Empty(three)]
        );
        let views = d.preview(&m[..1], "Built-in");
        assert_eq!(views[1], (0, [1000, 0], size(1000, 1200)));
        d.players = vec![2, 2];
        assert_eq!(d.warnings(&m, "Built-in")[0], Warning::Empty(1));
    }

    #[test]
    fn eight_players_two_windows() {
        let m = monitors();
        let d = here(8).desk_and_tv(&m, "Built-in").unwrap();
        let views = d.preview(&m, "Built-in");
        let area: u64 = views[1..]
            .iter()
            .map(|v| u64::from(v.2.width) * u64::from(v.2.height))
            .sum();
        assert_eq!(area, 3840 * 2160);
        assert!(views[1..].iter().all(|v| v.0 == 1));
    }

    #[test]
    fn huge_window_dimensions_do_not_overflow_and_empty_windows_do_not_panic() {
        let views = place(&[0, 0, 0], &[size(u32::MAX, u32::MAX)], 0, 2);
        assert_eq!(views.len(), 3);
        assert!(views.iter().all(|v| v.2.width > 0 && v.2.height > 0));

        let empty = Draft {
            windows: Vec::new(),
            players: vec![1],
            two: 0,
            three: 0,
            order: Vec::new(),
        };
        assert_eq!(empty.preview(&[], "Built-in").len(), 1);

        let zero_scale = Monitor {
            name: "Bad".into(),
            at: [10, 20],
            size: [1920, 1080],
            scale: 0.0,
        };
        let d = zero_scale.desktop();
        assert!(d.iter().all(|v| v.is_finite()));
    }
}
