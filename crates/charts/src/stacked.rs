//! Stacked area and stacked bar: series piled on one another over periods (docs/07 §11.4).
//!
//! **How a stack is made.** At each period the series are piled in order. A value at or above zero rises from the top
//! of the positive pile (which starts at zero); a negative value falls from the bottom of the negative pile (which also
//! starts at zero). So the positive slices sum to the positive total, the negative ones to the negative total, and
//! every slice sum to the period's net total. A value that is missing or not [`drawable`](crate::drawable) adds nothing.
//! A series that changes sign between two periods draws as a twisted strip in an area chart; a cash-flow view that has
//! both inflows and outflows is better as separate series.
//!
//! Like the fan, a stacked chart paints and lays out only; it has no focus, keys or accessibility node. One period
//! draws only the axes, since an area needs two points; a bar chart draws it as one bar.

use egui::epaint::PathStroke;
use egui::{Painter, Pos2, Rect, Shape, Stroke, pos2};

use crate::data::{DataTable, Readout, Series, SeriesSummary, SeriesValue, Stats, Summary};
use crate::frame::{PlotLayout, Swatch, paint_labels_at, paint_legend_with, paint_value_axis, plan_with};
use crate::marks::{Overlay, Overline};
use crate::style::{ChartStyle, dashed, fill_polygon, hatch, paint_marker_as};

/// The part of a stack one series takes at one period: from `low` to `high`, `low <= high`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    /// The slice's lower edge.
    pub low: f64,
    /// The slice's upper edge.
    pub high: f64,
}

