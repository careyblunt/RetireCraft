//! The stacked area, stacked bar, line and histogram: stacks add up, layouts are monotone and invert, and any input
//! paints without panicking.

use craft_theme::{Appearance, Contrast, Mode, Size, TextSize, builtins, resolve};
use egui::{Context, LayerId, Painter, RawInput, Rect, pos2};
use retirecraft_charts::{
    ChartStyle, Histogram, Line, PlotLayout, Series, StackedArea, StackedBar, bin_values, column_span, stack_at,
};

pub fn tokens(mode: Mode) -> craft_theme::Tokens {
    let appearance = Appearance {
        mode,
        contrast: Contrast::Standard,
        size: Size::Compact,
        text_size: TextSize::Small,
        reduced_motion: false,
    };
    let theme = builtins().iter().find(|t| t.id.as_str() == craft_theme::SUITE_DEFAULT).unwrap();
    resolve(theme, appearance, None).tokens
}

/// Runs `f` with a painter inside one egui pass, where fonts can measure text.
pub fn with_painter(f: impl FnOnce(&Painter)) {
    let ctx = Context::default();
    let mut f = Some(f);
    let mut output = ctx.run_pass(RawInput::default(), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), Rect::EVERYTHING);
        if let Some(f) = f.take() {
            f(&painter);
        }
    });
    output.textures_delta.clear();
}

fn labels(n: usize) -> Vec<String> {
    (0..n).map(|i| (2026 + i).to_string()).collect()
}

const A: [f64; 6] = [5.0, 3.0, -2.0, 4.0, 0.0, 7.0];
const B: [f64; 6] = [1.0, -4.0, 6.0, f64::NAN, 2.0, -1.0];
const C: [f64; 4] = [2.0, 2.0, 2.0, 2.0];

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 320.0))
}

#[test]
fn a_stack_adds_up_to_the_total_and_the_positive_and_negative_piles_start_at_zero() {
    let series =
        [Series { label: "a", values: &A }, Series { label: "b", values: &B }, Series { label: "c", values: &C }];
    let names = labels(6);
    let chart = StackedBar::new(&names, &series);
    for index in 0..6 {
        let slices = stack_at(&series, index);
        let readout = chart.readout(index).unwrap();
        let net: f64 = slices
            .iter()
            .zip(&series)
            .map(|(slice, s)| {
                let length = slice.high - slice.low;
                assert!(length >= 0.0);
                match s.at(index) {
                    Some(v) => {
                        assert!((length - v.abs()).abs() < 1e-9, "a slice is as long as its value");
                        if v < 0.0 { -length } else { length }
                    }
                    None => {
                        assert_eq!(length, 0.0, "a missing value takes no room");
                        0.0
                    }
                }
            })
            .sum();
        assert!((net - readout.total.unwrap()).abs() < 1e-9, "slices sum to the total at {index}");
        let positive_top = slices.iter().map(|s| s.high).fold(0.0, f64::max);
        let (low, high) = chart.range();
        assert!(low <= 0.0 && high >= positive_top, "the axis covers every stack and zero");
    }
}

#[test]
fn the_table_has_a_row_per_period_and_a_value_per_series_and_missing_values_stay_missing() {
    let series = [Series { label: "a", values: &A }, Series { label: "b", values: &B }];
    let names = labels(6);
    let table = StackedArea::new(&names, &series).table();
    assert_eq!(table.rows.len(), 6);
    assert_eq!(table.columns, ["a", "b"]);
    assert!(table.rows.iter().all(|r| r.values.len() == 2));
    assert_eq!(table.rows.get(3).unwrap().values.get(1), Some(&None), "NaN is missing, not zero");
    let summary = StackedArea::new(&names, &series).summary();
    let a = summary.series.first().unwrap().stats;
    assert_eq!(a.highest.unwrap().index, 5);
    assert_eq!(a.lowest.unwrap().index, 2);
    assert!(summary.total.is_some());
    assert!(Line::new(&names, &series).summary().total.is_none(), "lines have no total");
}

