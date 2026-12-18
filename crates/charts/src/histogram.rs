//! The histogram: how many values fall in each of a run of equal-width bins (docs/07 §11.4).
//!
//! [`bin_values`] makes the bins from raw values; [`Histogram`] draws bins from their edges and counts. Bins are drawn
//! equally wide, in order, whatever their edges say; edges only name them. A negative or not-a-number count draws as
//! zero. The count axis starts at zero.
//!
//! Like the fan, a histogram paints and lays out only; it has no focus, keys or accessibility node.

use egui::{Painter, Rect, Stroke, pos2};

use crate::data::Extreme;
use crate::frame::{PlotLayout, paint_labels, paint_value_axis, plan};
use crate::stacked::bar_span;
use crate::style::{ChartStyle, drawable, fill_polygon};

/// Values sorted into bins of equal width.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Binned {
    /// The bins' edges, rising: one more than there are bins.
    pub edges: Vec<f64>,
    /// The number of values in each bin.
    pub counts: Vec<f64>,
}

/// The most bins [`bin_values`] makes, whatever it is asked for.
pub const MAX_BINS: usize = 10_000;

/// Sorts `values` into `bins` bins of equal width from the lowest value to the highest, which falls in the last bin.
/// Asking for more than [`MAX_BINS`] gives that many. Values that are not [`drawable`] are left out. No values or no
/// bins give none; values that are all equal fill one bin one wide.
pub fn bin_values(values: &[f64], bins: usize) -> Binned {
    let usable: Vec<f64> = values.iter().copied().filter(|v| drawable(*v)).collect();
    let low = usable.iter().copied().fold(f64::INFINITY, f64::min);
    let high = usable.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if usable.is_empty() || bins == 0 {
        return Binned::default();
    }
    let bins = bins.min(MAX_BINS);
    let (bins, width) = if high > low { (bins, (high - low) / bins as f64) } else { (1, 1.0) };
    let mut counts = vec![0.0; bins];
    for v in usable {
        let k = (((v - low) / width) as usize).min(bins - 1);
        if let Some(count) = counts.get_mut(k) {
            *count += 1.0;
        }
    }
    Binned { edges: (0..=bins).map(|k| low + width * k as f64).collect(), counts }
}

/// One bin's numbers, for a readout or a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bin {
    /// The bin's index.
    pub index: usize,
    /// The bin's lower edge.
    pub from: f64,
    /// The bin's upper edge.
    pub to: f64,
    /// Its count.
    pub count: f64,
    /// Its count over the counts' total; `None` when the total is zero.
    pub share: Option<f64>,
}

/// A histogram in numbers, for the app's translated text summary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistogramSummary {
    /// The number of bins.
    pub bins: usize,
    /// The sum of the counts.
    pub total: f64,
    /// The lowest edge and the highest.
    pub span: Option<(f64, f64)>,
    /// The fullest bin (the first, if several are), by index and count.
    pub fullest: Option<Extreme>,
}

/// What a histogram draws.
#[derive(Clone, Copy, Debug)]
pub struct Histogram<'a> {
    edges: &'a [f64],
    counts: &'a [f64],
}

impl<'a> Histogram<'a> {
    /// A histogram of bins between `edges` (one more than there are bins) holding `counts`. If the lengths do not agree
    /// the bins are as many as both allow.
    pub fn new(edges: &'a [f64], counts: &'a [f64]) -> Self {
        Histogram { edges, counts }
    }

    /// The number of bins.
    pub fn len(&self) -> usize {
        self.counts.len().min(self.edges.len().saturating_sub(1))
    }

