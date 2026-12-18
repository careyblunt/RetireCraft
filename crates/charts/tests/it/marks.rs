//! The marks over a series chart (#535): below-zero stacks, the line over the stacks, the divider, event marks, stages,
//! rows under the axis and periods spaced by date. Each lands where it says, takes the room it needs, and holds its
//! contrast in every built-in theme.

use craft_theme::{Appearance, Contrast, Mode, Rgba, Size, TextSize, builtins, resolve};
use egui::epaint::ClippedShape;
use egui::{Context, LayerId, Painter, RawInput, Rect, Shape, pos2};
use retirecraft_charts::{
    AxisRow, ChartStyle, Divider, EventMark, LINE_CONTRAST, Line, Overlay, Overline, Palette, Series, StackedBar,
    Stage, column_span, fill_backdrops, least_contrast,
};

use crate::series_charts::{tokens, with_painter};

fn labels(n: usize) -> Vec<String> {
    (0..n).map(|i| (2026 + i).to_string()).collect()
}

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(810.0, 420.0))
}

fn fmt(v: f64) -> String {
    format!("{v:.0}")
}

/// The shapes `f` paints, in one egui pass.
fn painted(f: impl FnOnce(&Painter)) -> Vec<Shape> {
    let ctx = Context::default();
    let mut f = Some(f);
    let mut output = ctx.run_pass(RawInput::default(), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), Rect::EVERYTHING);
        if let Some(f) = f.take() {
            f(&painter);
        }
    });
    output.textures_delta.clear();
    output.shapes.into_iter().map(|ClippedShape { shape, .. }| shape).collect()
}

/// The filled meshes among `shapes`: the fills of bars and areas.
fn fills(shapes: &[Shape]) -> usize {
    shapes.iter().filter(|s| matches!(s, Shape::Mesh(_))).count()
}

const SAVINGS: [f64; 4] = [100.0, 120.0, 140.0, 160.0];
const HOME: [f64; 4] = [300.0, 310.0, 320.0, 330.0];
const DEBT: [f64; 4] = [-200.0, -150.0, -100.0, -50.0];

#[test]
fn a_negative_series_is_drawn_below_the_zero_line_and_the_positives_above() {
    let series = [
        Series { label: "savings", values: &SAVINGS },
        Series { label: "debt", values: &DEBT },
        Series { label: "home", values: &HOME },
    ];
    let names = labels(4);
    let chart = StackedBar::new(&names, &series);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let layout = chart.layout(p, rect(), &style, &fmt);
        assert!(layout.low < 0.0 && layout.high > 0.0, "the axis crosses zero: {}..{}", layout.low, layout.high);
        let zero = layout.y(0.0);
        assert!(layout.plot.y_range().contains(zero), "the zero line is inside the plot");
        for i in 0..4 {
            let slices = chart.slices(i);
            let debt = slices[1];
            assert!(
                layout.y(debt.high) >= zero - 1e-3 && layout.y(debt.low) > zero,
                "the debt hangs below zero at {i}"
            );
            for s in [slices[0], slices[2]] {
                assert!(
                    layout.y(s.low) <= zero + 1e-3 && layout.y(s.high) < zero,
                    "a positive rises above zero at {i}"
                );
            }
        }
    });
}

#[test]
fn the_zero_line_is_drawn_only_when_the_values_cross_zero() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let names = labels(4);
    let rule = |shapes: &[Shape]| {
        shapes.iter().any(|s| {
            matches!(s, Shape::LineSegment { points, stroke } if stroke.color == style.rule
            && (points[0].y - points[1].y).abs() < 1e-3 && (points[1].x - points[0].x) > 500.0)
        })
    };
    let crossing = [Series { label: "savings", values: &SAVINGS }, Series { label: "debt", values: &DEBT }];
    let above = [Series { label: "savings", values: &SAVINGS }];
    let with = painted(|p| {
        StackedBar::new(&names, &crossing).paint(p, rect(), &style, &fmt, None);
    });
    let without = painted(|p| {
        StackedBar::new(&names, &above).paint(p, rect(), &style, &fmt, None);
    });
    assert!(rule(&with), "a line marks zero when the bars cross it");
    assert!(!rule(&without), "and none when they don't");
}