fn check_layout(layout: &PlotLayout, periods: usize) {
    let xs: Vec<f32> = (0..periods).map(|i| layout.x(i)).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "x rises with the period: {xs:?}");
    assert!(xs.iter().all(|x| *x >= layout.plot.left() && *x <= layout.plot.right()));
    for i in 0..periods {
        assert_eq!(layout.index_at(layout.x(i)), Some(i), "an index comes back from its x");
        let (l, r) = layout.slot(i);
        assert!(l <= layout.x(i) && layout.x(i) <= r);
    }
    assert!(layout.y(layout.low) > layout.y(layout.high), "a larger value is higher");
    let v = 0.37 * (layout.high - layout.low) + layout.low;
    assert!((layout.value_at(layout.y(v)) - v).abs() < 1e-3 * (layout.high - layout.low).abs());
}

#[test]
fn every_series_chart_maps_periods_to_x_in_order_and_back() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let series = [Series { label: "a", values: &A }, Series { label: "b", values: &B }];
    let names = labels(6);
    let counts = [1.0, 4.0, 9.0, 4.0, 2.0];
    let edges = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0];
    with_painter(|p| {
        let fmt = |v: f64| format!("{v:.0}");
        let r = rect();
        let layouts = [
            StackedArea::new(&names, &series).layout(p, r, &style, &fmt),
            StackedBar::new(&names, &series).layout(p, r, &style, &fmt),
            Line::new(&names, &series).layout(p, r, &style, &fmt),
        ];
        for l in &layouts {
            assert!(r.contains_rect(l.plot), "{:?} in {r:?}", l.plot);
            check_layout(l, 6);
        }
        assert!(layouts[1].slots && !layouts[0].slots);
        let h = Histogram::new(&edges, &counts).layout(p, r, &style, &fmt);
        check_layout(&h, 5);
    });
}

#[test]
fn binning_keeps_every_usable_value_and_the_shares_sum_to_one() {
    let values = [1.0, 2.0, 2.5, 9.0, f64::NAN, f64::INFINITY, 4.0, 4.0];
    let binned = bin_values(&values, 4);
    assert_eq!(binned.counts.iter().sum::<f64>(), 6.0, "NaN and infinity are left out");
    assert_eq!(binned.edges.len(), binned.counts.len() + 1);
    assert!(binned.edges.windows(2).all(|w| w[0] < w[1]));
    let h = Histogram::new(&binned.edges, &binned.counts);
    let shares: f64 = h.table().iter().filter_map(|b| b.share).sum();
    assert!((shares - 1.0).abs() < 1e-9);
    assert_eq!(h.summary().total, 6.0);
    assert!(bin_values(&[], 3).counts.is_empty());
    assert_eq!(bin_values(&[2.0, 2.0], 5).counts, [2.0], "equal values fill one bin");
}

#[test]
fn any_input_paints_without_panicking() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
    let odd = [f64::NAN, f64::INFINITY, -1.0, 1e300, 0.0, f64::NEG_INFINITY];
    let sets: Vec<(Vec<String>, Vec<Series<'_>>)> = vec![
        (vec![], vec![]),
        (labels(1), vec![Series { label: "x", values: &[5.0] }]),
        (labels(1), vec![Series { label: "x", values: &[f64::NAN] }]),
        (labels(6), vec![Series { label: "odd", values: &odd }, Series { label: "short", values: &[1.0] }]),
        (labels(3), vec![]),
        (labels(2), (0..11).map(|_| Series { label: "n", values: &[1.0, -1.0] }).collect()),
    ];
    let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
    with_painter(|p| {
        let fmt = |v: f64| format!("{v}");
        for (names, series) in &sets {
            for r in [rect(), tiny] {
                for selected in [None, Some(0), Some(99)] {
                    StackedArea::new(names, series).paint(p, r, &style, &fmt, selected);
                    StackedBar::new(names, series).paint(p, r, &style, &fmt, selected);
                    Line::new(names, series).paint(p, r, &style, &fmt, selected);
                }
            }
            assert!(StackedBar::new(names, series).readout(names.len()).is_none());
        }
        for (edges, counts) in [
            (vec![], vec![]),
            (vec![1.0], vec![]),
            (vec![0.0, 1.0], vec![f64::NAN]),
            (vec![0.0, 1.0, 2.0], vec![-3.0, 1e300, 4.0]),
        ] {
            let h = Histogram::new(&edges, &counts);
            for r in [rect(), tiny] {
                h.paint(p, r, &style, &fmt, &fmt, Some(0));
            }
            let _ = (h.table(), h.summary());
        }
    });
}

