//! The plot area the series charts share: where periods and values fall, the value axis, the period labels and the
//! legend.

use std::sync::Arc;

use egui::{Align2, Galley, Painter, Rect, Stroke, pos2, vec2};

use crate::style::{ChartStyle, fill_swatch, line_swatch, over_swatch};
use crate::ticks::nice_ticks;

/// Where a chart's periods and values fall in its rect.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotLayout {
    /// The plot area, inside the axes' text and the legend.
    pub plot: Rect,
    /// The value at the plot's bottom.
    pub low: f64,
    /// The value at the plot's top.
    pub high: f64,
    /// The values of the grid lines, rising.
    pub ticks: Vec<f64>,
    /// The number of periods.
    pub periods: usize,
    /// Whether each period has a slot of the plot's width, as bars do (the period's x is the slot's centre), rather
    /// than a point, as areas and lines do (the first period's x is the plot's left, the last's its right).
    pub slots: bool,
    /// Where each period falls along the axis when the periods are spaced by a position, such as months since a start,
    /// rather than evenly: one finite number a period, rising. Anything else (empty, the wrong length, not rising)
    /// spaces the periods evenly.
    pub places: Vec<f64>,
    /// Where each of the chart's marks at a period ([`crate::EventMark`]) is drawn, in the order given: the place a
    /// pointer or the app's focus picks it. Empty when there are none.
    pub marks: Vec<Rect>,
    /// The boxes that gather a period's marks with no room of their own above the plot. Empty when every mark has its
    /// own box.
    pub more: Vec<crate::marks::MoreMarks>,
    /// Every box above the plot as it is drawn, placed once when the layout is made.
    pub(crate) drawn: Vec<crate::marks::Drawn>,
}

impl PlotLayout {
    /// The positions the periods are spaced by, from the plot's left to its right: `None` when they are spaced evenly.
    /// Bars keep, beyond the first and the last period, half the gap to that period's own neighbour, so the end columns
    /// are as wide as their neighbours let them be and stay inside the plot.
    fn span(&self) -> Option<(f64, f64)> {
        let p = &self.places;
        if p.len() != self.periods || p.len() < 2 || !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        let gaps: Vec<f64> =
            p.windows(2).map(|w| w.get(1).copied().unwrap_or(0.0) - w.first().copied().unwrap_or(0.0)).collect();
        let closest = gaps.iter().copied().fold(f64::INFINITY, f64::min);
        if !(closest > 0.0 && closest.is_finite()) {
            return None;
        }
        let (first, last) = (p.first().copied()?, p.last().copied()?);
        let (before, after) = if self.slots {
            (gaps.first().copied().unwrap_or(0.0) / 2.0, gaps.last().copied().unwrap_or(0.0) / 2.0)
        } else {
            (0.0, 0.0)
        };
        Some((first - before, last + after))
    }

    /// Whether the periods are placed by [`PlotLayout::places`] rather than evenly.
    pub fn spaced(&self) -> bool {
        self.span().is_some()
    }

    /// The x of period `index`: the centre of its slot for bars; for points, the plot's left for the first and its
    /// right for the last, and the plot's middle for a single point, clear of the value axis's text. With
    /// [`PlotLayout::places`], each period falls at its place. Rises with `index`.
    pub fn x(&self, index: usize) -> f32 {
        if let (Some((low, high)), Some(at)) = (self.span(), self.places.get(index)) {
            let share = ((at - low) / (high - low)) as f32;
            return self.plot.left() + self.plot.width() * share;
        }
        if self.slots || self.periods == 1 {
            let n = self.periods.max(1) as f32;
            self.plot.left() + self.plot.width() * ((index as f32 + 0.5) / n)
        } else {
            let last = self.periods.saturating_sub(1).max(1) as f32;
            self.plot.left() + self.plot.width() * (index as f32 / last)
        }
    }

