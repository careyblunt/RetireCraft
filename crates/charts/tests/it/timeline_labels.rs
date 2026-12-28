//! A timeline's item names (#141): painted where they fit, never over another name or item, and left out where they do
//! not fit; the axis can start before the first item.

use egui::{Rect, pos2};
use retirecraft_charts::{ChartStyle, Item, Row, Timeline};

use crate::series_charts::{tokens, with_painter};
use craft_theme::Mode;

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 320.0))
}

#[test]
fn names_never_overlap_each_other_or_an_item_and_stay_inside_the_plot() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    // Crowded: points a month apart, a bar with a long name over a short span, and points inside a bar.
    let crowded: Vec<Item<'_>> = (0..30)
        .map(|i| Item { label: "A point with a name", start: 2030.0 + f64::from(i) * 0.05, end: None })
        .collect();
    let bars = [
        Item { label: "Short", start: 2031.0, end: Some(2040.0) },
        Item { label: "A name far too long for its short bar", start: 2041.0, end: Some(2041.2) },
        Item { label: "Over the point", start: 2030.0, end: Some(2034.0) },
    ];
    let rows = [Row { label: "one", items: &crowded }, Row { label: "two", items: &bars }];
    let timeline = Timeline::new(&rows).labelled();
    with_painter(|p| {
        for style in [style.clone(), ChartStyle::from_tokens(&tokens(Mode::Dark))] {
            let layout = timeline.layout(p, rect(), &style);
            let places = timeline.label_places(p, &layout, &style);
            assert!(!places.is_empty(), "something is named");
            assert!(places.len() < timeline.entries().len(), "a crowd leaves some unnamed");
            for (i, a) in places.iter().enumerate() {
                assert!(layout.plot.contains_rect(a.rect), "{a:?} is inside the plot {:?}", layout.plot);
                for b in &places[i + 1..] {
                    assert!(!a.rect.intersects(b.rect), "{a:?} overlaps {b:?}");
                }
                for e in timeline.entries() {
                    let item = timeline.item_rect(&layout, &style, e.index).unwrap();
                    let own = e.index == a.index;
                    // A name inside its own bar, or over another bar, is over a bar only: never over a point.
                    if !own && !(a.inside && e.end.is_some()) {
                        assert!(!a.rect.intersects(item), "{a:?} covers entry {e:?}");
                    }
                }
            }
            // Painting with names does not panic.
            timeline.paint(p, rect(), &style, &|v| format!("{v}"), Some(1));
        }
    });
}

#[test]
fn a_bar_is_named_inside_when_the_name_fits_and_beside_when_it_does_not_and_a_name_with_no_room_is_left_out() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let items = [
        Item { label: "Fits", start: 2030.0, end: Some(2045.0) },
        Item { label: "A name much longer than its narrow bar", start: 2046.0, end: Some(2046.2) },
        // At the right edge: nothing to its right, so its name goes left, where there is room.
        Item { label: "Edge", start: 2060.0, end: None },
    ];
    let tight = [Item {
        label: "A name that fills more than the whole plot is wide, so it fits nowhere at all",
        start: 2030.0,
        end: None,
    }];
    let rows = [Row { label: "r", items: &items }];
    let timeline = Timeline::new(&rows).labelled();
    let alone = [Row { label: "r", items: &tight }];
    let narrow = Rect::from_min_max(pos2(10.0, 20.0), pos2(150.0, 120.0));
    with_painter(|p| {
        let layout = timeline.layout(p, rect(), &style);
        let places = timeline.label_places(p, &layout, &style);
        let of = |i: usize| places.iter().find(|l| l.index == i);
        let bar = timeline.item_rect(&layout, &style, 0).unwrap();
        let inside = of(0).expect("the short name is placed");
        assert!(inside.inside && bar.contains_rect(inside.rect), "inside its bar: {inside:?} in {bar:?}");
        let narrow_bar = timeline.item_rect(&layout, &style, 1).unwrap();
        if let Some(beside) = of(1) {
            assert!(!beside.inside && !beside.rect.intersects(narrow_bar), "beside, not over: {beside:?}");
        }
        let edge = of(2).expect("the point at the edge is named");
        let point = timeline.item_rect(&layout, &style, 2).unwrap();
        assert!(edge.rect.right() < point.left(), "its name is to its left: {edge:?} against {point:?}");

        let lone = Timeline::new(&alone).labelled();
        let layout = lone.layout(p, narrow, &style);
        let places = lone.label_places(p, &layout, &style);
        assert!(!places.is_empty(), "the name is drawn, shortened");
        assert!(places.iter().all(|l| l.shortened), "a name that does not fit whole is shortened: {places:?}");
        // With no room for even a few characters, the name is left out.
        let sliver = Rect::from_min_max(pos2(10.0, 20.0), pos2(30.0, 120.0));
        let layout = lone.layout(p, sliver, &style);
        assert!(lone.label_places(p, &layout, &style).is_empty(), "a name with no room at all is skipped");
    });
}