#[test]
fn a_missing_value_leaves_a_gap_in_an_area_not_a_wedge() {
    let pos = [5.0, 5.0, 5.0];
    let neg = [-3.0, f64::NAN, -3.0];
    let series = [Series { label: "pos", values: &pos }, Series { label: "neg", values: &neg }];
    let names = labels(3);
    let area = StackedArea::new(&names, &series);
    assert_eq!(area.drawn_segments(0), [0, 1]);
    assert!(area.drawn_segments(1).is_empty(), "no segment of the series with a gap reaches over it");
    assert!(area.drawn_segments(9).is_empty());
}

#[test]
fn a_point_standing_alone_on_a_crowded_line_still_gets_its_marker() {
    // 200 periods in a narrow plot: markers are thinned, but an isolated point has no line to show it.
    let values: Vec<f64> = (0..200).map(|i| if i % 7 == 3 { f64::from(i) } else { f64::NAN }).collect();
    let series = [Series { label: "s", values: &values }];
    let names = labels(200);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let line = Line::new(&names, &series);
    // The last period stands alone, though its series has a value past the last label.
    let mut long = vec![f64::NAN; 201];
    long[199] = 5.0;
    long[200] = 7.0;
    let long_series = [Series { label: "s", values: &long }];
    let lone_last = Line::new(&names, &long_series);
    with_painter(|p| {
        let small = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 200.0));
        let lone_layout = lone_last.layout(p, small, &style, &|v| format!("{v}"));
        let layout = line.layout(p, small, &style, &|v| format!("{v}"));
        let marked = line.marked(&layout, &style, 0);
        let isolated: Vec<usize> = (0..200).filter(|i| i % 7 == 3).collect();
        assert!(isolated.iter().all(|i| marked.contains(i)), "{marked:?}");
        assert!(lone_last.marked(&lone_layout, &style, 0).contains(&199), "a lone last point has its marker");
        assert!(line.marked(&layout, &style, 5).is_empty());
    });
}

#[test]
fn a_huge_bin_count_is_capped_and_whole_counts_get_whole_ticks() {
    let binned = bin_values(&[1.0, 2.0, 3.0], usize::MAX);
    assert!(binned.counts.len() <= retirecraft_charts::histogram::MAX_BINS);
    assert_eq!(binned.counts.iter().sum::<f64>(), 3.0);
    let (edges, counts) = ([0.0, 1.0, 2.0, 3.0], [1.0, 2.0, 1.0]);
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    with_painter(|p| {
        let h = Histogram::new(&edges, &counts);
        let layout = h.layout(p, rect(), &style, &|v| format!("{v}"));
        assert!(layout.ticks.iter().all(|t| t.fract() == 0.0), "{:?}", layout.ticks);
        assert!(layout.high >= 2.0);
        assert_eq!(h.readout(1).unwrap().count, 2.0);
        assert!(h.readout(3).is_none());
    });
}