    /// The left and right of period `index`'s slot: its bar for bars; for points, halfway to each neighbour. With
    /// [`PlotLayout::places`], halfway to each neighbour for bars too, out to the plot's edges at the ends.
    pub fn slot(&self, index: usize) -> (f32, f32) {
        if self.span().is_some() {
            let x = self.x(index);
            let left = if index > 0 { (self.x(index - 1) + x) / 2.0 } else { self.plot.left() };
            let right = if index + 1 < self.periods { (x + self.x(index + 1)) / 2.0 } else { self.plot.right() };
            return (left, right);
        }
        if self.slots {
            let n = self.periods.max(1) as f32;
            let w = self.plot.width() / n;
            let left = self.plot.left() + w * index as f32;
            (left, left + w)
        } else {
            let x = self.x(index);
            let half = self.plot.width() / (self.periods.saturating_sub(1).max(1) as f32) / 2.0;
            ((x - half).max(self.plot.left()), (x + half).min(self.plot.right()))
        }
    }

    /// The y of `value`: the plot's bottom for `low`, its top for `high`. A value that cannot be placed lands on the
    /// bottom.
    pub fn y(&self, value: f64) -> f32 {
        let span = (self.high - self.low).max(f64::MIN_POSITIVE);
        let share = ((value - self.low) / span) as f32;
        let share = if share.is_finite() { share.clamp(-1e3, 1e3) } else { 0.0 };
        self.plot.bottom() - self.plot.height() * share
    }

    /// The value at `y`, the inverse of [`PlotLayout::y`].
    pub fn value_at(&self, y: f32) -> f64 {
        let share = f64::from((self.plot.bottom() - y) / self.plot.height().max(f32::MIN_POSITIVE));
        self.low + (self.high - self.low) * share
    }

    /// The period nearest `x`, for a pointer over the plot; `None` with no periods. The inverse of
    /// [`PlotLayout::x`]: `index_at(x(i)) == Some(i)`.
    pub fn index_at(&self, x: f32) -> Option<usize> {
        if self.periods == 0 {
            return None;
        }
        if self.span().is_some() {
            // The period whose x is nearest, the first of two as near.
            let x = x.clamp(self.plot.left(), self.plot.right());
            return (0..self.periods).min_by(|a, b| (self.x(*a) - x).abs().total_cmp(&(self.x(*b) - x).abs()));
        }
        let share = ((x - self.plot.left()) / self.plot.width().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        let at = if self.slots {
            (share * self.periods as f32).floor()
        } else {
            (share * self.periods.saturating_sub(1) as f32).round()
        };
        Some((at as usize).min(self.periods - 1))
    }
}

/// The measured parts of a frame, before the periods are known to the layout.
pub(crate) struct Plan {
    pub plot: Rect,
    pub low: f64,
    pub high: f64,
    pub ticks: Vec<f64>,
}

/// Which swatch a legend shows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Swatch {
    Fill,
    Line,
}

pub(crate) fn text_height(painter: &Painter, style: &ChartStyle) -> f32 {
    painter.layout_no_wrap("0".to_owned(), style.font.clone(), style.text).size().y
}

/// Each legend entry's offset from the legend's top-left, its text, and the legend's height; entries wrap onto new rows
/// to fit `width`.
fn legend_flow(
    painter: &Painter,
    width: f32,
    style: &ChartStyle,
    labels: &[&str],
) -> (Vec<(usize, egui::Vec2, Arc<Galley>)>, f32) {
    let side = text_height(painter, style);
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut out = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let galley = painter.layout_no_wrap((*label).to_owned(), style.font.clone(), style.text);
        let entry = side * 2.0 + style.gap + galley.size().x;
        if x > 0.0 && x + entry > width {
            x = 0.0;
            y += side + style.gap;
        }
        out.push((i, vec2(x, y), galley));
        x += entry + style.gap * 3.0;
    }
    let height = if out.is_empty() { 0.0 } else { y + side };
    (out, height)
}

/// The height a legend of `labels` takes in `width`; zero for none.
pub(crate) fn legend_height(painter: &Painter, width: f32, style: &ChartStyle, labels: &[&str]) -> f32 {
    legend_flow(painter, width, style, labels).1
}

/// Paints the legend at the top of `rect`: a swatch and the name of each series.
pub(crate) fn paint_legend(painter: &Painter, rect: Rect, style: &ChartStyle, labels: &[&str], swatch: Swatch) {
    paint_legend_with(painter, rect, style, labels, swatch, None, &[]);
}