#[test]
fn the_total_line_passes_through_each_period_s_sum_and_the_readout_has_it() {
    let series = [Series { label: "savings", values: &SAVINGS }, Series { label: "debt", values: &DEBT }];
    let names = labels(4);
    let chart = StackedBar::new(&names, &series).overline(Overline::Total("net worth"));
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let layout = chart.layout(p, rect(), &style, &fmt);
        let points = chart.overline_points(&layout);
        assert_eq!(points.len(), 4, "a point at each period");
        for (i, at) in points {
            let readout = chart.readout(i).unwrap();
            let sum = readout.total.unwrap();
            assert!((at.y - layout.y(sum)).abs() < 1e-3, "through the sum at {i}");
            assert!((at.x - layout.x(i)).abs() < 1e-3, "over its column at {i}");
            assert_eq!(readout.line.and_then(|l| l.value), Some(sum), "the readout gives the line's value");
            assert_eq!(readout.line.map(|l| l.label), Some("net worth"));
        }
    });
    let table = chart.table();
    assert_eq!(table.line.as_deref(), Some("net worth"));
    assert!(table.rows.iter().all(|r| r.line == r.total), "the table's line column is the total");
    assert!(chart.summary().line.is_some());
}

#[test]
fn a_line_of_its_own_widens_the_axis_to_reach_it() {
    let tall = [900.0, 950.0, 1000.0, 1050.0];
    let series = [Series { label: "savings", values: &SAVINGS }];
    let names = labels(4);
    let plain = StackedBar::new(&names, &series);
    let over = plain.overline(Overline::Series(Series { label: "spending and tax", values: &tall }));
    assert!(over.range().1 >= 1050.0 && plain.range().1 < 1050.0, "{:?} {:?}", over.range(), plain.range());
    assert_eq!(over.readout(2).unwrap().line.and_then(|l| l.value), Some(1000.0));
}

#[test]
fn an_event_mark_sits_over_its_period_and_two_in_one_period_do_not_overlap() {
    let series = [Series { label: "savings", values: &SAVINGS }];
    let names = labels(4);
    let events = [
        EventMark { period: 1, label: "Move house" },
        EventMark { period: 1, label: "Pay off the mortgage" },
        EventMark { period: 2, label: "A gift" },
        EventMark { period: 9, label: "Past the end" },
    ];
    let overlay = Overlay { events: &events, ..Overlay::default() };
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let bare = StackedBar::new(&names, &series).layout(p, rect(), &style, &fmt);
        let chart = StackedBar::new(&names, &series).overlay(overlay);
        let layout = chart.layout(p, rect(), &style, &fmt);
        assert!(layout.plot.top() > bare.plot.top(), "the plot makes room above it for the marks");
        assert_eq!(layout.marks.len(), events.len(), "a place for each mark, in order");
        for (k, event) in events.iter().enumerate().take(3) {
            let mark = layout.marks[k];
            let x = layout.x(event.period);
            assert!(mark.x_range().contains(x), "mark {k} is over period {}: {mark:?} and {x}", event.period);
            assert!(
                mark.bottom() <= layout.plot.top() && mark.top() >= rect().top(),
                "above the plot, inside the rect"
            );
        }
        assert!(!layout.marks[3].is_positive(), "a mark past the last period is not drawn");
        for a in 0..3 {
            for b in (a + 1)..3 {
                assert!(!layout.marks[a].intersects(layout.marks[b]), "marks {a} and {b} overlap");
            }
        }
        let readout = chart.readout(1).unwrap();
        assert_eq!(readout.events, ["Move house", "Pay off the mortgage"], "the readout lists the period's marks");
        assert!(chart.readout(0).unwrap().events.is_empty());
    });
}

#[test]
fn the_divider_draws_the_recorded_periods_hollow_and_the_readout_says_which_side() {
    let series = [Series { label: "savings", values: &SAVINGS }, Series { label: "home", values: &HOME }];
    let names = labels(4);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let overlay = Overlay { divider: Some(Divider { at: 2, label: "Today" }), ..Overlay::default() };
    let chart = StackedBar::new(&names, &series);
    let all = fills(&painted(|p| {
        chart.paint(p, rect(), &style, &fmt, None);
    }));
    let split = fills(&painted(|p| {
        chart.overlay(overlay).paint(p, rect(), &style, &fmt, None);
    }));
    // The legend's two swatches are filled either way; the bars before the divider lose theirs.
    assert!(split < all, "recorded bars are hollow: {split} fills against {all}");
    assert_eq!(all - split, 4, "two periods of two series");
    let marked = chart.overlay(overlay);
    assert_eq!(marked.readout(1).unwrap().recorded, Some(true));
    assert_eq!(marked.readout(2).unwrap().recorded, Some(false));
    assert_eq!(chart.readout(1).unwrap().recorded, None, "no divider, no side");
}

