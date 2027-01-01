//! The marks over a series chart (#535): below-zero stacks, the line over the stacks, the divider, event marks, stages,
//! rows under the axis and periods spaced by date. Each lands where it says, takes the room it needs, and holds its
//! contrast in every built-in theme.

use craft_theme::{Appearance, Contrast, Mode, Rgba, Size, TextSize, builtins, resolve};
use egui::epaint::ClippedShape;
use egui::epaint::ColorMode;
use egui::{Context, LayerId, Painter, RawInput, Rect, Shape, pos2};
use retirecraft_charts::{
    AxisRow, ChartStyle, Divider, EventMark, LINE_CONTRAST, Line, Overlay, Overline, Palette, Series, StackedArea,
    StackedBar, Stage, column_span, columns, fill_backdrops, least_contrast,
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
    let area = painted(|p| {
        StackedArea::new(&names, &crossing).paint(p, rect(), &style, &fmt, None);
    });
    let flat_area = painted(|p| {
        StackedArea::new(&names, &above).paint(p, rect(), &style, &fmt, None);
    });
    assert!(rule(&area) && !rule(&flat_area), "an area marks zero the same way");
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
        assert_eq!(staged.readout(1).unwrap().stages, ["Working"]);
        assert_eq!(staged.readout(2).unwrap().stages, ["Retired"]);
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

/// Monthly for a year, then yearly to 30 years: the first year's bars crowd, the rest have room.
fn monthly_then_yearly() -> Vec<f64> {
    (0..12).map(f64::from).chain((1..=30).map(|y| f64::from(y) * 12.0)).collect()
}

#[test]
fn bars_placed_by_date_stand_on_their_own_dates_and_keep_a_width_where_there_is_room() {
    let places = monthly_then_yearly();
    let n = places.len();
    let names = labels(n);
    let values = vec![1.0; n];
    let series = [Series { label: "s", values: &values }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let least = style.min_bar_width;
    assert!(least > 0.0, "the style has a least width");
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series).places(&places).layout(p, rect(), &style, &fmt);
        let spans = columns(&layout, &style);
        assert_eq!(spans.len(), n);
        for (i, &(l, r)) in spans.iter().enumerate() {
            let middle = (l + r) / 2.0;
            assert!((middle - layout.x(i)).abs() < 1e-3, "column {i} is centred on its own x");
            assert_eq!(layout.index_at(middle), Some(i), "a press on column {i} picks its own period");
            assert!(r > l, "column {i} has a width");
            assert!(l >= layout.plot.left() - 1e-3 && r <= layout.plot.right() + 1e-3, "column {i} is in the plot");
        }
        for (i, w) in spans.windows(2).enumerate() {
            let gap = layout.x(i + 1) - layout.x(i);
            if gap > least + style.grid_width {
                assert!(w[0].1 <= w[1].0 + 1e-3, "columns {i} and {} with room do not overlap", i + 1);
            }
        }
        // Where both neighbours leave room, a column is at least the least width.
        for (i, &(l, r)) in spans.iter().enumerate().take(n - 1).skip(1) {
            let room = (layout.x(i) - layout.x(i - 1)).min(layout.x(i + 1) - layout.x(i));
            if room >= least + style.grid_width {
                assert!(r - l >= least - 1e-3, "column {i}, with room, is at least the least width: {}", r - l);
            }
        }
        let (ll, lr) = spans[n - 1];
        let (sl, sr) = layout.slot(n - 1);
        assert!(lr - ll >= (sr - sl).min(least) - 1e-3, "the last column has its own room");
        // The crowded months are narrower than the years, not moved.
        assert!(spans[5].1 - spans[5].0 < spans[20].1 - spans[20].0, "crowded columns are narrower");
    });
}

#[test]
fn a_bar_placed_by_date_is_raised_to_the_least_width_wherever_its_neighbours_leave_room() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let least = style.min_bar_width;
    // From roomy to crowded, so some spacing lies just above the least width.
    for n in (10..=200u32).step_by(3) {
        let places: Vec<f64> = (0..n).map(f64::from).collect();
        let n = places.len();
        let names = labels(n);
        let values = vec![1.0; n];
        let series = [Series { label: "s", values: &values }];
        with_painter(|p| {
            let layout = StackedBar::new(&names, &series).places(&places).layout(p, rect(), &style, &fmt);
            let spans = columns(&layout, &style);
            for i in 1..n - 1 {
                let room = (layout.x(i) - layout.x(i - 1)).min(layout.x(i + 1) - layout.x(i));
                let (l, r) = spans[i];
                if room >= least + style.grid_width {
                    assert!(r - l >= least - 1e-3, "{n} bars: column {i} with room is {} wide", r - l);
                }
                assert!(r <= spans[i + 1].0 + 1e-3 || room < least + style.grid_width, "{n} bars: {i} overlaps");
            }
        });
    }
}

