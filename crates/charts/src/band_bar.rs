//! The horizontal band bar: one bar divided into tiers (such as tax bands), each as wide as its range of values, filled
//! as far as an amount reaches (docs/07 §11.4).
//!
//! A tier whose `to` is not a number or is not above its `from` is open at the top: it runs to the end of the bar, which
//! is a quarter further than the highest finite edge or the amount, whichever is higher. A `from` that is not a number
//! starts where the tier before ended (at zero for the first). An amount that is not [`drawable`] fills nothing; a
//! negative one too.
//!
//! Like the fan, a band bar paints and lays out only; it has no focus, keys or accessibility node. Tiers differ by
//! pattern as well as colour, and the legend names them.

use egui::{Painter, Rect, Stroke, pos2};

use crate::frame::{Swatch, legend_height, paint_labels, paint_legend};
use crate::style::{ChartStyle, drawable, fill_polygon};
use crate::ticks::nice_ticks;

/// One tier of the bar: a name and the range of values it covers.
#[derive(Clone, Copy, Debug)]
pub struct Tier<'a> {
    /// The tier's name, in the app's words.
    pub label: &'a str,
    /// Where the tier starts.
    pub from: f64,
    /// Where the tier ends; not a number (or `f64::INFINITY`) when it has no top.
    pub to: f64,
}

/// Where a band bar's parts fall in its rect.
#[derive(Clone, Debug, PartialEq)]
pub struct BandBarLayout {
    /// The bar.
    pub plot: Rect,
    /// The value at the bar's left.
    pub low: f64,
    /// The value at the bar's right.
    pub high: f64,
    /// The values of the axis's labels, rising, within the bar.
    pub ticks: Vec<f64>,
    /// Each tier's range as drawn, an open one closed at the bar's end.
    pub tiers: Vec<(f64, f64)>,
}

impl BandBarLayout {
    /// The x of `value`: the bar's left for `low`, its right for `high`. Rises with `value`.
    pub fn x(&self, value: f64) -> f32 {
        let span = (self.high - self.low).max(f64::MIN_POSITIVE);
        let share = ((value - self.low) / span) as f32;
        let share = if share.is_finite() { share.clamp(-1e3, 1e3) } else { 0.0 };
        self.plot.left() + self.plot.width() * share
    }

    /// The value at `x`, the inverse of [`BandBarLayout::x`].
    pub fn value_at(&self, x: f32) -> f64 {
        let share = f64::from((x - self.plot.left()) / self.plot.width().max(f32::MIN_POSITIVE));
        self.low + (self.high - self.low) * share
    }

    /// The tier `index`'s cell, the full height of the bar.
    pub fn tier_rect(&self, index: usize) -> Option<Rect> {
        let (from, to) = *self.tiers.get(index)?;
        Some(Rect::from_min_max(pos2(self.x(from), self.plot.top()), pos2(self.x(to), self.plot.bottom())))
    }

    /// The x of the middle of tier `index`: rises with `index`.
    pub fn tier_x(&self, index: usize) -> Option<f32> {
        self.tier_rect(index).map(|r| r.center().x)
    }

    /// The tier under `x`, the nearest if `x` is outside the bar; `None` with no tiers. The inverse of
    /// [`BandBarLayout::tier_x`].
    pub fn tier_at(&self, x: f32) -> Option<usize> {
        let value = self.value_at(x).clamp(self.low.min(self.high), self.high.max(self.low));
        let last = self.tiers.len().checked_sub(1)?;
        Some(self.tiers.iter().position(|(_, to)| value < *to).unwrap_or(last))
    }
}

/// One tier's numbers, for a readout or a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TierReading<'a> {
    /// The tier's index.
    pub index: usize,
    /// The tier's name.
    pub label: &'a str,
    /// Where it starts.
    pub from: f64,
    /// Where it ends; `None` when it has no top.
    pub to: Option<f64>,
    /// How much of the tier the amount fills, in the bar's units.
    pub filled: f64,
    /// The filled part of the tier's width, from 0 to 1; `None` for a tier with no top.
    pub share: Option<f64>,
}

/// A band bar in numbers, for the app's translated text summary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandBarSummary {
    /// The number of tiers.
    pub tiers: usize,
    /// The amount, 0 when it is not usable.
    pub amount: f64,
    /// The last tier the amount reaches into.
    pub reaches: Option<usize>,
    /// How many tiers are filled to the top.
    pub full: usize,
}

/// Each tier's start, end and whether it is open, with the bar's range.
type Ranges = (Vec<(f64, f64, bool)>, (f64, f64));

/// What a band bar draws.
#[derive(Clone, Copy, Debug)]
pub struct BandBar<'a> {
    tiers: &'a [Tier<'a>],
    amount: f64,
}

