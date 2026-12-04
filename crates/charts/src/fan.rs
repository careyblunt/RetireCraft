//! The fan: percentile bands over time, a median line and a single line, such as a deterministic path, over a value
//! axis (docs/07 §11.4).
//!
//! It paints only. The caller gives the words (the period labels and a function that writes an axis value) and wraps
//! the painting in its toolkit's component, which owns the focus, the keys and the accessibility node: the chart has
//! no interaction of its own, so a host that checks for widgets made around its runtime finds none here.

use craft_theme::{FontSlot, Rgba, Tokens, contrast_ratio, over};
use egui::epaint::{Mesh, PathStroke, Vertex, WHITE_UV};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::ticks::nice_ticks;

/// One band of the fan: the low and high value at each period, such as the 10th and 90th percentiles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Band {
    /// The lower edge, one value a period.
    pub low: Vec<f64>,
    /// The upper edge, one value a period.
    pub high: Vec<f64>,
}

/// What a fan draws.
#[derive(Clone, Copy, Debug)]
pub struct Fan<'a> {
    labels: &'a [String],
    bands: &'a [Band],
    median: Option<&'a [f64]>,
    line: Option<&'a [f64]>,
}

/// The colours, widths and font of a fan, from theme tokens.
#[derive(Clone, Debug, PartialEq)]
pub struct FanStyle {
    /// The bands' fills, the outer first; a band past the last takes the last. A fill is faint, so it is not what
    /// shows where a band ends: its edges are.
    pub bands: Vec<Color32>,
    /// The line along each band's edges, which holds the non-text contrast over the surface and the fills.
    pub band_edge: Color32,
    /// The median line.
    pub median: Color32,
    /// The single line.
    pub line: Color32,
    /// The grid lines across the plot.
    pub grid: Color32,
    /// The axes' text.
    pub text: Color32,
    /// The marker of the selected period.
    pub marker: Color32,
    /// The width of the median and the single line.
    pub line_width: f32,
    /// The width of a grid line and of a band's edge.
    pub grid_width: f32,
    /// The width of the selected period's marker.
    pub marker_width: f32,
    /// The length of a dash and of the gap after it, for the single line drawn over bands.
    pub dash: (f32, f32),
    /// The axes' font.
    pub font: FontId,
    /// Half the room between the axes' text and the plot.
    pub gap: f32,
}

