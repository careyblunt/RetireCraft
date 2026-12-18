//! The timeline: rows of dated points and bars along one time axis (docs/07 §11.4).
//!
//! Times are plain numbers in whatever unit the caller picks (years, or months from a start); the chart knows no
//! calendar, and the caller writes the axis's words. An item whose start is not [`drawable`] is left out. An item with
//! an end is a bar, one without is a point; an end before the start swaps with it, and an end that is not
//! [`drawable`] makes a point.
//!
//! Rows differ by marker shape and by pattern as well as colour, and each is named at its left.
//!
//! Like the fan, a timeline paints and lays out only; it has no focus, keys or accessibility node. The items in time
//! order ([`Timeline::entries`]) are what a keyboard walks; [`Timeline::item_rect`] and [`Timeline::item_at`] place them.

use egui::{Align2, Painter, Rect, Stroke, pos2, vec2};

use crate::frame::paint_labels;
use crate::style::{ChartStyle, drawable, fill_polygon, paint_marker};
use crate::ticks::nice_ticks;

/// One dated item: a point, or a bar when it has an end.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    /// The item's name, in the app's words.
    pub label: &'a str,
    /// When it happens, or starts.
    pub start: f64,
    /// When it ends; `None` for a point.
    pub end: Option<f64>,
}

/// One row: a name and its items, in any order.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    /// The row's name.
    pub label: &'a str,
    /// Its items.
    pub items: &'a [Item<'a>],
}

/// An item, with its row, for a readout or a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<'a> {
    /// Its place in time order (ties by row), which is what [`Timeline::item_rect`] takes.
    pub index: usize,
    /// Its row's index.
    pub row: usize,
    /// Its row's name.
    pub row_label: &'a str,
    /// Its name.
    pub label: &'a str,
    /// When it starts.
    pub start: f64,
    /// When it ends; `None` for a point.
    pub end: Option<f64>,
}

/// One row in numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowSummary<'a> {
    /// The row's name.
    pub label: &'a str,
    /// How many points it has.
    pub points: usize,
    /// How many bars it has.
    pub bars: usize,
}

/// A timeline in numbers, for the app's translated text summary.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineSummary<'a> {
    /// Each row.
    pub rows: Vec<RowSummary<'a>>,
    /// The earliest start.
    pub earliest: Option<f64>,
    /// The latest end or start.
    pub latest: Option<f64>,
}

/// Where a timeline's parts fall in its rect.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineLayout {
    /// The area the rows fill, right of their names.
    pub plot: Rect,
    /// The time at the plot's left.
    pub low: f64,
    /// The time at the plot's right.
    pub high: f64,
    /// The times of the axis's labels, rising.
    pub ticks: Vec<f64>,
    /// The number of rows.
    pub rows: usize,
    /// The height of a row.
    pub row_height: f32,
}

impl TimelineLayout {
    /// The x of `time`: the plot's left for `low`, its right for `high`. Rises with `time`.
    pub fn x(&self, time: f64) -> f32 {
        let span = (self.high - self.low).max(f64::MIN_POSITIVE);
        let share = ((time - self.low) / span) as f32;
        let share = if share.is_finite() { share.clamp(-1e3, 1e3) } else { 0.0 };
        self.plot.left() + self.plot.width() * share
    }

    /// The time at `x`, the inverse of [`TimelineLayout::x`].
    pub fn time_at(&self, x: f32) -> f64 {
        let share = f64::from((x - self.plot.left()) / self.plot.width().max(f32::MIN_POSITIVE));
        self.low + (self.high - self.low) * share
    }

    /// Row `row`'s band, the plot's full width.
    pub fn row_rect(&self, row: usize) -> Rect {
        let top = self.plot.top() + self.row_height * row as f32;
        Rect::from_min_max(pos2(self.plot.left(), top), pos2(self.plot.right(), top + self.row_height))
    }

    /// The row at `y`; `None` outside the rows.
    pub fn row_at(&self, y: f32) -> Option<usize> {
        if self.rows == 0 || y < self.plot.top() || self.row_height <= 0.0 {
            return None;
        }
        let row = ((y - self.plot.top()) / self.row_height) as usize;
        (row < self.rows).then_some(row)
    }
}

/// What a timeline draws.
#[derive(Clone, Copy, Debug)]
pub struct Timeline<'a> {
    rows: &'a [Row<'a>],
}