#[test]
fn an_unlabelled_timeline_names_nothing_by_default_and_the_axis_can_start_earlier() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let items = [Item { label: "later", start: 2035.0, end: None }, Item { label: "end", start: 2050.0, end: None }];
    let rows = [Row { label: "r", items: &items }];
    // Items that are not on round numbers: without a span the axis rounds out to its ticks, with one it does not.
    let odd = [Item { label: "a", start: 2033.3, end: None }, Item { label: "b", start: 2051.7, end: None }];
    let odd_rows = [Row { label: "r", items: &odd }];
    with_painter(|p| {
        let rounded = Timeline::new(&odd_rows).layout(p, rect(), &style);
        assert!(rounded.low < 2033.3 && rounded.high > 2051.7, "rounded out to ticks: {rounded:?}");
        let exact = Timeline::new(&odd_rows).with_span(2040.0, 2041.0).layout(p, rect(), &style);
        assert_eq!((exact.low, exact.high), (2033.3, 2051.7), "a span inside the items: exact, not rounded");
        let plain = Timeline::new(&rows).layout(p, rect(), &style);
        let from_plan = Timeline::new(&rows).with_span(2026.0, 2050.0).layout(p, rect(), &style);
        assert!(from_plan.low <= 2026.0 && from_plan.low < plain.low, "the axis starts at the span: {from_plan:?}");
        assert!(from_plan.high >= plain.high, "and does not end sooner");
        // A span that cannot be drawn is ignored.
        let bad = Timeline::new(&rows).with_span(f64::NAN, 2050.0).layout(p, rect(), &style);
        assert_eq!((bad.low, bad.high), (plain.low, plain.high));
    });
}

#[test]
fn an_axis_given_a_span_starts_and_ends_exactly_there_with_ticks_only_within_it() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let items = [Item { label: "a", start: 2030.0, end: None }, Item { label: "b", start: 2060.0, end: None }];
    let rows = [Row { label: "r", items: &items }];
    let timeline = Timeline::new(&rows).labelled().with_span(2026.25, 2064.7);
    with_painter(|p| {
        let layout = timeline.layout(p, rect(), &style);
        assert_eq!((layout.low, layout.high), (2026.25, 2064.7), "no round number before or after");
        assert!(!layout.ticks.is_empty());
        assert!(layout.ticks.iter().all(|t| *t >= layout.low && *t <= layout.high), "ticks within it");
    });
}

#[test]
fn no_name_touches_the_frame_or_focus_ring_of_any_item_whichever_has_it() {
    for mode in [Mode::Light, Mode::Dark] {
        let style = ChartStyle::from_tokens(&tokens(mode));
        let points: Vec<Item<'_>> =
            (0..8).map(|i| Item { label: "A point name", start: 2030.0 + f64::from(i) * 4.0, end: None }).collect();
        let bars = [
            Item { label: "Bar", start: 2031.0, end: Some(2050.0) },
            Item { label: "Tight", start: 2051.0, end: Some(2051.3) },
        ];
        let rows = [Row { label: "one", items: &points }, Row { label: "two", items: &bars }];
        let timeline = Timeline::new(&rows).labelled();
        with_painter(|p| {
            let layout = timeline.layout(p, rect(), &style);
            let places = timeline.label_places(p, &layout, &style);
            assert!(!places.is_empty());
            let reach = style.frame_reach();
            for place in &places {
                for e in timeline.entries() {
                    let item = timeline.item_rect(&layout, &style, e.index).unwrap();
                    // A name inside its own bar is within the bar, which the frame lies outside of.
                    if place.inside && place.index == e.index {
                        assert!(item.contains_rect(place.rect));
                        continue;
                    }
                    if place.inside && e.end.is_some() {
                        continue;
                    }
                    assert!(
                        !place.rect.intersects(item.expand(reach)),
                        "{place:?} touches the frame of {e:?} ({item:?})"
                    );
                }
            }
        });
    }
}