#[test]
fn stages_and_rows_under_the_axis_take_room_and_the_readout_names_the_stage() {
    let series = [Series { label: "savings", values: &SAVINGS }];
    let names = labels(4);
    let stages = [Stage { label: "Working", first: 0, last: 1 }, Stage { label: "Retired", first: 2, last: 3 }];
    let ages: Vec<String> = (60..64).map(|a| a.to_string()).collect();
    let rows = [AxisRow { label: "A person with a long name", values: &ages }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let bare = Line::new(&names, &series).layout(p, rect(), &style, &fmt);
        let staged = Line::new(&names, &series).overlay(Overlay { stages: &stages, ..Overlay::default() });
        let with_stages = staged.layout(p, rect(), &style, &fmt);
        let with_rows = Line::new(&names, &series).overlay(Overlay { rows: &rows, ..Overlay::default() }).layout(
            p,
            rect(),
            &style,
            &fmt,
        );
        assert!(with_stages.plot.bottom() < bare.plot.bottom(), "the stages take room under the plot");
        assert!(with_rows.plot.bottom() < bare.plot.bottom(), "the rows take room under the plot");
        assert!(with_rows.plot.left() > bare.plot.left(), "the gutter widens to hold a row's name");
        assert_eq!(staged.readout(1).unwrap().stage, Some("Working"));
        assert_eq!(staged.readout(2).unwrap().stage, Some("Retired"));
    });
    let overlay = Overlay { stages: &stages, rows: &rows, ..Overlay::default() };
    assert_eq!(overlay.row_at(0, 3), Some("63"));
    assert_eq!(overlay.row_at(0, 9), None);
}

#[test]
fn periods_spaced_by_date_lie_apart_as_their_dates_do_and_still_map_back() {
    // Two months, then two years.
    let places = [0.0, 2.0, 26.0];
    let values = [1.0, 2.0, 3.0];
    let series = [Series { label: "savings", values: &values }];
    let names = labels(3);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let line = Line::new(&names, &series).places(&places).layout(p, rect(), &style, &fmt);
        let bars = StackedBar::new(&names, &series).places(&places).layout(p, rect(), &style, &fmt);
        let even = Line::new(&names, &series).layout(p, rect(), &style, &fmt);
        for layout in [&line, &bars] {
            let (a, b, c) = (layout.x(0), layout.x(1), layout.x(2));
            assert!(c - b > (b - a) * 5.0, "two years lie further apart than two months: {a} {b} {c}");
            for i in 0..3 {
                assert_eq!(layout.index_at(layout.x(i)), Some(i), "an index comes back from its x");
                let (l, r) = layout.slot(i);
                assert!(l <= layout.x(i) && layout.x(i) <= r && l >= layout.plot.left() && r <= layout.plot.right());
            }
        }
        for i in 0..3 {
            let (l, r) = column_span(&bars, i, &style);
            let (sl, sr) = bars.slot(i);
            assert!(r > l && l >= sl && r <= sr, "column {i} is drawn inside its slot");
        }
        let (a, b, c) = (even.x(0), even.x(1), even.x(2));
        assert!(((c - b) - (b - a)).abs() < 1e-3, "without places the periods are even");
    });
    // Places that do not rise, or are too few, space the periods evenly.
    with_painter(|p| {
        for bad in [&[0.0, 0.0, 1.0][..], &[2.0, 1.0, 0.0][..], &[0.0, f64::NAN, 2.0][..], &[0.0, 1.0][..]] {
            let layout = Line::new(&names, &series).places(bad).layout(p, rect(), &style, &fmt);
            let (a, b, c) = (layout.x(0), layout.x(1), layout.x(2));
            assert!(((c - b) - (b - a)).abs() < 1e-3, "{bad:?} falls back to even spacing");
        }
    });
}