/// Each series' slice at `index`, in series order, made as the module doc says. A series without a value at `index`
/// has an empty slice, at the top of the positive pile.
pub fn stack_at(series: &[Series<'_>], index: usize) -> Vec<Slice> {
    let (mut up, mut down) = (0.0f64, 0.0f64);
    series
        .iter()
        .map(|s| match s.at(index) {
            Some(v) if v < 0.0 => {
                let slice = Slice { low: down + v, high: down };
                down += v;
                slice
            }
            Some(v) => {
                let slice = Slice { low: up, high: up + v };
                up += v;
                slice
            }
            None => Slice { low: up, high: up },
        })
        .collect()
}

/// The stacks of every period, and the range they cover with zero.
fn stacks(series: &[Series<'_>], periods: usize) -> (Vec<Vec<Slice>>, (f64, f64)) {
    let all: Vec<Vec<Slice>> = (0..periods).map(|i| stack_at(series, i)).collect();
    let range = all.iter().flatten().fold((0.0f64, 0.0f64), |(low, high), s| (low.min(s.low), high.max(s.high)));
    (all, range)
}

macro_rules! stacked_common {
    ($name:ident, $what:literal, $slots:literal) => {
        impl<'a> $name<'a> {
            #[doc = concat!("A ", $what, " over periods named `labels`, one series each of `series`, the first at the bottom.")]
            pub fn new(labels: &'a [String], series: &'a [Series<'a>]) -> Self {
                $name { labels, series, places: &[], overlay: Overlay::default(), over: None, hidden: &[], legend: true }
            }

            /// The same chart with the legend entries at `hidden` marked hidden: each index a series', or the series'
            /// count for the line over the stacks. A hidden entry stays in the legend, its swatch emptied and crossed
            /// and its name struck through, so it is told from a shown one by more than colour. The chart draws what
            /// the series hold; a layer hidden by the app holds no values.
            #[must_use]
            pub fn hidden(mut self, hidden: &'a [usize]) -> Self {
                self.hidden = hidden;
                self
            }

            /// The same chart without its painted legend, and without the room it takes, for an app that shows the
            /// legend itself, such as one switch a layer, each with its swatch ([`crate::paint_swatch`]).
            #[must_use]
            pub fn without_legend(mut self) -> Self {
                self.legend = false;
                self
            }

            /// The same chart with each period placed at its place in `places` rather than evenly, such as months since
            /// a start, so two periods two years apart lie further apart than two a month apart
            /// ([`PlotLayout::places`]).
            #[must_use]
            pub fn places(mut self, places: &'a [f64]) -> Self {
                self.places = places;
                self
            }

            /// The same chart with `overlay`'s marks drawn over it ([`Overlay`]).
            #[must_use]
            pub fn overlay(mut self, overlay: Overlay<'a>) -> Self {
                self.overlay = overlay;
                self
            }

            /// The same chart with `line` drawn over the stacks, with its own dash and marker and a legend entry.
            #[must_use]
            pub fn overline(mut self, line: Overline<'a>) -> Self {
                self.over = Some(line);
                self
            }

            /// The number of periods.
            pub fn len(&self) -> usize {
                self.labels.len()
            }

            /// Whether there are no periods.
            pub fn is_empty(&self) -> bool {
                self.labels.is_empty()
            }

            /// The value of the line over the stacks at period `index`.
            pub fn line_at(&self, index: usize) -> Option<f64> {
                self.over.and_then(|o| o.at(self.series, index)).filter(|_| index < self.len())
            }

            /// The range the value axis covers: every stack, the line over them, and zero.
            pub fn range(&self) -> (f64, f64) {
                let (low, high) = stacks(self.series, self.len()).1;
                (0..self.len()).filter_map(|i| self.line_at(i)).fold((low, high), |(l, h), v| (l.min(v), h.max(v)))
            }

            /// Where the parts fall in `rect`, with the value axis's text written by `value_label` and measured by
            /// `painter`.
            pub fn layout(
                &self,
                painter: &Painter,
                rect: Rect,
                style: &ChartStyle,
                value_label: &dyn Fn(f64) -> String,
            ) -> PlotLayout {
                let names: Vec<&str> = if self.legend {
                    self.series.iter().map(|s| s.label).chain(self.over.map(|o| o.label())).collect()
                } else {
                    Vec::new()
                };
                let room = self.overlay.room(painter, style);
                let p = plan_with(painter, rect, style, self.range(), value_label, &names, &room);
                let mut layout = PlotLayout {
                    plot: p.plot,
                    low: p.low,
                    high: p.high,
                    ticks: p.ticks,
                    periods: self.len(),
                    slots: $slots,
                    places: self.places.to_vec(),
                    marks: Vec::new(),
                    more: Vec::new(),
                    drawn: Vec::new(),
                };
                crate::marks::fit(painter, &mut layout, style, &self.overlay);
                layout
            }

            /// Each series' slice at period `index`, in series order; empty past the last period.
            pub fn slices(&self, index: usize) -> Vec<Slice> {
                if index < self.len() { stack_at(self.series, index) } else { Vec::new() }
            }

            /// Where the line over the stacks passes in `layout`: each period with a value, and its point.
            pub fn overline_points(&self, layout: &PlotLayout) -> Vec<(usize, Pos2)> {
                (0..self.len()).filter_map(|i| self.line_at(i).map(|v| (i, pos2(layout.x(i), layout.y(v))))).collect()
            }

            /// The values at period `index`, for a readout, with what the marks say of it; `None` past the last
            /// period.
            pub fn readout(&self, index: usize) -> Option<Readout<'a>> {
                let mut readout = crate::data::readout(self.labels, self.series, index, true)?;
                let line = self.over.map(|o| SeriesValue { label: o.label(), value: self.line_at(index) });
                self.overlay.read(&mut readout, line);
                Some(readout)
            }

            /// Every value as a table, for the "show as table" view: a row for each period, a column for each series
            /// and the row's total, and the line over the stacks when there is one.
            pub fn table(&self) -> DataTable {
                let mut table = crate::data::table(self.labels, self.series, true);
                if let Some(over) = self.over {
                    table.line = Some(over.label().to_owned());
                    for (i, row) in table.rows.iter_mut().enumerate() {
                        row.line = self.line_at(i);
                    }
                }
                table
            }

            /// The chart in numbers, for the app's translated text summary.
            pub fn summary(&self) -> Summary<'a> {
                let mut summary = crate::data::summary(self.labels, self.series, true);
                summary.line = self.over.map(|o| SeriesSummary {
                    label: o.label(),
                    stats: Stats::of((0..self.len()).map(|i| self.line_at(i))),
                });
                summary
            }

            /// The frame: the axes, the period labels, the legend and the marks under the plot. `None` when the plot
            /// has no room; else the periods whose labels were drawn.
            fn frame(
                &self,
                painter: &Painter,
                layout: &PlotLayout,
                rect: Rect,
                style: &ChartStyle,
                value_label: &dyn Fn(f64) -> String,
            ) -> Option<Vec<usize>> {
                let plot = layout.plot;
                if !(plot.width() > 0.0 && plot.height() > 0.0) {
                    return None;
                }
                let names: Vec<&str> = self.series.iter().map(|s| s.label).collect();
                if self.legend {
                    paint_legend_with(painter, rect, style, &names, Swatch::Fill, self.over.map(|o| o.label()), self.hidden);
                }
                paint_value_axis(painter, layout, style, value_label);
                let places: Vec<(f32, &str)> =
                    self.labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
                let top = self.overlay.labels_top(painter, layout, style);
                Some(paint_labels_at(painter, plot, top, style, &places))
            }

            /// Paints the line over the stacks and then the marks, over what is painted already.
            fn paint_over(&self, painter: &Painter, layout: &PlotLayout, style: &ChartStyle, drawn: &[usize]) {
                let points = self.overline_points(layout);
                let stroke = Stroke::new(style.line_width, style.overline);
                // Each run of periods with a value is its own line, so a gap shows as a gap.
                let mut run: Vec<Pos2> = Vec::new();
                let mut last: Option<usize> = None;
                for (i, at) in &points {
                    if last.is_some_and(|l| l + 1 != *i) && run.len() > 1 {
                        dashed(painter, std::mem::take(&mut run), stroke, style.overline_dash(), style);
                    }
                    if last.is_some_and(|l| l + 1 != *i) {
                        run.clear();
                    }
                    run.push(*at);
                    last = Some(*i);
                }
                if run.len() > 1 {
                    dashed(painter, run, stroke, style.overline_dash(), style);
                }
                let radius = style.marker_radius();
                for (i, at) in &points {
                    let outline = self.overlay.hollow(*i).then_some(style.grid_width.max(1.0));
                    paint_marker_as(painter, style.overline_marker(), *at, radius, style.overline, outline);
                }
                crate::marks::paint(painter, layout, style, &self.overlay, drawn);
            }
        }
    };
}

/// What a stacked area draws: series piled on one another, each a band between two lines, over periods.
#[derive(Clone, Copy, Debug)]
pub struct StackedArea<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
    places: &'a [f64],
    overlay: Overlay<'a>,
    over: Option<Overline<'a>>,
    hidden: &'a [usize],
    legend: bool,
}