/// [`paint_legend`], with the entry for the line over the bars, named `over`, last, and the entries at `hidden` (an
/// index past the labels for the line) marked hidden: an emptied, crossed swatch and the name struck through, both in
/// the text colour, which holds its contrast on the surface.
pub(crate) fn paint_legend_with(
    painter: &Painter,
    rect: Rect,
    style: &ChartStyle,
    labels: &[&str],
    swatch: Swatch,
    over: Option<&str>,
    hidden: &[usize],
) {
    let side = text_height(painter, style);
    let all: Vec<&str> = labels.iter().copied().chain(over).collect();
    let (flow, _) = legend_flow(painter, rect.width(), style, &all);
    for (i, offset, galley) in flow {
        let at = rect.left_top() + offset;
        let rect = Rect::from_min_size(at, vec2(side * 2.0, side));
        let text = pos2(rect.right() + style.gap, at.y);
        if hidden.contains(&i) {
            hidden_swatch(painter, rect, style);
            let width = galley.size().x;
            let y = text.y + side / 2.0;
            let stroke = Stroke::new(style.grid_width, style.text);
            painter.galley(text, galley, style.text);
            painter.line_segment([pos2(text.x, y), pos2(text.x + width, y)], stroke);
            continue;
        }
        match swatch {
            _ if i >= labels.len() => over_swatch(painter, rect, style),
            Swatch::Fill => fill_swatch(painter, rect, style, i),
            Swatch::Line => line_swatch(painter, rect, style, i),
        }
        painter.galley(text, galley, style.text);
    }
}

/// What a legend entry's swatch shows: a stacked layer's fill and pattern, a line's dash and marker, or the line over a
/// stacked chart's bars ([`crate::Overline`]). Each is the series' own, by its index in the chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegendSwatch {
    /// The fill, pattern and edge of a stacked chart's series `0`.
    Fill(usize),
    /// The dash and marker of a line chart's series `0`.
    Line(usize),
    /// The dash and marker of the line over a stacked chart's bars.
    Overline,
}

/// Paints one legend swatch into `rect`, as the chart's own legend draws it: for an app that shows the legend itself,
/// such as a switch a layer beside a chart drawn [`without_legend`](crate::StackedBar::without_legend). A `hidden`
/// one is the hidden entry's: an empty box, crossed, in the text colour. Like the legend's, it is drawn on the surface,
/// and its colours are the chart style's, which hold their contrast there.
pub fn paint_swatch(painter: &Painter, rect: Rect, style: &ChartStyle, swatch: LegendSwatch, hidden: bool) {
    match (hidden, swatch) {
        (true, _) => hidden_swatch(painter, rect, style),
        (false, LegendSwatch::Fill(i)) => fill_swatch(painter, rect, style, i),
        (false, LegendSwatch::Line(i)) => line_swatch(painter, rect, style, i),
        (false, LegendSwatch::Overline) => over_swatch(painter, rect, style),
    }
}

/// The size of a legend swatch: two text heights wide and one high.
pub fn swatch_size(painter: &Painter, style: &ChartStyle) -> egui::Vec2 {
    let side = text_height(painter, style);
    vec2(side * 2.0, side)
}

/// A hidden entry's swatch: an empty box, crossed, in the text colour.
fn hidden_swatch(painter: &Painter, rect: Rect, style: &ChartStyle) {
    let stroke = Stroke::new(style.grid_width, style.text);
    painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
    painter.line_segment([rect.left_bottom(), rect.right_top()], stroke);
}

/// The room a chart's marks ([`crate::Overlay`]) take beyond the plot: names that the value axis's gutter must hold,
/// and the height under the period labels' line.
#[derive(Clone, Debug, Default)]
pub(crate) struct Room<'a> {
    /// Texts written in the gutter, right-aligned to the plot, such as the names of the rows under the axis.
    pub side: Vec<&'a str>,
    /// The height the marks take under the plot, besides the period labels.
    pub below: f32,
}

/// The plot area inside `rect`, with the value axis's gutter, the legend above and the period labels below, and the
/// value range `range` widened to round numbers.
pub(crate) fn plan(
    painter: &Painter,
    rect: Rect,
    style: &ChartStyle,
    range: (f64, f64),
    value_label: &dyn Fn(f64) -> String,
    legend: &[&str],
) -> Plan {
    plan_with(painter, rect, style, range, value_label, legend, &Room::default())
}