#[test]
fn any_marks_paint_without_panicking() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
    let values = [1.0, -2.0, f64::NAN];
    let series = [Series { label: "s", values: &values }];
    let short: Vec<String> = vec!["1".to_owned()];
    let events = [EventMark { period: 0, label: "" }, EventMark { period: usize::MAX, label: "far" }];
    let stages = [Stage { label: "backwards", first: 2, last: 0 }, Stage { label: "wide", first: 0, last: 99 }];
    let rows = [AxisRow { label: "row", values: &short }];
    let overlays = [
        Overlay::default(),
        Overlay { divider: Some(Divider { at: 0, label: "" }), events: &events, stages: &stages, rows: &rows },
        Overlay { divider: Some(Divider { at: 99, label: "far" }), ..Overlay::default() },
    ];
    let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
    let places = [f64::INFINITY, 0.0, 1.0];
    with_painter(|p| {
        for n in [0, 1, 3] {
            let names = labels(n);
            for overlay in overlays {
                for r in [rect(), tiny] {
                    for selected in [None, Some(0), Some(99)] {
                        let over = Overline::Series(series[0]);
                        StackedBar::new(&names, &series)
                            .overlay(overlay)
                            .overline(over)
                            .places(&places)
                            .paint(p, r, &style, &fmt, selected);
                        Line::new(&names, &series).overlay(overlay).places(&places).paint(p, r, &style, &fmt, selected);
                    }
                }
            }
        }
    });
}

fn rgba(c: egui::Color32) -> Rgba {
    Rgba(c.to_srgba_unmultiplied())
}

#[test]
fn the_new_marks_hold_their_contrast_over_every_fill_in_every_built_in_theme() {
    let mut failures = Vec::new();
    for theme in builtins() {
        for mode in [Mode::Light, Mode::Dark] {
            for contrast in [Contrast::Standard, Contrast::High] {
                let appearance = Appearance {
                    mode,
                    contrast,
                    size: Size::Compact,
                    text_size: TextSize::Small,
                    reduced_motion: false,
                };
                let t = resolve(theme, appearance, None).tokens;
                for palette in [Palette::Data, Palette::Accent] {
                    for (name, surface) in
                        [("background", t.color.surface.background), ("panel", t.color.surface.panel)]
                    {
                        let style = ChartStyle::on_surface_in(&t, surface, palette);
                        let fills: Vec<Rgba> = style.fills.iter().copied().map(rgba).collect();
                        let under = fill_backdrops(surface, &fills);
                        for (what, mark) in [("line over the bars", style.overline), ("rule", style.rule)] {
                            let least = least_contrast(rgba(mark), &under);
                            if least < LINE_CONTRAST {
                                failures.push(format!(
                                    "{} {mode:?} {contrast:?} {palette:?} on {name}: {what} {least:.2}",
                                    theme.id.as_str()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "marks below the minimum:\n{}", failures.join("\n"));
}

/// The texts among `shapes`.
fn texts(shapes: &[Shape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn labels_spaced_by_date_are_each_drawn_where_they_fit_and_the_rows_under_them_follow() {
    // A month after the first, then a year apart: only the crowded second label gives way.
    let places: Vec<f64> = [0.0, 1.0].into_iter().chain((1..11).map(|y| f64::from(y) * 12.0)).collect();
    let names: Vec<String> = (0..12).map(|i| format!("P{i}")).collect();
    let ages: Vec<String> = (0..12).map(|i| format!("A{i}")).collect();
    let values = vec![1.0; 12];
    let series = [Series { label: "s", values: &values }];
    let rows = [AxisRow { label: "Row", values: &ages }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let shown = texts(&painted(|p| {
        let overlay = Overlay { rows: &rows, ..Overlay::default() };
        StackedBar::new(&names, &series).places(&places).overlay(overlay).paint(p, rect(), &style, &fmt, None);
    }));
    let labels: Vec<&String> = names.iter().filter(|n| shown.contains(n)).collect();
    assert!(labels.len() >= 10, "every label with room is drawn: {labels:?}");
    let under: Vec<String> = names.iter().filter(|n| shown.contains(n)).map(|n| n.replace('P', "A")).collect();
    let drawn_ages: Vec<String> = ages.iter().filter(|a| shown.contains(a)).cloned().collect();
    assert_eq!(drawn_ages, under, "an age is drawn under each label drawn, and only there");
}
