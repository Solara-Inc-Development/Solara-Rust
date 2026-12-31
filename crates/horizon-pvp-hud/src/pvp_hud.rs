//! PvP & HUD widgets, metric trackers, and screen-edge snapping layout.

pub use crate::layout::{
    KEY, KEY_GAP, Key, Layout, Place, SCALES, SNAP, SPACE, WidgetId, from_fractions, key_rect,
    keys_size, snap, to_fractions,
};
pub use crate::metrics::{Clicks, Combo, Reach, Speed, clock, hundredths, tenths};
pub use crate::widgets::{
    Durability, Icon, Line, PAD, Widget, durability, durability_colour, facing, icon_column, size,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn width(s: &str) -> f32 {
        6.0 * s.chars().count() as f32
    }

    #[test]
    fn durability_shows_uses_left_as_a_number_or_a_percent() {
        assert_eq!(
            durability(100, 528, Durability::Number).as_deref(),
            Some("428")
        );
        assert_eq!(
            durability(100, 528, Durability::Percent).as_deref(),
            Some("81%")
        );
        assert_eq!(
            durability(0, 528, Durability::Percent).as_deref(),
            Some("100%")
        );
        assert_eq!(
            durability(528, 528, Durability::Number).as_deref(),
            Some("0")
        );
        assert_eq!(
            durability(0, i32::MAX as u32, Durability::Percent).as_deref(),
            Some("100%")
        );
        assert_eq!(durability(0, 0, Durability::Number), None);
        assert_eq!(durability_colour(0, 100), 0xFF00_FF00);
        assert_eq!(durability_colour(100, 100), 0xFFFF_0000);
        assert_eq!(durability_colour(50, 100), 0xFFFF_FF00);
    }

    #[test]
    fn facing_follows_direction_from_y_rot() {
        let names: Vec<_> = [0.0, 44.9, 45.0, 90.0, 180.0, -90.0, 270.0, -180.0, 720.0]
            .map(facing)
            .to_vec();
        assert_eq!(
            names,
            [
                "south", "south", "west", "west", "north", "east", "east", "north", "south"
            ]
        );
    }

    #[test]
    fn combos_count_confirmed_hits_until_this_player_is_hurt() {
        let mut c = Combo::default();
        c.attacked(7, 0.0);
        c.hurt(7, None, 0.1);
        c.attacked(7, 0.6);
        c.hurt(7, None, 0.7);
        assert_eq!(c.count(0.8), 2);
        c.attacked(7, 1.0);
        c.hurt(9, None, 1.1);
        c.hurt(7, None, 2.5);
        assert_eq!(c.count(2.5), 2);
        c.attacked(7, 3.0);
        c.hurt(7, None, 3.1);
        c.hurt(7, None, 3.2);
        assert_eq!(c.count(3.2), 3);
        c.broken();
        assert_eq!(c.count(3.3), 0);
        c.attacked(7, 4.0);
        c.hurt(7, None, 4.1);
        assert_eq!(c.count(7.0), 1);
        assert_eq!(c.count(7.2), 0);
        c.hurt(7, Some(true), 8.0);
        c.attacked(7, 8.5);
        c.hurt(7, Some(false), 8.6);
        assert_eq!(c.count(8.7), 1);
        c.hurt(7, Some(true), 20.0);
        assert_eq!(c.count(20.0), 1);
    }

    #[test]
    fn a_widget_rebuilds_only_when_what_it_shows_changes() {
        let mut w: Widget<Vec<u32>> = Widget::default();
        let mut builds = 0;
        for frame in 0..10 {
            w.next.clear();
            w.next.push(if frame < 5 { 7 } else { 8 });
            w.refresh(|k, lines| {
                builds += 1;
                lines.push(Line::new(Icon::None, k[0].to_string(), &width));
            });
        }
        assert_eq!(builds, 2);
        assert_eq!(w.lines[0].text.plain(), "8");
        w.clear();
        w.next.clear();
        w.next.push(8);
        assert!(w.refresh(|_, lines| lines.push(Line::new(Icon::None, "x".into(), &width))));
    }

    #[test]
    fn the_box_fits_its_widest_line_and_icons_line_up() {
        let lines = [
            Line::new(Icon::Armour(3), "428".into(), &width),
            Line::new(Icon::None, "12345".into(), &width),
            Line::new(
                Icon::Sprite("mob_effect/speed".into()),
                "Speed II".into(),
                &width,
            )
            .with_detail("01:30".into(), &width),
        ];
        assert_eq!(icon_column(&lines), 18.0);
        let (w, h) = size(&lines);
        assert_eq!(w, 2.0 + 18.0 + 2.0 + 48.0 + 2.0);
        assert_eq!(h, 18.0 + 10.0 + 20.0 + 2.0 * PAD - 2.0);
        assert_eq!(size(&[]), (0.0, 0.0));
    }

    #[test]
    fn clicks_count_the_presses_of_the_last_second() {
        let mut c = Clicks::default();
        for t in [0.0, 0.1, 0.5, 0.9] {
            c.press(t);
        }
        assert_eq!(c.per_second(0.95), 4);
        assert_eq!(c.per_second(1.0), 3);
        assert_eq!(c.per_second(1.6), 1);
        assert_eq!(c.per_second(5.0), 0);
        for i in 0..200 {
            c.press(10.0 + f64::from(i) * 0.001);
        }
        assert_eq!(c.per_second(10.2), 64);
    }

    #[test]
    fn speed_is_horizontal_blocks_per_second_between_samples() {
        let mut s = Speed::default();
        assert_eq!(s.sample(0.0, 0.0, 0.0), 0);
        assert_eq!(s.sample(0.5, 0.0, 0.1), 0);
        assert_eq!(s.sample(1.403, 0.0, 0.25), 56);
        assert_eq!(s.sample(1.403 + 3.0, 4.0, 1.25), 50);
        assert_eq!(s.sample(1000.0, 4.0, 1.5), 0);
        assert_eq!(tenths(56), "5.6");
    }

    #[test]
    fn reach_shows_the_last_hit_for_three_seconds() {
        let mut r = Reach::default();
        assert_eq!(r.hundredths(0.0), None);
        r.hit(2.954, 1.0);
        assert_eq!(r.hundredths(1.5), Some(295));
        assert_eq!(hundredths(295), "2.95");
        assert_eq!(hundredths(300), "3.00");
        assert_eq!(r.hundredths(4.1), None);
    }

    #[test]
    fn the_clock_reads_hours_and_minutes() {
        assert_eq!(clock(14, 5), "14:05");
        assert_eq!(clock(0, 0), "00:00");
    }

    #[test]
    fn keystrokes_keys_tile_their_box_without_overlap() {
        let (w, h) = keys_size();
        assert_eq!((w, h), (70.0, 3.0 * 24.0 + 12.0));
        for (i, a) in Key::ALL.iter().enumerate() {
            let (x, y, kw, kh) = key_rect(*a);
            assert!(x >= 0.0 && y >= 0.0 && x + kw <= w && y + kh <= h);
            for b in &Key::ALL[i + 1..] {
                let (bx, by, bw, bh) = key_rect(*b);
                let apart = x + kw <= bx || bx + bw <= x || y + kh <= by || by + bh <= y;
                assert!(apart, "{a:?} and {b:?} overlap");
            }
        }
    }

    #[test]
    fn places_round_trip_and_only_moved_widgets_are_written() {
        let mut l = Layout::default();
        let mut text = String::new();
        l.serialize(&mut text);
        assert_eq!(text, "");
        *l.get_mut(WidgetId::Keys) = Place {
            at: Some((0.25, 1.0)),
            scale: 150,
        };
        l.get_mut(WidgetId::Fps).scale = 75;
        l.serialize(&mut text);
        assert_eq!(
            text,
            "hudPlace:fps,corner,,75\nhudPlace:keys,0.2500,1.0000,150\n"
        );
        let mut back = Layout::default();
        for line in text.lines() {
            back.parse(line.split_once(':').unwrap().1);
        }
        assert_eq!(back, l);
        back.parse("speed,-3,7,250");
        assert_eq!(back.get(WidgetId::Speed).at, Some((0.0, 1.0)));
        assert_eq!(back.get(WidgetId::Speed).scale, 200);
        back.parse("radar,0.5,0.5,100");
        back.parse("clock,NaN,0.5,100");
        assert_eq!(back.get(WidgetId::Clock).at, None);
    }

    #[test]
    fn fractions_keep_a_box_on_screen_at_any_size() {
        let screen = (480.0, 270.0);
        let at = to_fractions((100.0, 50.0), (80.0, 20.0), screen);
        assert_eq!(from_fractions(at, (80.0, 20.0), screen), (100.0, 50.0));
        let right = to_fractions((400.0, 0.0), (80.0, 20.0), screen);
        assert_eq!(right, (1.0, 0.0));
        assert_eq!(
            from_fractions(right, (80.0, 20.0), (960.0, 540.0)),
            (880.0, 0.0)
        );
        assert_eq!(
            to_fractions((-30.0, 900.0), (80.0, 20.0), screen),
            (0.0, 1.0)
        );
    }

    #[test]
    fn boxes_snap_to_screen_edges_middle_and_each_other() {
        assert_eq!(snap(4.5, 50.0, 480.0, &[]), (2.0, Some(0.0)));
        assert_eq!(snap(213.0, 50.0, 480.0, &[]), (215.0, Some(240.0)));
        assert_eq!(
            snap(163.0, 50.0, 480.0, &[(100.0, 60.0)]),
            (160.0, Some(160.0))
        );
        assert_eq!(
            snap(98.0, 50.0, 480.0, &[(100.0, 60.0)]),
            (100.0, Some(100.0))
        );
        assert_eq!(snap(300.0, 50.0, 480.0, &[(100.0, 60.0)]), (300.0, None));
        assert_eq!(snap(470.0, 50.0, 480.0, &[]), (430.0, None));
    }
}