#[test]
fn a_single_period_draws_a_column_narrower_than_the_plot() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let values = [425.0, 62.0];
    let series = [Series { label: "a", values: &values[..1] }, Series { label: "b", values: &values[1..] }];
    let names = labels(1);
    with_painter(|p| {
        let layout = StackedBar::new(&names, &series).layout(p, rect(), &style, &|v| format!("{v}"));
        let (left, right) = column_span(&layout, 0, &style);
        assert!(right > left, "the column is drawn: {left}..{right}");
        assert!(
            right - left < layout.plot.width() / 2.0,
            "narrower than the plot: {left}..{right} in {:?}",
            layout.plot
        );
        assert!(left > layout.plot.left() && right < layout.plot.right(), "inside the plot");
        // Many periods keep the columns they had: each its slot less the gap.
        let many = labels(40);
        let lots: Vec<f64> = (0..40).map(f64::from).collect();
        let crowded = [Series { label: "a", values: &lots }];
        let layout = StackedBar::new(&many, &crowded).layout(p, rect(), &style, &|v| format!("{v}"));
        let (l, r) = column_span(&layout, 3, &style);
        let (sl, sr) = layout.slot(3);
        assert!(r - l > (sr - sl) / 2.0, "a crowded column still fills most of its slot");
    });
}

#[test]
fn a_single_point_on_a_line_chart_stays_clear_of_the_value_axis() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let values = [420_000.0];
    let series = [Series { label: "home", values: &values }];
    let names = labels(1);
    let fmt = |v: f64| format!("£{:.0}k", v / 1000.0);
    with_painter(|p| {
        let layout = Line::new(&names, &series).layout(p, rect(), &style, &fmt);
        // The value axis's text runs from the rect's left, as wide as its widest label; the selected point's ring is
        // the widest mark on a point.
        let widest_label = layout
            .ticks
            .iter()
            .map(|t| p.layout_no_wrap(fmt(*t), style.font.clone(), style.text).size().x)
            .fold(0.0, f32::max);
        let labels_right = rect().left() + widest_label;
        let ring = style.marker_radius() + style.marker_width * 1.5;
        let x = layout.x(0);
        assert!(
            x - ring > labels_right,
            "the marker at {x} (ring {ring}) is clear of the axis text ending at {labels_right}"
        );
        assert!(x - ring > layout.plot.left() && x + ring < layout.plot.right(), "the marker is inside the plot");
        assert!(layout.low <= 0.0, "the money axis starts at zero");
    });
}

#[test]
fn a_line_with_a_fixed_range_and_a_gutter_lines_up_with_a_chart_above_it() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let values = [0.9, 0.8, 0.7];
    let series = [Series { label: "share", values: &values }];
    let names = labels(3);
    let fmt = |v: f64| format!("{:.0}%", v * 100.0);
    with_painter(|p| {
        let free = Line::new(&names, &series).layout(p, rect(), &style, &fmt);
        assert!(free.high < 1.0 + f64::EPSILON && free.low <= 0.0, "unfixed, the axis follows the values and zero");
        let wide = free.plot.left() - rect().left() + 40.0;
        let fixed =
            Line::new(&names, &series).value_range(0.0, 1.0).gutter_at_least(wide).layout(p, rect(), &style, &fmt);
        assert!((fixed.low, fixed.high) == (0.0, 1.0), "the axis is the range asked for: {fixed:?}");
        assert!(fixed.plot.left() >= rect().left() + wide - 0.01, "the plot starts no nearer than the gutter");
        assert!(fixed.plot.left() > free.plot.left(), "a wider gutter moves the plot right");
        assert_eq!(fixed.plot.right(), free.plot.right(), "the right edge is the same");
    });
}

#[test]
fn a_stepped_line_paints_with_gaps_and_a_single_point() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let names = labels(5);
    let with_gap = [1.0, 0.9, f64::NAN, 0.8, 0.8];
    let one = [1.0];
    with_painter(|p| {
        for values in [&with_gap[..], &one[..], &[]] {
            let series = [Series { label: "share", values }];
            let chart = Line::new(&names, &series).stepped().value_range(0.0, 1.0);
            chart.paint(p, rect(), &style, &|v| format!("{v}"), Some(1));
        }
    });
}