/// What a stacked bar draws: a column for each period, the series piled in it.
#[derive(Clone, Copy, Debug)]
pub struct StackedBar<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
    places: &'a [f64],
    overlay: Overlay<'a>,
    over: Option<Overline<'a>>,
    hidden: &'a [usize],
    legend: bool,
}

stacked_common!(StackedArea, "stacked area", false);
stacked_common!(StackedBar, "stacked bar chart", true);

impl StackedArea<'_> {
    /// The segments of series `series` that are drawn, each named by the period it starts at (it runs to the next):
    /// those with a value at both ends. A period with no value leaves a gap, not a wedge down to the pile's top.
    pub fn drawn_segments(&self, series: usize) -> Vec<usize> {
        let Some(s) = self.series.get(series) else { return Vec::new() };
        (1..self.len()).filter(|i| s.at(i - 1).is_some() && s.at(*i).is_some()).map(|i| i - 1).collect()
    }

    /// Paints the area into `rect`, with the value axis's text written by `value_label`, and a marker on period
    /// `selected`. A segment between two recorded periods is drawn hollow, its pattern and edges without the fill.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let Some(drawn) = self.frame(painter, &layout, rect, style, value_label) else { return layout };
        let (all, _) = stacks(self.series, self.len());
        let at = |i: usize, s: usize| all.get(i).and_then(|stack| stack.get(s)).copied();
        for s in 0..self.series.len() {
            for i in self.drawn_segments(s) {
                let (Some(a), Some(b)) = (at(i, s), at(i + 1, s)) else { continue };
                let (x0, x1) = (layout.x(i), layout.x(i + 1));
                let corners = [
                    pos2(x0, layout.y(a.low)),
                    pos2(x1, layout.y(b.low)),
                    pos2(x1, layout.y(b.high)),
                    pos2(x0, layout.y(a.high)),
                ];
                if self.overlay.hollow(i + 1) {
                    hatch(painter, &corners, style.pattern(s), style.edge(s), style);
                } else {
                    fill_polygon(painter, &corners, style.fill(s), style.fill_pattern(s), style.edge(s), style);
                }
            }
            // Each run of periods with a value is its own pair of edges, so a gap shows as a gap.
            let edge = PathStroke::new(style.grid_width, style.edge(s));
            let present = |i: usize| self.series.get(s).and_then(|series| series.at(i)).is_some();
            let mut run: Vec<usize> = Vec::new();
            for i in 0..=self.len() {
                if i < self.len() && present(i) {
                    run.push(i);
                    continue;
                }
                if run.len() > 1 {
                    for pick in [|sl: &Slice| sl.high, |sl: &Slice| sl.low] {
                        let pts: Vec<Pos2> = run
                            .iter()
                            .filter_map(|k| at(*k, s).map(|sl| pos2(layout.x(*k), layout.y(pick(&sl)))))
                            .collect();
                        painter.add(Shape::line(pts, edge.clone()));
                    }
                }
                run.clear();
            }
        }
        paint_zero(painter, &layout, style);
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            let marker = Stroke::new(style.marker_width, style.marker);
            painter.line_segment([pos2(x, layout.plot.top()), pos2(x, layout.plot.bottom())], marker);
        }
        self.paint_over(painter, &layout, style, &drawn);
        layout
    }
}