#[test]
fn hundreds_of_bars_placed_by_date_each_keep_a_width_and_stay_in_the_plot() {
    let places: Vec<f64> = (0..300).map(f64::from).collect();
    let names = labels(300);
    let values = vec![1.0; 300];
    let series = [Series { label: "s", values: &values }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let narrow = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0));
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series).places(&places).layout(p, narrow, &style, &fmt);
        for (i, (l, r)) in columns(&layout, &style).into_iter().enumerate() {
            assert!(r - l >= style.grid_width - 1e-3, "column {i} is at least a hairline wide: {}", r - l);
            assert!(((l + r) / 2.0 - layout.x(i)).abs() < 1e-3, "column {i} is on its x");
            assert!(l >= layout.plot.left() - 1e-3 && r <= layout.plot.right() + 1e-3, "column {i} is in the plot");
        }
    });
}

#[test]
fn evenly_spaced_bars_keep_their_gap() {
    let names = labels(60);
    let values = vec![1.0; 60];
    let series = [Series { label: "s", values: &values }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let narrow = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0));
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series).layout(p, narrow, &style, &fmt);
        let spans = columns(&layout, &style);
        for (i, w) in spans.windows(2).enumerate() {
            let (sl, sr) = layout.slot(i);
            let kept = style.gap.min((sr - sl) / 2.0);
            assert!(w[1].0 - w[0].1 >= kept - 1e-3, "bars {i} and {} keep their gap: {}", i + 1, w[1].0 - w[0].1);
        }
    });
}

#[test]
fn a_column_placed_by_date_is_centred_on_its_x_not_on_its_slot() {
    let places = [0.0, 2.0, 26.0];
    let values = [1.0, 2.0, 3.0];
    let series = [Series { label: "s", values: &values }];
    let names = labels(3);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series).places(&places).layout(p, rect(), &style, &fmt);
        let (l, r) = column_span(&layout, 1, &style);
        let (sl, sr) = layout.slot(1);
        assert!(((l + r) / 2.0 - layout.x(1)).abs() < 0.5, "on its x: {l}..{r}, x {}", layout.x(1));
        assert!(((sl + sr) / 2.0 - layout.x(1)).abs() > 5.0, "which is not its slot's middle");
    });
}

#[test]
fn many_marks_in_one_period_keep_the_plot_and_the_rest_go_in_a_box_that_counts_them() {
    let names = labels(4);
    let values = [1.0; 4];
    let series = [Series { label: "s", values: &values }];
    let labels_of: Vec<String> = (0..10).map(|i| format!("Event {i}")).collect();
    let events: Vec<EventMark<'_>> = labels_of.iter().map(|l| EventMark { period: 2, label: l }).collect();
    let overlay = Overlay { events: &events, ..Overlay::default() };
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let small = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 200.0));
    with_painter(|p| {
        let bare = StackedBar::new(&names, &series).layout(p, small, &style, &fmt);
        let chart = StackedBar::new(&names, &series).overlay(overlay);
        let layout = chart.layout(p, small, &style, &fmt);
        assert!(layout.plot.height() >= bare.plot.height() * 0.5, "the plot keeps most of its height");
        let shown: Vec<usize> = (0..10).filter(|k| layout.marks[*k].is_positive()).collect();
        assert!(shown.len() < 10, "not every mark has a box of its own");
        assert_eq!(layout.more.len(), 1, "one box gathers the rest");
        let more = &layout.more[0];
        assert_eq!(more.period, 2);
        let mut all: Vec<usize> = shown.iter().copied().chain(more.hidden.iter().copied()).collect();
        all.sort_unstable();
        assert_eq!(all, (0..10).collect::<Vec<_>>(), "each mark is shown or gathered, once");
        for r in shown.iter().map(|k| layout.marks[*k]).chain([more.rect]) {
            assert!(small.contains_rect(r) && r.bottom() <= layout.plot.top(), "{r:?} above the plot, in the chart");
        }
        assert_eq!(chart.readout(2).unwrap().events.len(), 10, "the readout lists every mark");
        // A chart with no room for a plot draws no mark and gives no place for one.
        let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(30.0, 30.0));
        let none = chart.layout(p, tiny, &style, &fmt);
        assert!(none.marks.iter().all(|r| !r.is_positive()) && none.more.is_empty(), "{:?}", none.marks);
    });
}