pub(crate) fn color(rgba: Rgba) -> Color32 {
    let [r, g, b, a] = rgba.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// `rgba` as the painter will blend it: egui keeps colours premultiplied, which moves a translucent fill's channels by a
/// little, enough to tip a contrast that is just above the line below it.
pub(crate) fn painted(rgba: Rgba) -> Rgba {
    Rgba::from(color(rgba))
}

pub(crate) fn family(slot: FontSlot) -> FontFamily {
    match slot {
        FontSlot::Mono => FontFamily::Monospace,
        _ => FontFamily::Proportional,
    }
}

/// The contrast a line, a band's edge or the marker needs against every colour it is drawn over (WCAG 1.4.11,
/// non-text).
pub const LINE_CONTRAST: f64 = 3.0;

/// What the colours are picked to hold: [`LINE_CONTRAST`] with some headroom, so a renderer that blends the fills a
/// little differently (without rounding to 8 bits, say) still keeps every mark at 3:1.
pub(crate) const PICK_CONTRAST: f64 = 3.1;

/// The fills' opacities to try, the strongest first: (outer band, inner band). A fainter fill leaves its edges and the
/// lines over it more contrast; the edges, not the fills, show where a band ends.
const FILL_STEPS: [(f32, f32); 7] =
    [(0.18, 0.30), (0.14, 0.24), (0.10, 0.18), (0.07, 0.13), (0.05, 0.09), (0.03, 0.06), (0.02, 0.04)];

/// The colours a fan's marks are drawn over on `surface`: the surface itself, the outer band's fill over it, and the
/// inner band's fill over that (the inner band lies inside the outer one).
pub fn backdrops(surface: Rgba, fills: &[Rgba]) -> Vec<Rgba> {
    let mut out = vec![surface];
    let mut under = surface;
    for fill in fills {
        under = over(*fill, under);
        out.push(under);
    }
    out
}

/// The lowest contrast of `mark` against any of `backdrops`.
pub fn least_contrast(mark: Rgba, backdrops: &[Rgba]) -> f64 {
    backdrops.iter().map(|b| contrast_ratio(mark, *b)).fold(f64::INFINITY, f64::min)
}

/// The first of `candidates` that holds [`PICK_CONTRAST`] over every backdrop, else the one that comes closest.
pub(crate) fn pick(candidates: &[Rgba], backdrops: &[Rgba]) -> Rgba {
    candidates.iter().copied().find(|c| least_contrast(*c, backdrops) >= PICK_CONTRAST).unwrap_or_else(|| {
        candidates
            .iter()
            .copied()
            .max_by(|a, b| least_contrast(*a, backdrops).total_cmp(&least_contrast(*b, backdrops)))
            .unwrap_or(Rgba([0, 0, 0, 255]))
    })
}

/// The data series and fill strength for the bands on `surface`: the first series, at the strongest fills, whose
/// colour holds [`PICK_CONTRAST`] as an edge over the surface and both fills; else the series and fills that come
/// closest.
fn band_colours(tokens: &Tokens, surface: Rgba) -> (Rgba, [Rgba; 2]) {
    // The data series first, so the bands keep a data colour; normal text last, for a theme whose series are all too
    // close to its surfaces.
    let candidates = tokens.color.data.series.iter().copied().chain([tokens.color.text.normal]);
    let options = candidates.flat_map(|series| {
        FILL_STEPS
            .iter()
            .map(move |(outer, inner)| (series, [painted(series.faded(*outer)), painted(series.faded(*inner))]))
    });
    let score = |(series, fills): &(Rgba, [Rgba; 2])| least_contrast(*series, &backdrops(surface, fills));
    let mut best: Option<((Rgba, [Rgba; 2]), f64)> = None;
    for option in options {
        let s = score(&option);
        if s >= PICK_CONTRAST {
            return option;
        }
        if best.as_ref().is_none_or(|(_, b)| s > *b) {
            best = Some((option, s));
        }
    }
    best.map_or((tokens.color.text.normal, [Rgba([0, 0, 0, 0]); 2]), |(option, _)| option)
}

/// The contrast the axis labels need on the surface (WCAG 1.4.3, text).
pub const TEXT_CONTRAST: f64 = 4.5;

/// The first of `candidates` that holds [`TEXT_CONTRAST`] on `surface`, else the one that comes closest.
pub(crate) fn readable(candidates: &[Rgba], surface: Rgba) -> Rgba {
    candidates.iter().copied().find(|c| contrast_ratio(*c, surface) >= TEXT_CONTRAST).unwrap_or_else(|| {
        candidates
            .iter()
            .copied()
            .max_by(|a, b| contrast_ratio(*a, surface).total_cmp(&contrast_ratio(*b, surface)))
            .unwrap_or(Rgba([0, 0, 0, 255]))
    })
}

impl FanStyle {
    /// [`FanStyle::on_surface`] on the window's background, where craft-ui's shell body draws.
    pub fn from_tokens(tokens: &Tokens) -> FanStyle {
        FanStyle::on_surface(tokens, tokens.color.surface.background)
    }

    /// The style a theme's resolved tokens give on `surface`. Every mark is checked against each colour it is drawn
    /// over, the surface and the bands' fills composited on it, and takes the first token that holds 3:1 on all of
    /// them:
    /// - the bands' edges: the first data series that does, with fills faint enough to let it, else normal text;
    /// - the median: that series, else normal text;
    /// - the single line: normal text, else another data series; dashed over bands so it differs from the median by
    ///   more than colour;
    /// - the selected period's marker: muted text, else normal text, else another data series. Not the focus ring's
    ///   colour, which would read as keyboard focus.
    ///
    /// The grid is the divider and the axes are in the caption role, muted text else normal text, whichever first holds
    /// [`TEXT_CONTRAST`] on the surface.
    pub fn on_surface(tokens: &Tokens, surface: Rgba) -> FanStyle {
        let (series, fills) = band_colours(tokens, surface);
        let under = backdrops(surface, &fills);
        let text = &tokens.color.text;
        let caption = tokens.typography.caption;
        // A text colour first, then normal text, then the data series other than the bands'.
        let others = |first: Rgba| -> Vec<Rgba> {
            [first, text.normal]
                .into_iter()
                .chain(tokens.color.data.series.iter().copied().filter(|c| *c != series))
                .collect()
        };
        FanStyle {
            bands: fills.iter().copied().map(color).collect(),
            band_edge: color(series),
            median: color(pick(&[series, text.normal], &under)),
            line: color(pick(&others(text.normal), &under)),
            grid: color(tokens.color.line.divider),
            text: color(readable(&[text.muted, text.normal], surface)),
            marker: color(pick(&others(text.muted), &under)),
            line_width: tokens.stroke.thick,
            grid_width: tokens.stroke.thin,
            marker_width: tokens.stroke.thick,
            dash: (tokens.stroke.dash, tokens.stroke.dash_gap),
            font: FontId::new(caption.size, family(caption.font)),
            gap: tokens.space.gap.tight,
        }
    }
}

/// Where a fan's parts fall in a rect: the plot, the value range and the grid values.
#[derive(Clone, Debug, PartialEq)]
pub struct FanLayout {
    /// The plot area, inside the axes' text.
    pub plot: Rect,
    /// The value at the plot's bottom.
    pub low: f64,
    /// The value at the plot's top.
    pub high: f64,
    /// The values of the grid lines, rising.
    pub ticks: Vec<f64>,
    /// The number of periods.
    pub periods: usize,
}

impl FanLayout {
    /// The x of period `index`: the plot's left for the first, its right for the last.
    pub fn x(&self, index: usize) -> f32 {
        let last = self.periods.saturating_sub(1).max(1) as f32;
        self.plot.left() + self.plot.width() * (index as f32 / last)
    }

    /// The y of `value`: the plot's bottom for `low`, its top for `high`.
    pub fn y(&self, value: f64) -> f32 {
        let span = (self.high - self.low).max(f64::MIN_POSITIVE);
        let share = ((value - self.low) / span) as f32;
        self.plot.bottom() - self.plot.height() * share
    }

    /// The period nearest `x`, for a pointer over the plot.
    pub fn index_at(&self, x: f32) -> Option<usize> {
        if self.periods == 0 {
            return None;
        }
        let last = self.periods - 1;
        let share = ((x - self.plot.left()) / self.plot.width().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        Some(((share * last as f32).round() as usize).min(last))
    }
}

impl<'a> Fan<'a> {
    /// A fan over periods named `labels`, with nothing drawn yet.
    pub fn new(labels: &'a [String]) -> Self {
        Fan { labels, bands: &[], median: None, line: None }
    }

    /// The bands, the outermost first.
    #[must_use]
    pub fn bands(mut self, bands: &'a [Band]) -> Self {
        self.bands = bands;
        self
    }

    /// The median line.
    #[must_use]
    pub fn median(mut self, median: &'a [f64]) -> Self {
        self.median = Some(median);
        self
    }

    /// A single line, such as a deterministic path: dashed over bands, so it differs from the median by more than
    /// its colour, and solid on its own.
    #[must_use]
    pub fn line(mut self, line: &'a [f64]) -> Self {
        self.line = Some(line);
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

    /// Every finite value drawn.
    fn values(&self) -> impl Iterator<Item = f64> + '_ {
        let bands = self.bands.iter().flat_map(|band| band.low.iter().chain(&band.high));
        bands
            .chain(self.median.into_iter().flatten())
            .chain(self.line.into_iter().flatten())
            .copied()
            .filter(|v| v.is_finite())
    }

    /// The range the value axis covers: every value drawn, and zero.
    pub fn range(&self) -> (f64, f64) {
        self.values().fold((0.0, 0.0), |(low, high), v| (low.min(v), high.max(v)))
    }

    /// Where the parts fall in `rect`, with the value axis's text written by `value_label` and measured by `painter`.
    pub fn layout(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &FanStyle,
        value_label: &dyn Fn(f64) -> String,
    ) -> FanLayout {
        let (low, high) = self.range();
        let ticks = nice_ticks(low, high, 5);
        let (low, high) = match (ticks.first(), ticks.last()) {
            (Some(first), Some(last)) if last > first => (first.min(low), last.max(high)),
            _ => (low, high.max(low + 1.0)),
        };
        let measure = |text: String| painter.layout_no_wrap(text, style.font.clone(), style.text).size();
        let clear = clearance(style);
        let gutter = ticks.iter().map(|v| measure(value_label(*v)).x).fold(0.0, f32::max) + clear;
        let line_height = measure("0".to_owned()).y;
        let plot = Rect::from_min_max(
            pos2(rect.left() + gutter, rect.top() + (line_height / 2.0).max(marker_radius(style))),
            pos2(rect.right() - marker_radius(style).max(style.gap), rect.bottom() - line_height - clear),
        );
        FanLayout { plot, low, high, ticks, periods: self.len() }
    }

    /// Paints the fan into `rect`, with the value axis's text written by `value_label`, and a marker on period
    /// `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &FanStyle,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> FanLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let plot = layout.plot;
        if plot.width() <= 0.0 || plot.height() <= 0.0 {
            return layout;
        }
        let grid = Stroke::new(style.grid_width, style.grid);
        for tick in &layout.ticks {
            let y = layout.y(*tick);
            painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], grid);
            painter.text(
                pos2(plot.left() - clearance(style), y),
                Align2::RIGHT_CENTER,
                value_label(*tick),
                style.font.clone(),
                style.text,
            );
        }
        self.paint_labels(painter, &layout, style);

        let edge = PathStroke::new(style.grid_width, style.band_edge);
        for (i, band) in self.bands.iter().enumerate() {
            let fill = style.bands.get(i).or(style.bands.last()).copied().unwrap_or(style.median);
            painter.add(band_mesh(&layout, band, fill));
            for side in [&band.low, &band.high] {
                painter.add(Shape::line(points(&layout, side), edge.clone()));
            }
        }
        if let Some(median) = self.median {
            painter.add(Shape::line(points(&layout, median), PathStroke::new(style.line_width, style.median)));
        }
        if let Some(line) = self.line {
            let pts = points(&layout, line);
            let stroke = Stroke::new(style.line_width, style.line);
            if self.bands.is_empty() {
                painter.add(Shape::line(pts, PathStroke::from(stroke)));
            } else {
                painter.extend(Shape::dashed_line(&pts, stroke, style.dash.0, style.dash.1));
            }
        }
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            let marker = Stroke::new(style.marker_width, style.marker);
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], marker);
            for series in [self.median, self.line].into_iter().flatten() {
                if let Some(value) = series.get(index).filter(|v| v.is_finite()) {
                    painter.circle_stroke(pos2(x, layout.y(*value)), style.line_width * 2.0, marker);
                }
            }
        }
        layout
    }

    /// The period labels under the plot, as many as fit without touching, always including the first. Each is centred
    /// on its period and kept within the plot's width, so the first and the last are not cut off; one that the
    /// keeping-in would push against the label before it is left out.
    fn paint_labels(&self, painter: &Painter, layout: &FanLayout, style: &FanStyle) {
        let galleys: Vec<_> = self
            .labels
            .iter()
            .map(|label| painter.layout_no_wrap(label.clone(), style.font.clone(), style.text))
            .collect();
        let widest = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
        let step = if self.len() > 1 { layout.plot.width() / (self.len() - 1) as f32 } else { layout.plot.width() };
        let every = ((widest + style.gap * 2.0) / step.max(f32::MIN_POSITIVE)).ceil().max(1.0) as usize;
        let y = layout.plot.bottom() + clearance(style);
        let mut taken = f32::NEG_INFINITY;
        for (i, galley) in galleys.into_iter().enumerate().step_by(every) {
            let width = galley.size().x;
            let left = (layout.x(i) - width / 2.0).min(layout.plot.right() - width).max(layout.plot.left());
            if left < taken + style.gap * 2.0 {
                continue;
            }
            taken = left + width;
            painter.galley(pos2(left, y), galley, style.text);
        }
    }
}