impl StackedBar<'_> {
    /// Paints the bars into `rect`, with the value axis's text written by `value_label`, and a marker around period
    /// `selected`'s column. A recorded period's column is drawn hollow, its pattern and edges without the fill. When the
    /// values run below zero, a line marks zero.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let Some(drawn) = self.frame(painter, &layout, rect, style, value_label) else { return layout };
        let spans = columns(&layout, style);
        for (i, (left, right)) in spans.iter().copied().enumerate() {
            for (s, slice) in self.slices(i).iter().enumerate() {
                let (top, bottom) = (layout.y(slice.high), layout.y(slice.low));
                if bottom - top <= 0.0 {
                    continue;
                }
                let bar = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
                let corners = [bar.left_top(), bar.right_top(), bar.right_bottom(), bar.left_bottom()];
                if self.overlay.hollow(i) {
                    hatch(painter, &corners, style.pattern(s), style.edge(s), style);
                } else {
                    fill_polygon(painter, &corners, style.fill(s), style.fill_pattern(s), style.edge(s), style);
                }
                painter.rect_stroke(bar, 0.0, Stroke::new(style.grid_width, style.edge(s)), egui::StrokeKind::Inside);
            }
        }
        paint_zero(painter, &layout, style);
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            // Around the column, with the room the gap between columns leaves: its slot, unless the column is narrower.
            // Placed by date, a column may be wider than its slot, and the box keeps to the column.
            let (left, right) = spans.get(index).copied().unwrap_or_default();
            let (slot_left, slot_right) =
                if layout.spaced() { (layout.plot.left(), layout.plot.right()) } else { layout.slot(index) };
            let room = style.gap / 2.0;
            let (l, r) = ((left - room).max(slot_left), (right + room).min(slot_right));
            let column = Rect::from_min_max(pos2(l, layout.plot.top()), pos2(r, layout.plot.bottom()));
            painter.rect_stroke(column, 0.0, Stroke::new(style.marker_width, style.marker), egui::StrokeKind::Inside);
        }
        self.paint_over(painter, &layout, style, &drawn);
        layout
    }
}

