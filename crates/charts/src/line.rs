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
use crate::frame::{PlotLayout, Swatch, paint_labels_at, paint_legend_with, paint_value_axis, plan_with};
use crate::marks::Overlay;
use crate::style::{ChartStyle, dashed, paint_marker_as};

/// What a line chart draws.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    labels: &'a [String],
    series: &'a [Series<'a>],
    places: &'a [f64],
    overlay: Overlay<'a>,
    hidden: &'a [usize],
    legend: bool,
    zero: bool,
    fixed: Option<(f64, f64)>,
    gutter: f32,
    stepped: bool,
    markers: bool,
}

impl<'a> Line<'a> {
    /// A line chart over periods named `labels`, a line for each of `series`.
    pub fn new(labels: &'a [String], series: &'a [Series<'a>]) -> Self {
        Line {
            labels,
            series,
            places: &[],
            overlay: Overlay::default(),
            hidden: &[],
            legend: true,
            fixed: None,
            gutter: 0.0,
            stepped: false,
            markers: true,
            zero: false,
        }
    }

    /// The same chart with each period placed at its place in `places` rather than evenly, such as months since a
    /// start ([`PlotLayout::places`]).
    #[must_use]
    pub fn places(mut self, places: &'a [f64]) -> Self {
        self.places = places;
        self
    }

    /// The same chart with `overlay`'s marks drawn over it ([`Overlay`]). A recorded point's marker is drawn as an
    /// outline, a projected one's filled.
    #[must_use]
    pub fn overlay(mut self, overlay: Overlay<'a>) -> Self {
        self.overlay = overlay;
        self
    }

    /// The same chart with the legend entries of the series at `hidden` marked hidden: each stays in the legend, its
    /// swatch emptied and crossed and its name struck through, so it is told from a shown one by more than colour. The
    /// chart draws what the series hold; a layer hidden by the app holds no values.
    #[must_use]
    pub fn hidden(mut self, hidden: &'a [usize]) -> Self {
        self.hidden = hidden;
        self
    }

    /// The same chart without its painted legend, and without the room it takes, for an app that shows the legend
    /// itself, such as one switch a series, each with its swatch ([`crate::paint_swatch`]).
    #[must_use]
    pub fn without_legend(mut self) -> Self {
        self.legend = false;
        self
    }

    /// The same chart with a line across the plot at zero, heavier than the grid's, drawn under the series: for a chart
    /// whose values run below zero, where zero is the fact ([`ChartStyle::rule`]).
    #[must_use]
    pub fn zero_line(mut self, zero: bool) -> Self {
        self.zero = zero;
        self
    }

    /// The same chart with its value axis fixed to `low` to `high`, widened to round numbers, rather than to the values
    /// drawn and zero: for a share that always runs from 0 to 1. Ends that are not numbers leave the axis as it was.
    #[must_use]
    pub fn value_range(mut self, low: f64, high: f64) -> Self {
        self.fixed = (low.is_finite() && high.is_finite() && high > low).then_some((low, high));
        self
    }

    /// The same chart with at least `gutter` points between its rect's left and its plot, so that its plot starts where
    /// another chart's does: two charts one above the other, over the same periods, line up.
    #[must_use]
    pub fn gutter_at_least(mut self, gutter: f32) -> Self {
        self.gutter = if gutter.is_finite() { gutter.max(0.0) } else { 0.0 };
        self
    }

    /// The same chart with each line drawn as steps: a value holds until the next period, where the line goes straight up or
    /// down to the next value, and no marker is drawn on each period's point. For a count that changes at a period and
    /// holds between, such as the share of paths still paying. The marker on the selected period is kept.
    #[must_use]
    pub fn stepped(mut self) -> Self {
        self.stepped = true;
        self.markers = false;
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

    /// The range the value axis covers: every value drawn, and zero, or the range [`Line::value_range`] fixed.
    pub fn range(&self) -> (f64, f64) {
        if let Some(fixed) = self.fixed {
            return fixed;
        }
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
        let names: Vec<&str> = if self.legend { self.series.iter().map(|s| s.label).collect() } else { Vec::new() };
        let room = self.overlay.room(painter, style);
        let mut p = plan_with(painter, rect, style, self.range(), value_label, &names, &room);
        let left = rect.left() + self.gutter;
        if p.plot.left() < left && left < p.plot.right() {
            p.plot.min.x = left;
        }
        let mut layout = PlotLayout {
            plot: p.plot,
            low: p.low,
            high: p.high,
            ticks: p.ticks,
            periods: self.len(),
            slots: false,
            places: self.places.to_vec(),
            marks: Vec::new(),
            more: Vec::new(),
            drawn: Vec::new(),
        };
        crate::marks::fit(painter, &mut layout, style, &self.overlay);
        layout
    }

    /// The values at period `index`, for a readout, with what the marks say of it; `None` past the last period.
    pub fn readout(&self, index: usize) -> Option<Readout<'a>> {
        let mut readout = crate::data::readout(self.labels, self.series, index, false)?;
        self.overlay.read(&mut readout, None);
        Some(readout)
    }

    /// Every value as a table, for the "show as table" view: a row for each period, a column for each series.
    pub fn table(&self) -> DataTable {
        crate::data::table(self.labels, self.series, false)
    }

    /// The chart in numbers, for the app's translated text summary.
    pub fn summary(&self) -> Summary<'a> {
        crate::data::summary(self.labels, self.series, false)
    }