impl<'a> BandBar<'a> {
    /// A bar of `tiers` in order, filled up to `amount`.
    pub fn new(tiers: &'a [Tier<'a>], amount: f64) -> Self {
        BandBar { tiers, amount }
    }

    /// The number of tiers.
    pub fn len(&self) -> usize {
        self.tiers.len()
    }

    /// Whether there are no tiers.
    pub fn is_empty(&self) -> bool {
        self.tiers.is_empty()
    }

    fn amount(&self) -> f64 {
        if drawable(self.amount) && self.amount > 0.0 { self.amount } else { 0.0 }
    }

    /// Each tier's start and end as drawn, and whether it is open, with the bar's range.
    fn ranges(&self) -> Ranges {
        let mut ends: Vec<(f64, Option<f64>)> = Vec::new();
        let mut before = 0.0;
        for tier in self.tiers {
            let from = if drawable(tier.from) { tier.from } else { before };
            let to = (drawable(tier.to) && tier.to > from).then_some(tier.to);
            before = to.unwrap_or(from);
            ends.push((from, to));
        }
        let low = ends.first().map_or(0.0, |e| e.0);
        let known = ends.iter().flat_map(|(f, t)| [Some(*f), *t]).flatten().fold(low.max(self.amount()), f64::max);
        let open = ends.iter().any(|(_, t)| t.is_none());
        let high = if open { known + ((known - low) * 0.25).max(1.0) } else { known.max(low + 1.0) };
        let starts: Vec<f64> = ends.iter().map(|e| e.0).collect();
        let ranges = ends
            .iter()
            .enumerate()
            .map(|(k, (from, to))| {
                // An open tier ends where the next begins, if that is further, else at the bar's end.
                let next = starts.get(k + 1).copied().filter(|n| n > from);
                (*from, to.or(next).unwrap_or(high).max(*from), to.is_none())
            })
            .collect();
        (ranges, (low, high))
    }

    /// Tier `index`'s numbers; `None` past the last tier.
    pub fn readout(&self, index: usize) -> Option<TierReading<'a>> {
        let tier = self.tiers.get(index)?;
        let (ranges, _) = self.ranges();
        let (from, to, open) = *ranges.get(index)?;
        let amount = self.amount();
        let room = if open { f64::INFINITY } else { to - from };
        let filled = (amount - from).clamp(0.0, room);
        Some(TierReading {
            index,
            label: tier.label,
            from,
            to: (!open).then_some(to),
            filled,
            share: (!open && to > from).then(|| filled / (to - from)),
        })
    }

    /// Every tier, for the "show as table" view.
    pub fn table(&self) -> Vec<TierReading<'a>> {
        (0..self.len()).filter_map(|i| self.readout(i)).collect()
    }

    /// The bar in numbers.
    pub fn summary(&self) -> BandBarSummary {
        let readings = self.table();
        BandBarSummary {
            tiers: self.len(),
            amount: self.amount(),
            reaches: readings.iter().rposition(|r| r.filled > 0.0),
            full: readings.iter().filter(|r| r.share.is_some_and(|s| s >= 1.0)).count(),
        }
    }

    /// Where the parts fall in `rect`, with the axis's text written by `value_label` and measured by `painter`.
    pub fn layout(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
    ) -> BandBarLayout {
        let (ranges, (low, high)) = self.ranges();
        let names: Vec<&str> = self.tiers.iter().map(|t| t.label).collect();
        let ticks: Vec<f64> = nice_ticks(low, high, 5).into_iter().filter(|t| *t >= low && *t <= high).collect();
        let line = painter.layout_no_wrap("0".to_owned(), style.font.clone(), style.text).size().y;
        let edge = style.marker_radius().max(style.gap);
        // Half the widest label past the first and last tick must fit.
        let half = ticks
            .iter()
            .map(|t| painter.layout_no_wrap(value_label(*t), style.font.clone(), style.text).size().x / 2.0)
            .fold(0.0, f32::max);
        let legend = legend_height(painter, rect.width(), style, &names);
        let top = rect.top() + if legend > 0.0 { legend + style.gap * 2.0 } else { 0.0 };
        let bottom = (top + style.bar_height).min(rect.bottom() - line - style.clearance());
        let plot =
            Rect::from_min_max(pos2(rect.left() + half.max(edge), top), pos2(rect.right() - half.max(edge), bottom));
        BandBarLayout { plot, low, high, ticks, tiers: ranges.into_iter().map(|(f, t, _)| (f, t)).collect() }
    }

    /// Paints the bar into `rect`, with the axis's text written by `value_label`, and a marker around tier
    /// `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> BandBarLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let plot = layout.plot;
        if !(plot.width() > 0.0 && plot.height() > 0.0) {
            return layout;
        }
        let names: Vec<&str> = self.tiers.iter().map(|t| t.label).collect();
        paint_legend(painter, rect, style, &names, Swatch::Fill);
        let places: Vec<(f32, String)> = layout.ticks.iter().map(|t| (layout.x(*t), value_label(*t))).collect();
        let places: Vec<(f32, &str)> = places.iter().map(|(x, l)| (*x, l.as_str())).collect();
        paint_labels(painter, plot, style, &places);
        let amount = self.amount();
        for (i, (from, to)) in layout.tiers.iter().enumerate() {
            let Some(cell) = layout.tier_rect(i) else { continue };
            let reach = layout.x(amount.clamp(*from, *to));
            if reach > cell.left() {
                let part = Rect::from_min_max(cell.left_top(), pos2(reach, cell.bottom()));
                let corners = [part.left_top(), part.right_top(), part.right_bottom(), part.left_bottom()];
                fill_polygon(painter, &corners, style.fill(i), style.fill_pattern(i), style.edge(i), style);
            }
            painter.rect_stroke(cell, 0.0, Stroke::new(style.line_width, style.edge(i)), egui::StrokeKind::Inside);
        }
        if let Some(cell) = selected.and_then(|i| layout.tier_rect(i)) {
            painter.rect_stroke(
                cell.expand(style.marker_width + style.gap),
                0.0,
                Stroke::new(style.marker_width, style.marker),
                egui::StrokeKind::Outside,
            );
        }
        layout
    }
}
