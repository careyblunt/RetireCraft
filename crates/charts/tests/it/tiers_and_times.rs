//! The band bar and the timeline: layouts map tiers and times to x in order and back, readings add up, and any input
//! paints without panicking.

use egui::{Rect, pos2};
use retirecraft_charts::{BandBar, ChartStyle, Item, Row, Tier, Timeline};

use crate::series_charts::{tokens, with_painter};
use craft_theme::Mode;

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 320.0))
}

const TIERS: [Tier<'static>; 4] = [
    Tier { label: "a", from: 0.0, to: 10.0 },
    Tier { label: "b", from: 10.0, to: 40.0 },
    Tier { label: "c", from: 40.0, to: 90.0 },
    Tier { label: "d", from: 90.0, to: f64::INFINITY },
];

#[test]
fn a_band_bar_fills_tiers_in_order_and_the_filled_parts_sum_to_the_amount() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    for amount in [0.0, 5.0, 10.0, 55.0, 130.0] {
        let bar = BandBar::new(&TIERS, amount);
        let table = bar.table();
        let sum: f64 = table.iter().map(|t| t.filled).sum();
        assert!((sum - amount).abs() < 1e-9, "filled parts of {amount} sum to {sum}");
        let mut empty_seen = false;
        for t in &table {
            assert!(!(empty_seen && t.filled > 0.0), "a tier fills only after the ones below are full");
            empty_seen |= t.share.is_some_and(|s| s < 1.0);
        }
        with_painter(|p| {
            let layout = bar.layout(p, rect(), &style, &|v| format!("{v}"));
            let xs: Vec<f32> = (0..4).filter_map(|i| layout.tier_x(i)).collect();
            assert_eq!(xs.len(), 4);
            assert!(xs.windows(2).all(|w| w[0] < w[1]));
            for (i, x) in xs.iter().enumerate() {
                assert_eq!(layout.tier_at(*x), Some(i));
            }
            assert!(layout.x(20.0) < layout.x(30.0));
            assert!((layout.value_at(layout.x(33.0)) - 33.0).abs() < 1e-3);
        });
    }
}

#[test]
fn any_band_bar_and_timeline_paints_without_panicking() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
    let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
    let odd = [
        Tier { label: "x", from: f64::NAN, to: f64::NAN },
        Tier { label: "y", from: 5.0, to: 1.0 },
        Tier { label: "z", from: f64::NEG_INFINITY, to: 1e300 },
    ];
    let items = [
        Item { label: "i", start: f64::NAN, end: None },
        Item { label: "j", start: 3.0, end: Some(f64::INFINITY) },
        Item { label: "k", start: 9.0, end: Some(2.0) },
        Item { label: "l", start: 1e300, end: None },
    ];
    let rows = [Row { label: "r", items: &items }, Row { label: "empty", items: &[] }];
    with_painter(|p| {
        let fmt = |v: f64| format!("{v}");
        for amount in [f64::NAN, -4.0, 1e300, f64::INFINITY] {
            for tiers in [&odd[..], &[][..], &TIERS[..1]] {
                for r in [rect(), tiny] {
                    BandBar::new(tiers, amount).paint(p, r, &style, &fmt, Some(1));
                }
            }
        }
        for rows in [&[][..], &rows[..], &rows[1..]] {
            for r in [rect(), tiny] {
                let t = Timeline::new(rows);
                t.paint(p, r, &style, &fmt, Some(0));
                let _ = (t.summary(), t.table());
            }
        }
    });
}

#[test]
fn timeline_items_come_in_time_order_inside_the_plot_and_are_found_by_position() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let a =
        [Item { label: "start", start: 2030.0, end: None }, Item { label: "span", start: 2040.0, end: Some(2050.0) }];
    let b = [Item { label: "event", start: 2035.0, end: None }, Item { label: "late", start: 2060.0, end: None }];
    let rows = [Row { label: "one", items: &a }, Row { label: "two", items: &b }];
    let timeline = Timeline::new(&rows);
    let entries = timeline.entries();
    assert!(entries.windows(2).all(|w| w[0].start <= w[1].start));
    let summary = timeline.summary();
    assert_eq!((summary.earliest, summary.latest), (Some(2030.0), Some(2060.0)));
    assert_eq!(summary.rows.iter().map(|r| r.points + r.bars).sum::<usize>(), entries.len());
    with_painter(|p| {
        let layout = timeline.layout(p, rect(), &style);
        assert!(rect().contains_rect(layout.plot));
        assert!(layout.x(2030.0) < layout.x(2035.0) && layout.x(2035.0) < layout.x(2060.0));
        assert!((layout.time_at(layout.x(2041.5)) - 2041.5).abs() < 1e-3);
        for e in &entries {
            let at = timeline.item_rect(&layout, &style, e.index).unwrap();
            assert!(layout.plot.expand(at.width()).contains_rect(at));
            assert_eq!(timeline.item_at(&layout, &style, at.center()), Some(e.index));
            assert_eq!(layout.row_at(at.center().y), Some(e.row));
        }
        assert!(timeline.item_rect(&layout, &style, entries.len()).is_none());
    });
}

#[test]
fn a_very_long_row_name_does_not_squeeze_the_plot_away() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let long = "a very long row name ".repeat(30);
    let items = [Item { label: "i", start: 1.0, end: None }];
    let rows = [Row { label: &long, items: &items }];
    let timeline = Timeline::new(&rows);
    with_painter(|p| {
        let layout = timeline.paint(p, rect(), &style, &|v| format!("{v}"), Some(0));
        assert!(layout.plot.width() >= rect().width() / 2.0, "plot {:?}", layout.plot);
    });
    assert_eq!(timeline.readout(0).unwrap().label, "i");
}

#[test]
fn a_timeline_as_high_as_its_height_gives_every_row_its_full_height_and_no_less_would() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let a = [Item { label: "start", start: 2030.0, end: None }];
    let b = [Item { label: "span", start: 2040.0, end: Some(2050.0) }];
    let rows = [Row { label: "one", items: &a }, Row { label: "two", items: &b }, Row { label: "three", items: &a }];
    let timeline = Timeline::new(&rows);
    with_painter(|p| {
        let at = |high: f32| Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(600.0, high));
        let full = timeline.layout(p, at(10_000.0), &style).row_height;
        let high = timeline.height(p, &style);
        let fitted = timeline.layout(p, at(high), &style).row_height;
        assert!((fitted - full).abs() < 1e-3, "rows {fitted} high in {high}, {full} when there is room");
        let short = timeline.layout(p, at(high - 1.0), &style).row_height;
        assert!(short < full, "a picture any lower squeezes the rows: {short} against {full}");
    });
}
