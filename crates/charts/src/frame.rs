//! The plot area the series charts share: where periods and values fall, the value axis, the period labels and the
//! legend.

use std::sync::Arc;

use egui::{Align2, Galley, Painter, Rect, Stroke, pos2, vec2};

use crate::style::{ChartStyle, fill_swatch, line_swatch};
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
}

impl PlotLayout {
    /// The x of period `index`: the centre of its slot for bars; for points, the plot's left for the first and its
    /// right for the last, and the plot's middle for a single point, clear of the value axis's text. Rises with
    /// `index`.
    pub fn x(&self, index: usize) -> f32 {
        if self.slots || self.periods == 1 {
            let n = self.periods.max(1) as f32;
            self.plot.left() + self.plot.width() * ((index as f32 + 0.5) / n)
        } else {
            let last = self.periods.saturating_sub(1).max(1) as f32;
            self.plot.left() + self.plot.width() * (index as f32 / last)
        }
    }

    /// The left and right of period `index`'s slot: its bar for bars; for points, halfway to each neighbour.
    pub fn slot(&self, index: usize) -> (f32, f32) {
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

fn text_height(painter: &Painter, style: &ChartStyle) -> f32 {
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
    let side = text_height(painter, style);
    let (flow, _) = legend_flow(painter, rect.width(), style, labels);
    for (i, offset, galley) in flow {
        let at = rect.left_top() + offset;
        let rect = Rect::from_min_size(at, vec2(side * 2.0, side));
        match swatch {
            Swatch::Fill => fill_swatch(painter, rect, style, i),
            Swatch::Line => line_swatch(painter, rect, style, i),
        }
        painter.galley(pos2(rect.right() + style.gap, at.y), galley, style.text);
    }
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
    let (low, high) = range;
    let ticks = nice_ticks(low, high, 5);
    let (low, high) = match (ticks.first(), ticks.last()) {
        (Some(first), Some(last)) if last > first => (first.min(low), last.max(high)),
        _ => (low, high.max(low + 1.0)),
    };
    let measure = |text: String| painter.layout_no_wrap(text, style.font.clone(), style.text).size();
    let clear = style.clearance();
    let gutter = ticks.iter().map(|v| measure(value_label(*v)).x).fold(0.0, f32::max) + clear;
    let line_height = measure("0".to_owned()).y;
    let legend_height = legend_height(painter, (rect.width() - gutter).max(0.0), style, legend);
    let above = if legend_height > 0.0 { legend_height + style.gap * 2.0 } else { 0.0 };
    let plot = Rect::from_min_max(
        pos2(rect.left() + gutter, rect.top() + above + (line_height / 2.0).max(style.marker_radius())),
        pos2(rect.right() - style.marker_radius().max(style.gap), rect.bottom() - line_height - clear),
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
    let galleys: Vec<_> = labels
        .iter()
        .map(|(x, label)| (*x, painter.layout_no_wrap((*label).to_owned(), style.font.clone(), style.text)))
        .collect();
    let widest = galleys.iter().map(|(_, g)| g.size().x).fold(0.0, f32::max);
    let closest = galleys
        .windows(2)
        .map(|w| w.get(1).map_or(0.0, |b| b.0) - w.first().map_or(0.0, |a| a.0))
        .fold(f32::INFINITY, f32::min);
    let every = if closest.is_finite() && closest > 0.0 {
        ((widest + style.gap * 2.0) / closest).ceil().max(1.0) as usize
    } else {
        1
    };
    let y = plot.bottom() + style.clearance();
    let mut taken = f32::NEG_INFINITY;
    for (x, galley) in galleys.into_iter().step_by(every) {
        let width = galley.size().x;
        let left = (x - width / 2.0).min(plot.right() - width).max(plot.left());
        if left < taken + style.gap * 2.0 {
            continue;
        }
        taken = left + width;
        painter.galley(pos2(left, y), galley, style.text);
    }
}