/// The boxes drawn above the plot among `shapes`, each with the text drawn in it, in reading order.
fn boxes(shapes: &[Shape], surface: egui::Color32) -> Vec<(Rect, String)> {
    let mut found: Vec<(Rect, String)> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.fill == surface => Some(r.rect),
            _ => None,
        })
        .map(|rect| {
            let text = shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Text(t) if rect.contains(t.visual_bounding_rect().center()) => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("|");
            (rect, text)
        })
        .collect();
    found.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()).then(a.0.top().total_cmp(&b.0.top())));
    found
}

#[test]
fn the_boxes_drawn_are_the_marks_the_layout_gives_one_for_one() {
    let names = labels(4);
    let values = [1.0; 4];
    let series = [Series { label: "s", values: &values }];
    let labels_of: Vec<String> = (0..10).map(|i| format!("Event {i}")).collect();
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let mut inside = 0;
    for height in [60.0, 80.0, 100.0, 120.0, 200.0, 300.0, 500.0] {
        for count in [1, 3, 10] {
            let events: Vec<EventMark<'_>> =
                labels_of.iter().take(count).map(|l| EventMark { period: 2, label: l }).collect();
            let divider = Divider { at: 1, label: "Today" };
            let overlay = Overlay { events: &events, divider: Some(divider), ..Overlay::default() };
            let chart = StackedBar::new(&names, &series).overlay(overlay);
            let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, height));
            let mut layout = None;
            let shapes = painted(|p| layout = Some(chart.paint(p, area, &style, &fmt, None)));
            let layout = layout.unwrap();
            let mut given: Vec<(Rect, String)> = layout
                .marks
                .iter()
                .zip(&labels_of)
                .filter(|(r, _)| r.is_positive())
                .map(|(r, l)| (*r, l.clone()))
                .chain(layout.more.iter().map(|m| (m.rect, format!("+{}", m.hidden.len()))))
                .collect();
            given.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()).then(a.0.top().total_cmp(&b.0.top())));
            let (named, drawn): (Vec<_>, Vec<_>) =
                boxes(&shapes, style.surface).into_iter().partition(|b| b.1 == "Today");
            assert_eq!(drawn, given, "{count} marks in {height} px: drawn as placed");
            if layout.plot.is_positive() {
                assert!(texts(&shapes).iter().any(|t| t == "Today"), "the divider is named in {height} px");
            }
            // With no row free the label sits in the plot, on the surface, whose contrast its text holds.
            let label = shapes.iter().find_map(|s| match s {
                Shape::Text(t) if t.galley.text() == "Today" => Some(Rect::from_min_size(t.pos, t.galley.size())),
                _ => None,
            });
            if let Some(label) = label.filter(|l| l.center().y > layout.plot.top()) {
                inside += 1;
                assert!(named.iter().any(|b| b.0.contains_rect(label)), "the label in the plot is on the surface");
            }
        }
    }
    assert!(inside > 0, "some height leaves the divider no row");
}

#[test]
fn a_mark_at_either_end_stays_inside_the_plot() {
    let names = labels(6);
    let values = [1.0; 6];
    let series = [Series { label: "s", values: &values }];
    let events = [
        EventMark { period: 0, label: "A long label at the very first period" },
        EventMark { period: 5, label: "A long label at the very last period" },
    ];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series)
            .overlay(Overlay { events: &events, ..Overlay::default() })
            .layout(p, rect(), &style, &fmt);
        for r in &layout.marks {
            assert!(r.left() >= layout.plot.left() - 1e-3 && r.right() <= layout.plot.right() + 1e-3, "{r:?}");
        }
    });
}

/// The circles among `shapes` drawn as outlines in `colour`, and those filled with it.
fn circles(shapes: &[Shape], colour: egui::Color32) -> (usize, usize) {
    let mut out = (0, 0);
    for s in shapes {
        if let Shape::Circle(c) = s {
            if c.fill == egui::Color32::TRANSPARENT && c.stroke.color == colour {
                out.0 += 1;
            } else if c.fill == colour {
                out.1 += 1;
            }
        }
    }
    out
}

/// The closed shapes among `shapes` drawn as outlines in `colour`, and those filled with it.
fn outlined_paths(shapes: &[Shape], colour: egui::Color32) -> (usize, usize) {
    let mut out = (0, 0);
    for s in shapes {
        if let Shape::Path(path) = s {
            let edge = matches!(path.stroke.color, ColorMode::Solid(c) if c == colour) && path.stroke.width > 0.0;
            if path.closed && path.fill == egui::Color32::TRANSPARENT && edge {
                out.0 += 1;
            } else if path.closed && path.fill == colour {
                out.1 += 1;
            }
        }
    }
    out
}