    /// Whether there are no bins.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn count(&self, index: usize) -> f64 {
        self.counts.get(index).copied().filter(|c| drawable(*c) && *c > 0.0).unwrap_or(0.0)
    }

    fn total(&self) -> f64 {
        (0..self.len()).map(|i| self.count(i)).sum()
    }

    /// Bin `index`'s numbers, for a readout; `None` past the last bin.
    pub fn readout(&self, index: usize) -> Option<Bin> {
        self.bin_of(index, self.total())
    }

    fn bin_of(&self, index: usize, total: f64) -> Option<Bin> {
        let from = *self.edges.get(index)?;
        let to = *self.edges.get(index + 1)?;
        (index < self.len()).then(|| {
            let count = self.count(index);
            Bin { index, from, to, count, share: (total > 0.0).then(|| count / total) }
        })
    }

    /// Every bin, for the "show as table" view.
    pub fn table(&self) -> Vec<Bin> {
        let total = self.total();
        (0..self.len()).filter_map(|i| self.bin_of(i, total)).collect()
    }

    /// The histogram in numbers.
    pub fn summary(&self) -> HistogramSummary {
        let fullest = (0..self.len()).fold(None, |best: Option<Extreme>, index| {
            let value = self.count(index);
            if value > 0.0 && best.is_none_or(|b| value > b.value) { Some(Extreme { index, value }) } else { best }
        });
        let span = self.edges.first().zip(self.edges.last()).map(|(a, b)| (*a, *b));
        HistogramSummary { bins: self.len(), total: self.total(), span, fullest }
    }

    /// Where the parts fall in `rect`, with the count axis's text written by `value_label` and measured by `painter`.
    /// Bins are slots: `x(i)` is the centre of bin `i`.
    pub fn layout(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
    ) -> PlotLayout {
        let high = (0..self.len()).map(|i| self.count(i)).fold(0.0, f64::max);
        let p = plan(painter, rect, style, (0.0, high), value_label, &[]);
        // Counts that are whole numbers get grid lines on whole numbers.
        let whole = (0..self.len()).all(|i| self.count(i).fract() == 0.0);
        let ticks = if whole {
            let kept: Vec<f64> = p.ticks.iter().copied().filter(|t| t.fract() == 0.0).collect();
            if kept.len() >= 2 { kept } else { vec![0.0, high.ceil().max(1.0)] }
        } else {
            p.ticks
        };
        let top = ticks.last().copied().unwrap_or(0.0).max(p.high);
        PlotLayout {
            plot: p.plot,
            low: p.low,
            high: top,
            ticks,
            periods: self.len(),
            slots: true,
            places: Vec::new(),
            marks: Vec::new(),
            more: Vec::new(),
            drawn: Vec::new(),
        }
    }

    /// Paints the histogram into `rect`, with the count axis's text written by `value_label` and the bins' edges by
    /// `edge_label`, and a marker around bin `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        edge_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let plot = layout.plot;
        if !(plot.width() > 0.0 && plot.height() > 0.0) {
            return layout;
        }
        paint_value_axis(painter, &layout, style, value_label);
        let n = self.len();
        let words: Vec<String> = self.edges.iter().take(n + 1).map(|e| edge_label(*e)).collect();
        let places: Vec<(f32, &str)> = words
            .iter()
            .enumerate()
            .map(|(k, w)| (plot.left() + plot.width() * (k as f32 / n.max(1) as f32), w.as_str()))
            .collect();
        paint_labels(painter, plot, style, &places);
        for i in 0..n {
            let (left, right) = bar_span(&layout, i, style);
            let top = layout.y(self.count(i));
            if layout.y(0.0) - top <= 0.0 {
                continue;
            }
            let bar = Rect::from_min_max(pos2(left, top), pos2(right, layout.y(0.0)));
            let corners = [bar.left_top(), bar.right_top(), bar.right_bottom(), bar.left_bottom()];
            fill_polygon(painter, &corners, style.fill(0), style.fill_pattern(0), style.edge(0), style);
            painter.rect_stroke(bar, 0.0, Stroke::new(style.grid_width, style.edge(0)), egui::StrokeKind::Inside);
        }
        if let Some(index) = selected.filter(|i| *i < n) {
            let (l, r) = layout.slot(index);
            let column = Rect::from_min_max(pos2(l, plot.top()), pos2(r, plot.bottom()));
            painter.rect_stroke(column, 0.0, Stroke::new(style.marker_width, style.marker), egui::StrokeKind::Inside);
        }
        layout
    }
}
