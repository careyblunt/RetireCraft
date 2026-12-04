//! The line chart: one or more series over periods (docs/07 §11.4).
//!
//! Series differ by colour, by how the line is dashed and by the shape of the marker at its points
//! ([`ChartStyle::dash_of`], [`ChartStyle::marker_of`]), and the legend names them. A value that is missing or not
//! [`drawable`](crate::drawable) leaves a gap between its neighbours' points rather than a point at zero. The value
//! axis always includes zero.
//!
//! Like the fan, a line chart paints and lays out only; it has no focus, keys or accessibility node.

use egui::{Painter, Pos2, Rect, Stroke, pos2};

use crate::data::{DataTable, Readout, Series, Summary};
use crate::frame::{PlotLayout, Swatch, paint_labels, paint_legend, paint_value_axis, plan};
use crate::style::{ChartStyle, dashed, paint_marker};

/// What a line chart draws.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
}

impl<'a> Line<'a> {
    /// A line chart over periods named `labels`, a line for each of `series`.
    pub fn new(labels: &'a [String], series: &'a [Series<'a>]) -> Self {
        Line { labels, series }
    }

    /// The number of periods.
    pub fn len(&self) -> usize {
        self.labels.len()
    }

    /// Whether there are no periods.
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }

    /// The range the value axis covers: every value drawn, and zero.
    pub fn range(&self) -> (f64, f64) {
        (0..self.len())
            .flat_map(|i| self.series.iter().filter_map(move |s| s.at(i)))
            .fold((0.0, 0.0), |(low, high), v| (low.min(v), high.max(v)))
    }

    /// Where the parts fall in `rect`, with the value axis's text written by `value_label` and measured by `painter`.
    pub fn layout(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
    ) -> PlotLayout {
        let names: Vec<&str> = self.series.iter().map(|s| s.label).collect();
        let p = plan(painter, rect, style, self.range(), value_label, &names);
        PlotLayout { plot: p.plot, low: p.low, high: p.high, ticks: p.ticks, periods: self.len(), slots: false }
    }

    /// The values at period `index`, for a readout; `None` past the last period.
    pub fn readout(&self, index: usize) -> Option<Readout<'a>> {
        crate::data::readout(self.labels, self.series, index, false)
    }

    /// Every value as a table, for the "show as table" view: a row for each period, a column for each series.
    pub fn table(&self) -> DataTable {
        crate::data::table(self.labels, self.series, false)
    }

    /// The chart in numbers, for the app's translated text summary.
    pub fn summary(&self) -> Summary<'a> {
        crate::data::summary(self.labels, self.series, false)
    }

    /// The periods of series `series` that get a marker: every point not crowded by the one before it, and every
    /// point that stands alone between gaps (which would otherwise be invisible).
    pub fn marked(&self, layout: &PlotLayout, style: &ChartStyle, series: usize) -> Vec<usize> {
        let Some(s) = self.series.get(series) else { return Vec::new() };
        let step = layout.plot.width() / self.len().saturating_sub(1).max(1) as f32;
        let stride = ((style.marker_radius() * 3.0) / step.max(f32::MIN_POSITIVE)).ceil().max(1.0) as usize;
        (0..self.len())
            .filter(|i| {
                let alone = (*i == 0 || s.at(i - 1).is_none()) && (i + 1 >= self.len() || s.at(i + 1).is_none());
                s.at(*i).is_some() && (i % stride == 0 || alone)
            })
            .collect()
    }

    /// Paints the lines into `rect`, with the value axis's text written by `value_label`, and a marker on period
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
        let plot = layout.plot;
        if !(plot.width() > 0.0 && plot.height() > 0.0) {
            return layout;
        }
        let names: Vec<&str> = self.series.iter().map(|s| s.label).collect();
        paint_legend(painter, rect, style, &names, Swatch::Line);
        paint_value_axis(painter, &layout, style, value_label);
        let places: Vec<(f32, &str)> = self.labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
        paint_labels(painter, plot, style, &places);

        let radius = style.marker_radius();
        for (s, series) in self.series.iter().enumerate() {
            let stroke = Stroke::new(style.line_width, style.line(s));
            // Each run of consecutive values is its own line, so a gap shows as a gap.
            let mut run: Vec<Pos2> = Vec::new();
            for i in 0..=self.len() {
                match series.at(i).filter(|_| i < self.len()) {
                    Some(v) => run.push(pos2(layout.x(i), layout.y(v))),
                    None => {
                        if run.len() > 1 {
                            dashed(painter, std::mem::take(&mut run), stroke, style.dash_of(s), style);
                        }
                        run.clear();
                    }
                }
            }
            for i in self.marked(&layout, style, s) {
                if let Some(v) = series.at(i) {
                    paint_marker(painter, style.marker_of(s), pos2(layout.x(i), layout.y(v)), radius, style.line(s));
                }
            }
        }
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            let marker = Stroke::new(style.marker_width, style.marker);
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], marker);
            for series in self.series {
                if let Some(v) = series.at(index) {
                    painter.circle_stroke(pos2(x, layout.y(v)), radius + style.marker_width, marker);
                }
            }
        }
        layout
    }
}
