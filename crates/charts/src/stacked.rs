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

use crate::data::{DataTable, Readout, Series, Summary};
use crate::frame::{PlotLayout, Swatch, paint_labels, paint_legend, paint_value_axis, plan};
use crate::style::{ChartStyle, fill_polygon};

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
                $name { labels, series }
            }

            /// The number of periods.
            pub fn len(&self) -> usize {
                self.labels.len()
            }

            /// Whether there are no periods.
            pub fn is_empty(&self) -> bool {
                self.labels.is_empty()
            }

            /// The range the value axis covers: every stack, and zero.
            pub fn range(&self) -> (f64, f64) {
                stacks(self.series, self.len()).1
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
                let names: Vec<&str> = self.series.iter().map(|s| s.label).collect();
                let p = plan(painter, rect, style, self.range(), value_label, &names);
                PlotLayout { plot: p.plot, low: p.low, high: p.high, ticks: p.ticks, periods: self.len(), slots: $slots }
            }

            /// Each series' slice at period `index`, in series order; empty past the last period.
            pub fn slices(&self, index: usize) -> Vec<Slice> {
                if index < self.len() { stack_at(self.series, index) } else { Vec::new() }
            }

            /// The values at period `index`, for a readout; `None` past the last period.
            pub fn readout(&self, index: usize) -> Option<Readout<'a>> {
                crate::data::readout(self.labels, self.series, index, true)
            }

            /// Every value as a table, for the "show as table" view: a row for each period, a column for each series
            /// and the row's total.
            pub fn table(&self) -> DataTable {
                crate::data::table(self.labels, self.series, true)
            }

            /// The chart in numbers, for the app's translated text summary.
            pub fn summary(&self) -> Summary<'a> {
                crate::data::summary(self.labels, self.series, true)
            }
        }
    };
}

/// What a stacked area draws: series piled on one another, each a band between two lines, over periods.
#[derive(Clone, Copy, Debug)]
pub struct StackedArea<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
}

/// What a stacked bar draws: a column for each period, the series piled in it.
#[derive(Clone, Copy, Debug)]
pub struct StackedBar<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
}

stacked_common!(StackedArea, "stacked area", false);
stacked_common!(StackedBar, "stacked bar chart", true);

/// The frame both charts share: the axes, the period labels and the legend. `None` when the plot has no room.
fn frame(
    painter: &Painter,
    layout: &PlotLayout,
    rect: Rect,
    style: &ChartStyle,
    labels: &[String],
    series: &[Series<'_>],
    value_label: &dyn Fn(f64) -> String,
) -> bool {
    let plot = layout.plot;
    if !(plot.width() > 0.0 && plot.height() > 0.0) {
        return false;
    }
    let names: Vec<&str> = series.iter().map(|s| s.label).collect();
    paint_legend(painter, rect, style, &names, Swatch::Fill);
    paint_value_axis(painter, layout, style, value_label);
    let places: Vec<(f32, &str)> = labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
    paint_labels(painter, plot, style, &places);
    true
}

impl StackedArea<'_> {
    /// The segments of series `series` that are drawn, each named by the period it starts at (it runs to the next):
    /// those with a value at both ends. A period with no value leaves a gap, not a wedge down to the pile's top.
    pub fn drawn_segments(&self, series: usize) -> Vec<usize> {
        let Some(s) = self.series.get(series) else { return Vec::new() };
        (1..self.len()).filter(|i| s.at(i - 1).is_some() && s.at(*i).is_some()).map(|i| i - 1).collect()
    }

    /// Paints the area into `rect`, with the value axis's text written by `value_label`, and a marker on period
    /// `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        if !frame(painter, &layout, rect, style, self.labels, self.series, value_label) {
            return layout;
        }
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
                fill_polygon(painter, &corners, style.fill(s), style.pattern(s), style.edge(s), style);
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
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            let marker = Stroke::new(style.marker_width, style.marker);
            painter.line_segment([pos2(x, layout.plot.top()), pos2(x, layout.plot.bottom())], marker);
        }
        layout
    }
}

impl StackedBar<'_> {
    /// Paints the bars into `rect`, with the value axis's text written by `value_label`, and a marker around period
    /// `selected`'s column.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        if !frame(painter, &layout, rect, style, self.labels, self.series, value_label) {
            return layout;
        }
        for i in 0..self.len() {
            let (left, right) = column_span(&layout, i, style);
            for (s, slice) in self.slices(i).iter().enumerate() {
                let (top, bottom) = (layout.y(slice.high), layout.y(slice.low));
                if bottom - top <= 0.0 {
                    continue;
                }
                let bar = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
                let corners = [bar.left_top(), bar.right_top(), bar.right_bottom(), bar.left_bottom()];
                fill_polygon(painter, &corners, style.fill(s), style.pattern(s), style.edge(s), style);
                painter.rect_stroke(bar, 0.0, Stroke::new(style.grid_width, style.edge(s)), egui::StrokeKind::Inside);
            }
        }
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            // Around the column, with the room the gap between columns leaves: its slot, unless the column is narrower.
            let (left, right) = column_span(&layout, index, style);
            let (slot_left, slot_right) = layout.slot(index);
            let room = style.gap / 2.0;
            let (l, r) = ((left - room).max(slot_left), (right + room).min(slot_right));
            let column = Rect::from_min_max(pos2(l, layout.plot.top()), pos2(r, layout.plot.bottom()));
            painter.rect_stroke(column, 0.0, Stroke::new(style.marker_width, style.marker), egui::StrokeKind::Inside);
        }
        layout
    }
}

/// The left and right of period `index`'s bar: its slot less a gap, kept wide enough to see.
pub(crate) fn bar_span(layout: &PlotLayout, index: usize, style: &ChartStyle) -> (f32, f32) {
    let (l, r) = layout.slot(index);
    let inset = (style.gap / 2.0).min((r - l) / 4.0);
    (l + inset, r - inset)
}

/// The left and right of period `index`'s column in a stacked bar chart: its bar, at most [`ChartStyle::bar_width`]
/// wide and centred in its slot. A histogram's bins keep their whole slot, since they tile the range of values.
pub fn column_span(layout: &PlotLayout, index: usize, style: &ChartStyle) -> (f32, f32) {
    let (l, r) = bar_span(layout, index, style);
    let half = ((r - l) / 2.0).min(style.bar_width.max(0.0) / 2.0);
    let middle = (l + r) / 2.0;
    (middle - half, middle + half)
}