/// [`plan`], with `room` kept for a chart's marks.
pub(crate) fn plan_with(
    painter: &Painter,
    rect: Rect,
    style: &ChartStyle,
    range: (f64, f64),
    value_label: &dyn Fn(f64) -> String,
    legend: &[&str],
    room: &Room<'_>,
) -> Plan {
    let (low, high) = range;
    let ticks = nice_ticks(low, high, 5);
    let (low, high) = match (ticks.first(), ticks.last()) {
        (Some(first), Some(last)) if last > first => (first.min(low), last.max(high)),
        _ => (low, high.max(low + 1.0)),
    };
    let measure = |text: String| painter.layout_no_wrap(text, style.font.clone(), style.text).size();
    let clear = style.clearance();
    let names = room.side.iter().map(|t| measure((*t).to_owned()).x);
    let gutter = ticks.iter().map(|v| measure(value_label(*v)).x).chain(names).fold(0.0, f32::max) + clear;
    let line_height = measure("0".to_owned()).y;
    let legend_height = legend_height(painter, (rect.width() - gutter).max(0.0), style, legend);
    let above = if legend_height > 0.0 { legend_height + style.gap * 2.0 } else { 0.0 };
    let plot = Rect::from_min_max(
        pos2(rect.left() + gutter, rect.top() + above + (line_height / 2.0).max(style.marker_radius())),
        pos2(rect.right() - style.marker_radius().max(style.gap), rect.bottom() - line_height - clear - room.below),
    );
    Plan { plot, low, high, ticks }
}

/// The grid lines and the value axis's text.
pub(crate) fn paint_value_axis(
    painter: &Painter,
    layout: &PlotLayout,
    style: &ChartStyle,
    value_label: &dyn Fn(f64) -> String,
) {
    let plot = layout.plot;
    let grid = Stroke::new(style.grid_width, style.grid);
    for tick in &layout.ticks {
        let y = layout.y(*tick);
        painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], grid);
        painter.text(
            pos2(plot.left() - style.clearance(), y),
            Align2::RIGHT_CENTER,
            value_label(*tick),
            style.font.clone(),
            style.text,
        );
    }
}

/// Labels under the plot, each centred on its x and kept within the plot's width, as many as fit without touching,
/// always including the first.
pub(crate) fn paint_labels(painter: &Painter, plot: Rect, style: &ChartStyle, labels: &[(f32, &str)]) {
    paint_labels_at(painter, plot, plot.bottom() + style.clearance(), style, labels);
}

/// [`paint_labels`] with their top at `y`. Returns the indices of the labels drawn, for rows under them to keep to.
pub(crate) fn paint_labels_at(
    painter: &Painter,
    plot: Rect,
    y: f32,
    style: &ChartStyle,
    labels: &[(f32, &str)],
) -> Vec<usize> {
    let galleys: Vec<_> = labels
        .iter()
        .map(|(x, label)| (*x, painter.layout_no_wrap((*label).to_owned(), style.font.clone(), style.text)))
        .collect();
    let widest = galleys.iter().map(|(_, g)| g.size().x).fold(0.0, f32::max);
    let closest = galleys
        .windows(2)
        .map(|w| w.get(1).map_or(0.0, |b| b.0) - w.first().map_or(0.0, |a| a.0))
        .fold(f32::INFINITY, f32::min);
    let widest_gap =
        galleys.windows(2).map(|w| w.get(1).map_or(0.0, |b| b.0) - w.first().map_or(0.0, |a| a.0)).fold(0.0, f32::max);
    // Evenly spaced labels keep a regular step, such as every other year; unevenly spaced ones (periods placed by
    // date) are each drawn where they clear the one before.
    let even = widest_gap <= closest * 1.01;
    let every = if !even {
        1
    } else if closest.is_finite() && closest > 0.0 {
        ((widest + style.gap * 2.0) / closest).ceil().max(1.0) as usize
    } else {
        1
    };
    let mut taken = f32::NEG_INFINITY;
    let mut drawn = Vec::new();
    for (index, (x, galley)) in galleys.into_iter().enumerate().step_by(every) {
        let width = galley.size().x;
        let left = (x - width / 2.0).min(plot.right() - width).max(plot.left());
        if left < taken + style.gap * 2.0 {
            continue;
        }
        taken = left + width;
        painter.galley(pos2(left, y), galley, style.text);
        drawn.push(index);
    }
    drawn
}