/// How far the selected period's circle reaches from its centre, stroke included.
fn marker_radius(style: &FanStyle) -> f32 {
    style.line_width * 2.0 + style.marker_width / 2.0
}

/// The room between the plot and the axes' text: enough for the marker's circle on the plot's edge, and a gap.
fn clearance(style: &FanStyle) -> f32 {
    (marker_radius(style) + style.gap).max(style.gap * 2.0)
}

/// The points of `series`, skipping values that are not numbers.
fn points(layout: &FanLayout, series: &[f64]) -> Vec<Pos2> {
    series.iter().enumerate().filter(|(_, v)| v.is_finite()).map(|(i, v)| pos2(layout.x(i), layout.y(*v))).collect()
}

/// A band as triangles between its edges, period by period: the area between two lines is not convex, so it can't be
/// one polygon.
fn band_mesh(layout: &FanLayout, band: &Band, fill: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let edges = band.low.iter().zip(&band.high).enumerate().filter(|(_, (l, h))| l.is_finite() && h.is_finite());
    let mut previous: Option<u32> = None;
    for (i, (low, high)) in edges {
        let base = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
        let x = layout.x(i);
        for y in [layout.y(*low), layout.y(*high)] {
            mesh.vertices.push(Vertex { pos: pos2(x, y), uv: WHITE_UV, color: fill });
        }
        if let Some(p) = previous {
            mesh.indices.extend([p, p + 1, base, p + 1, base + 1, base]);
        }
        previous = Some(base);
    }
    mesh
}

/// The room a fan needs at least, from the theme's plot size.
pub fn min_size(tokens: &Tokens) -> egui::Vec2 {
    vec2(tokens.size.plot.width, tokens.size.plot.height)
}