/// A line at zero across the plot of `layout`, when its values run both above and below zero.
fn paint_zero(painter: &Painter, layout: &PlotLayout, style: &ChartStyle) {
    if layout.low < 0.0 && layout.high > 0.0 {
        let y = layout.y(0.0);
        let zero = Stroke::new(style.line_width, style.rule);
        painter.line_segment([pos2(layout.plot.left(), y), pos2(layout.plot.right(), y)], zero);
    }
}

/// The left and right of period `index`'s bar: its slot less a gap, kept wide enough to see.
pub(crate) fn bar_span(layout: &PlotLayout, index: usize, style: &ChartStyle) -> (f32, f32) {
    let (l, r) = layout.slot(index);
    let inset = (style.gap / 2.0).min((r - l) / 4.0);
    (l + inset, r - inset)
}

/// The left and right of period `index`'s column in a stacked bar chart ([`columns`]); `(0, 0)` past the last period.
pub fn column_span(layout: &PlotLayout, index: usize, style: &ChartStyle) -> (f32, f32) {
    columns(layout, style).get(index).copied().unwrap_or((0.0, 0.0))
}

/// The left and right of each period's column in a stacked bar chart.
///
/// Evenly spaced, a column is its slot less a gap, at most [`ChartStyle::bar_width`] wide and centred in its slot; a
/// histogram's bins keep their whole slot, since they tile the range of values.
///
/// Placed by date ([`PlotLayout::places`]), a column is always centred on its own x: it is as wide as its own nearer
/// neighbour leaves room for, at most [`ChartStyle::bar_width`], and raised to [`ChartStyle::min_bar_width`] only as
/// far as the midpoint with each neighbour, less a hairline, and the plot's edge. Crowded columns are narrower than the
/// least width rather than moved off their dates; none is narrower than a hairline ([`ChartStyle::grid_width`]).
pub fn columns(layout: &PlotLayout, style: &ChartStyle) -> Vec<(f32, f32)> {
    let n = layout.periods;
    let widest = style.bar_width.max(0.0);
    if !layout.spaced() {
        return (0..n)
            .map(|i| {
                let (l, r) = bar_span(layout, i, style);
                let half = ((r - l) / 2.0).min(widest / 2.0);
                let middle = (l + r) / 2.0;
                (middle - half, middle + half)
            })
            .collect();
    }
    let plot = layout.plot;
    let least = style.min_bar_width.max(0.0).min(widest);
    let hairline = style.grid_width.max(0.0);
    (0..n)
        .map(|i| {
            let x = layout.x(i);
            let (l, r) = bar_span(layout, i, style);
            let own = ((x - l).min(r - x) * 2.0).min(widest);
            // Up to the midpoint with each neighbour, less a hairline; up to the plot's edge at either end.
            let before = if i == 0 { x - plot.left() } else { (x - layout.x(i - 1)) / 2.0 - hairline / 2.0 };
            let after = if i + 1 == n { plot.right() - x } else { (layout.x(i + 1) - x) / 2.0 - hairline / 2.0 };
            let room = before.min(after) * 2.0;
            // No narrower than a hairline (the thin stroke, a pixel), so no column vanishes.
            let half = own.max(least.min(room)).max(hairline) / 2.0;
            (x - half, x + half)
        })
        .collect()
}