    /// The periods of series `series` that get a marker: every point far enough from the last one marked, so points
    /// crowded together are thinned where they crowd and nowhere else, and every point that stands alone between gaps
    /// (which would otherwise be invisible).
    pub fn marked(&self, layout: &PlotLayout, style: &ChartStyle, series: usize) -> Vec<usize> {
        let Some(s) = self.series.get(series) else { return Vec::new() };
        let room = style.marker_radius() * 3.0;
        let mut last: Option<f32> = None;
        (0..self.len())
            .filter(|i| {
                if s.at(*i).is_none() {
                    return false;
                }
                let alone = (*i == 0 || s.at(i - 1).is_none()) && (i + 1 >= self.len() || s.at(i + 1).is_none());
                let x = layout.x(*i);
                let clear = last.is_none_or(|l| x - l >= room);
                if clear || alone {
                    last = Some(x);
                }
                clear || alone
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
        if self.legend {
            paint_legend_with(painter, rect, style, &names, Swatch::Line, None, self.hidden);
        }
        paint_value_axis(painter, &layout, style, value_label);
        if self.zero {
            let y = layout.y(0.0);
            let heavy = Stroke::new(style.grid_width.max(1.0) * 2.0, style.rule);
            painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], heavy);
        }
        let places: Vec<(f32, &str)> = self.labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
        let drawn = paint_labels_at(painter, plot, self.overlay.labels_top(painter, &layout, style), style, &places);

        let radius = style.marker_radius();
        for (s, series) in self.series.iter().enumerate() {
            let stroke = Stroke::new(style.line_width, style.line(s));
            // Each run of consecutive values is its own line, so a gap shows as a gap.
            let mut run: Vec<Pos2> = Vec::new();
            for i in 0..=self.len() {
                match series.at(i).filter(|_| i < self.len()) {
                    Some(v) => {
                        if self.stepped
                            && let Some(before) = run.last().copied()
                        {
                            run.push(pos2(layout.x(i), before.y));
                        }
                        run.push(pos2(layout.x(i), layout.y(v)));
                    }
                    None => {
                        if run.len() > 1 {
                            dashed(painter, std::mem::take(&mut run), stroke, style.dash_of(s), style);
                        }
                        run.clear();
                    }
                }
            }
            let marked = if self.markers { self.marked(&layout, style, s) } else { Vec::new() };
            for i in marked {
                if let Some(v) = series.at(i) {
                    let at = pos2(layout.x(i), layout.y(v));
                    let outline = self.overlay.hollow(i).then_some(style.grid_width.max(1.0));
                    paint_marker_as(painter, style.marker_of(s), at, radius, style.line(s), outline);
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
        crate::marks::paint(painter, &layout, style, &self.overlay, &drawn);
        layout
    }
}