impl<'a> Timeline<'a> {
    /// A timeline of `rows`, the first at the top.
    pub fn new(rows: &'a [Row<'a>]) -> Self {
        Timeline { rows }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Every item that can be drawn, in time order (ties by row, then as given).
    pub fn entries(&self) -> Vec<Entry<'a>> {
        let mut all: Vec<Entry<'a>> = Vec::new();
        for (row, r) in self.rows.iter().enumerate() {
            for item in r.items.iter().filter(|i| drawable(i.start)) {
                let (start, end) = match item.end.filter(|e| drawable(*e)) {
                    Some(e) => (item.start.min(e), Some(item.start.max(e))),
                    None => (item.start, None),
                };
                all.push(Entry { index: 0, row, row_label: r.label, label: item.label, start, end });
            }
        }
        all.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.row.cmp(&b.row)));
        for (index, e) in all.iter_mut().enumerate() {
            e.index = index;
        }
        all
    }

    /// Entry `index`'s numbers, for a readout; `None` past the last.
    pub fn readout(&self, index: usize) -> Option<Entry<'a>> {
        self.entries().into_iter().nth(index)
    }

    /// Every item as a table row, for the "show as table" view; the same as [`Timeline::entries`].
    pub fn table(&self) -> Vec<Entry<'a>> {
        self.entries()
    }

    /// The timeline in numbers.
    pub fn summary(&self) -> TimelineSummary<'a> {
        let entries = self.entries();
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mine = entries.iter().filter(|e| e.row == i);
                RowSummary {
                    label: r.label,
                    points: mine.clone().filter(|e| e.end.is_none()).count(),
                    bars: mine.filter(|e| e.end.is_some()).count(),
                }
            })
            .collect();
        let earliest = entries.first().map(|e| e.start);
        let latest = entries
            .iter()
            .map(|e| e.end.unwrap_or(e.start))
            .fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.max(t))));
        TimelineSummary { rows, earliest, latest }
    }

    /// The least height [`Timeline::layout`] gives every row its full height in, measured by `painter`: a picture this
    /// high leaves no room unused under the axis.
    pub fn height(&self, painter: &Painter, style: &ChartStyle) -> f32 {
        let line = painter.layout_no_wrap("0".to_owned(), style.font.clone(), style.text).size().y;
        let row_height = style.bar_height.max(line * 2.0);
        style.marker_radius() + row_height * self.rows.len().max(1) as f32 + line + style.clearance()
    }

    /// Where the parts fall in `rect`, measured by `painter`.
    pub fn layout(&self, painter: &Painter, rect: Rect, style: &ChartStyle) -> TimelineLayout {
        let entries = self.entries();
        let low = entries.iter().map(|e| e.start).fold(f64::INFINITY, f64::min);
        let high = entries.iter().map(|e| e.end.unwrap_or(e.start)).fold(f64::NEG_INFINITY, f64::max);
        let (low, high) = if low.is_finite() && high > low {
            (low, high)
        } else if low.is_finite() {
            (low, low + 1.0)
        } else {
            (0.0, 1.0)
        };
        let ticks: Vec<f64> = nice_ticks(low, high, 6);
        let (low, high) = match (ticks.first(), ticks.last()) {
            (Some(a), Some(b)) if b > a => (a.min(low), b.max(high)),
            _ => (low, high),
        };
        let measure = |text: String| painter.layout_no_wrap(text, style.font.clone(), style.text).size();
        let line = measure("0".to_owned()).y;
        let clear = style.clearance();
        let gutter = (self.rows.iter().map(|r| measure(r.label.to_owned()).x).fold(0.0, f32::max) + clear)
            .min(rect.width() / 3.0);
        let top = rect.top() + style.marker_radius();
        let bottom = rect.bottom() - line - clear;
        let rows = self.rows.len();
        let room = ((bottom - top) / rows.max(1) as f32).max(0.0);
        let row_height = room.min(style.bar_height.max(line * 2.0));
        let plot = Rect::from_min_max(
            pos2(rect.left() + gutter, top),
            pos2(rect.right() - style.marker_radius().max(style.gap), top + row_height * rows as f32),
        );
        TimelineLayout { plot, low, high, ticks, rows, row_height }
    }

    /// Where entry `index` (as [`Timeline::entries`] numbers them) is drawn: a bar's rectangle, a point's square.
    pub fn item_rect(&self, layout: &TimelineLayout, style: &ChartStyle, index: usize) -> Option<Rect> {
        let entry = self.readout(index)?;
        Some(entry_rect(layout, style, &entry))
    }

    /// The entry at `pos`, with some give around each so a point can be hit; the nearest if several are.
    pub fn item_at(&self, layout: &TimelineLayout, style: &ChartStyle, pos: egui::Pos2) -> Option<usize> {
        let row = layout.row_at(pos.y)?;
        self.entries()
            .iter()
            .filter(|e| e.row == row)
            .filter_map(|e| {
                let rect = entry_rect(layout, style, e).expand(style.gap);
                rect.contains(pos).then(|| (e.index, (rect.center().x - pos.x).abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Paints the timeline into `rect`, with the axis's text written by `time_label`, and a marker around entry
    /// `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        time_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> TimelineLayout {
        let layout = self.layout(painter, rect, style);
        let plot = layout.plot;
        if !(plot.width() > 0.0 && plot.height() > 0.0) {
            return layout;
        }
        let grid = Stroke::new(style.grid_width, style.grid);
        for tick in &layout.ticks {
            let x = layout.x(*tick);
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], grid);
        }
        for (i, row) in self.rows.iter().enumerate() {
            let band = layout.row_rect(i);
            painter.line_segment([band.left_bottom(), band.right_bottom()], grid);
            painter.text(
                pos2(plot.left() - style.clearance(), band.center().y),
                Align2::RIGHT_CENTER,
                elide(painter, row.label, style, (plot.left() - rect.left() - style.clearance()).max(0.0)),
                style.font.clone(),
                style.text,
            );
        }
        let places: Vec<(f32, String)> = layout.ticks.iter().map(|t| (layout.x(*t), time_label(*t))).collect();
        let places: Vec<(f32, &str)> = places.iter().map(|(x, l)| (*x, l.as_str())).collect();
        paint_labels(painter, plot, style, &places);
        let radius = style.marker_radius();
        for entry in self.entries() {
            let item = entry_rect(&layout, style, &entry);
            if entry.end.is_some() {
                let corners = [item.left_top(), item.right_top(), item.right_bottom(), item.left_bottom()];
                fill_polygon(
                    painter,
                    &corners,
                    style.fill(entry.row),
                    style.fill_pattern(entry.row),
                    style.edge(entry.row),
                    style,
                );
                painter.rect_stroke(
                    item,
                    0.0,
                    Stroke::new(style.grid_width, style.edge(entry.row)),
                    egui::StrokeKind::Inside,
                );
            } else {
                paint_marker(painter, style.marker_of(entry.row), item.center(), radius, style.edge(entry.row));
            }
        }
        if let Some(item) = selected.and_then(|i| self.item_rect(&layout, style, i)) {
            painter.rect_stroke(
                item.expand(style.marker_width + style.gap),
                0.0,
                Stroke::new(style.marker_width, style.marker),
                egui::StrokeKind::Outside,
            );
        }
        layout
    }
}

fn entry_rect(layout: &TimelineLayout, style: &ChartStyle, entry: &Entry<'_>) -> Rect {
    let band = layout.row_rect(entry.row);
    let x0 = layout.x(entry.start);
    match entry.end {
        Some(end) => {
            let height = (band.height() * 0.5).max(1.0);
            Rect::from_center_size(
                pos2((x0 + layout.x(end)) / 2.0, band.center().y),
                vec2((layout.x(end) - x0).max(1.0), height),
            )
        }
        None => Rect::from_center_size(
            pos2(x0, band.center().y),
            vec2(style.marker_radius() * 2.0, style.marker_radius() * 2.0),
        ),
    }
}

/// `text`, cut short with an ellipsis if it is wider than `width`.
fn elide(painter: &Painter, text: &str, style: &ChartStyle, width: f32) -> String {
    let fits = |t: &str| painter.layout_no_wrap(t.to_owned(), style.font.clone(), style.text).size().x <= width;
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| -> String { chars.iter().take(n).chain(std::iter::once(&'\u{2026}')).collect() };
    // The longest prefix that fits with the ellipsis; what fits only gets shorter as the prefix grows.
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits(&cut(mid)) { low = mid } else { high = mid - 1 }
    }
    let best = cut(low);
    if fits(&best) { best } else { String::new() }
}