#[test]
fn recorded_points_are_outlined_and_recorded_areas_hollow() {
    let names = labels(4);
    let series = [Series { label: "savings", values: &SAVINGS }, Series { label: "home", values: &HOME }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let overlay = Overlay { divider: Some(Divider { at: 2, label: "Today" }), ..Overlay::default() };
    // The line chart: the first series has circles.
    let line = painted(|p| {
        Line::new(&names, &series).overlay(overlay).paint(p, rect(), &style, &fmt, None);
    });
    let (outlined, filled) = circles(&line, style.line(0));
    // The legend's swatch is a filled circle too.
    assert_eq!(outlined, 2, "two recorded points outlined");
    assert!(filled >= 2, "two projected points filled");
    // The line over the bars: diamonds.
    let bars = painted(|p| {
        StackedBar::new(&names, &series).overline(Overline::Total("net worth")).overlay(overlay).paint(
            p,
            rect(),
            &style,
            &fmt,
            None,
        );
    });
    let (outlined, filled) = outlined_paths(&bars, style.overline);
    assert_eq!(outlined, 2, "the line's recorded markers are outlined");
    assert!(filled >= 2, "and its projected ones filled");
    // The area: segments wholly before the divider lose their fill.
    let area = StackedArea::new(&names, &series);
    let all = fills(&painted(|p| {
        area.paint(p, rect(), &style, &fmt, None);
    }));
    let split = fills(&painted(|p| {
        area.overlay(overlay).paint(p, rect(), &style, &fmt, None);
    }));
    assert!(split < all, "a recorded stretch of the area is hollow: {split} fills against {all}");
}

#[test]
fn each_stage_is_a_strip_with_its_label_and_overlapping_stages_take_their_own_lanes() {
    let names = labels(6);
    let values = [1.0; 6];
    let series = [Series { label: "s", values: &values }];
    let stages = [
        Stage { label: "Working", first: 0, last: 3 },
        Stage { label: "Part-time", first: 2, last: 5 },
        Stage { label: "Retired", first: 4, last: 5 },
    ];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let chart = Line::new(&names, &series).overlay(Overlay { stages: &stages, ..Overlay::default() });
    let shapes = painted(|p| {
        chart.paint(p, rect(), &style, &fmt, None);
    });
    let shown = texts(&shapes);
    for label in ["Working", "Part-time", "Retired"] {
        assert!(shown.iter().any(|t| t == label), "the stage {label} is labelled: {shown:?}");
    }
    let mut strips: Vec<Rect> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.stroke.color == style.rule && r.stroke.width > 0.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    strips.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(strips.len(), 3, "a strip for each stage: {strips:?}");
    for a in 0..3 {
        for b in (a + 1)..3 {
            assert!(
                !strips[a].intersects(strips[b])
                    || strips[a].shrink(1.0).intersect(strips[b].shrink(1.0)).area() <= 0.0,
                "strips {a} and {b} overlap"
            );
        }
    }
    assert_eq!(chart.readout(2).unwrap().stages, ["Working", "Part-time"], "the readout names every stage there");
    assert_eq!(chart.readout(5).unwrap().stages, ["Part-time", "Retired"]);
}

#[test]
fn markers_are_thinned_only_where_points_crowd() {
    // Two points a day apart, then a year apart: the yearly points keep their markers.
    let places: Vec<f64> = [0.0, 0.03].into_iter().chain((1..20).map(f64::from)).collect();
    let n = places.len();
    let names = labels(n);
    let values: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let series = [Series { label: "s", values: &values }];
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let line = Line::new(&names, &series).places(&places);
        let layout = line.layout(p, rect(), &style, &fmt);
        let marked = line.marked(&layout, &style, 0);
        assert!((2..n).all(|i| marked.contains(&i)), "every yearly point keeps its marker: {marked:?}");
        assert!(!marked.contains(&1), "the crowded one gives way");
    });
}

#[test]
fn a_line_chart_draws_the_zero_rule_only_when_asked() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let names = labels(4);
    let rule = |shapes: &[Shape]| {
        shapes.iter().any(|s| {
            matches!(s, Shape::LineSegment { points, stroke } if stroke.color == style.rule
            && (points[0].y - points[1].y).abs() < 1e-3 && (points[1].x - points[0].x) > 500.0)
        })
    };
    let series = [Series { label: "savings", values: &SAVINGS }, Series { label: "debt", values: &DEBT }];
    let plain = painted(|p| {
        Line::new(&names, &series).paint(p, rect(), &style, &fmt, None);
    });
    let zero = painted(|p| {
        Line::new(&names, &series).zero_line(true).paint(p, rect(), &style, &fmt, None);
    });
    assert!(!rule(&plain), "by default a line chart draws no rule at zero");
    assert!(rule(&zero), "asked to, it draws one across the plot");
}