#[test]
fn a_name_with_no_room_whole_is_shortened_with_an_ellipsis_to_the_room_there_is_and_more_names_are_drawn() {
    for mode in [Mode::Light, Mode::Dark] {
        let style = ChartStyle::from_tokens(&tokens(mode));
        let long = [
            "State Pension age, reached on a date",
            "A former employer pension starts",
            "A workplace pension starts",
            "Another long name for an entry",
            "The last long name in the row",
        ];
        let items: Vec<Item<'_>> = long
            .iter()
            .enumerate()
            .map(|(i, label)| Item { label, start: 2030.0 + i as f64 * 3.0, end: None })
            .collect();
        let rows = [Row { label: "one", items: &items }];
        let timeline = Timeline::new(&rows).labelled();
        with_painter(|p| {
            let layout = timeline.layout(p, rect(), &style);
            let places = timeline.label_places(p, &layout, &style);
            let whole = places.iter().filter(|l| !l.shortened).count();
            assert!(places.len() > whole, "some names are shortened, so more are drawn than whole ones: {places:?}");
            for (i, a) in places.iter().enumerate() {
                if a.shortened {
                    let full = items[a.index].label;
                    assert!(a.text.ends_with('\u{2026}') && a.text.chars().count() < full.chars().count());
                    assert!(full.starts_with(a.text.trim_end_matches('\u{2026}')), "a start of the name: {}", a.text);
                    let at = timeline.item_rect(&layout, &style, a.index).unwrap();
                    assert!(a.rect.width() < layout.plot.width() - at.width(), "narrower than the room");
                }
                assert!(layout.plot.contains_rect(a.rect));
                for b in &places[i + 1..] {
                    assert!(!a.rect.intersects(b.rect), "{a:?} overlaps {b:?}");
                }
                for e in timeline.entries() {
                    let item = timeline.item_rect(&layout, &style, e.index).unwrap();
                    assert!(!a.rect.intersects(item.expand(style.frame_reach())), "{a:?} touches {e:?}");
                }
            }
            timeline.paint(p, rect(), &style, &|v| format!("{v}"), Some(0));
        });
    }
}

/// The distance between two rects: nothing when they touch or overlap.
fn apart(a: Rect, b: Rect) -> f32 {
    let dx = (a.left() - b.right()).max(b.left() - a.right()).max(0.0);
    let dy = (a.top() - b.bottom()).max(b.top() - a.bottom()).max(0.0);
    dx.hypot(dy)
}

#[test]
fn a_name_beside_an_item_is_nearer_to_it_than_to_any_other_and_one_marker_position_carries_one_name() {
    for mode in [Mode::Light, Mode::Dark] {
        let style = ChartStyle::from_tokens(&tokens(mode));
        let names = [
            "Retires",
            "State Pension age, reached on a date",
            "A former employer pension starts",
            "State Pension starts, a long name",
            "75th birthday, pension tax relief ends",
            "Death, at the life expectancy set",
        ];
        // Two share a month, as a milestone and an entitlement can.
        let at = [2028.2, 2035.2, 2035.2, 2037.7, 2043.2, 2060.2];
        let items: Vec<Item<'_>> =
            names.iter().zip(at).map(|(label, start)| Item { label, start, end: None }).collect();
        let more: Vec<Item<'_>> = (0..6)
            .map(|i| Item { label: "Another long name here", start: 2030.0 + f64::from(i) * 2.5, end: None })
            .collect();
        let rows = [Row { label: "one", items: &items }, Row { label: "two", items: &more }];
        let timeline = Timeline::new(&rows).labelled();
        with_painter(|p| {
            let layout = timeline.layout(p, rect(), &style);
            let places = timeline.label_places(p, &layout, &style);
            assert!(places.len() > 3, "{places:?}");
            let entries = timeline.entries();
            let item = |i: usize| timeline.item_rect(&layout, &style, i).unwrap();
            for place in places.iter().filter(|l| !l.inside) {
                let own = item(place.index);
                let row = entries[place.index].row;
                let to_own = apart(place.rect, own);
                for e in entries.iter().filter(|e| e.row == row && e.index != place.index) {
                    let other = item(e.index);
                    // An item at the same marker position as its own is not another position.
                    if other.intersects(own) {
                        continue;
                    }
                    assert!(to_own < apart(place.rect, other), "{place:?} is nearer {e:?} than its own item");
                }
                // One name at a marker position.
                for q in places.iter().filter(|q| !q.inside && q.index != place.index) {
                    assert!(!item(q.index).intersects(own), "{place:?} and {q:?} share a marker position");
                }
            }
        });
    }
}
