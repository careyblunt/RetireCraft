//! The fan: percentile bands over time, a median line and a single line, such as a deterministic path, over a value
//! axis (docs/07 §11.4).
//!
//! It paints only. The caller gives the words (the period labels and a function that writes an axis value) and wraps
//! the painting in its toolkit's component, which owns the focus, the keys and the accessibility node: the chart has
//! no interaction of its own, so a host that checks for widgets made around its runtime finds none here.

use craft_theme::{FontSlot, Rgba, Tokens, contrast_ratio, over};
use egui::epaint::{Mesh, PathStroke, Vertex, WHITE_UV};
use egui::{Color32, FontFamily, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::data::Stats;
use crate::frame::{PlotLayout, paint_labels, paint_value_axis, plan};
use crate::style::{ChartStyle, Palette, accent_tones, drawable};

/// One band of the fan: the low and high value at each period, such as the 10th and 90th percentiles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Band {
    /// The lower edge, one value a period.
    pub low: Vec<f64>,
    /// The upper edge, one value a period.
    pub high: Vec<f64>,
}

/// One band's two edges at a period; an edge that is missing or not [`drawable`] is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BandValues {
    /// The lower edge.
    pub low: Option<f64>,
    /// The upper edge.
    pub high: Option<f64>,
}

/// Everything at one period, for a pointer or keyboard readout.
#[derive(Clone, Debug, PartialEq)]
pub struct FanReadout<'a> {
    /// The period's index.
    pub index: usize,
    /// The period's label.
    pub period: &'a str,
    /// Each band's edges, in band order (the outermost first).
    pub bands: Vec<BandValues>,
    /// The median.
    pub median: Option<f64>,
    /// The single line.
    pub line: Option<f64>,
}

/// The fan's data as a table, for the "show as table" view: a row (a [`FanReadout`]) for each period. The columns are the bands' low and
/// high edges in band order, then the median and the line, for those the fan has.
#[derive(Clone, Debug, PartialEq)]
pub struct FanTable<'a> {
    /// The number of bands, so a band's two columns.
    pub bands: usize,
    /// Whether the fan has a median.
    pub has_median: bool,
    /// Whether the fan has a single line.
    pub has_line: bool,
    /// The periods.
    pub rows: Vec<FanReadout<'a>>,
}

/// One band's edges over the periods, in numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BandSummary {
    /// The lower edge's numbers.
    pub low: Stats,
    /// The upper edge's numbers.
    pub high: Stats,
}

/// A fan in numbers, for the app to put into a translated sentence for the accessibility node.
#[derive(Clone, Debug, PartialEq)]
pub struct FanSummary<'a> {
    /// The number of periods; zero for a fan with nothing to show.
    pub periods: usize,
    /// The first period's label.
    pub first_period: Option<&'a str>,
    /// The last period's label.
    pub last_period: Option<&'a str>,
    /// Each band, in band order.
    pub bands: Vec<BandSummary>,
    /// The median's numbers, when the fan has one.
    pub median: Option<Stats>,
    /// The single line's numbers, when the fan has one.
    pub line: Option<Stats>,
}

/// The value at `index` of a series, when it has one that can be drawn.
fn at(series: &[f64], index: usize) -> Option<f64> {
    series.get(index).copied().filter(|v| drawable(*v))
}

/// What a fan draws.
#[derive(Clone, Copy, Debug)]
pub struct Fan<'a> {
    labels: &'a [String],
    bands: &'a [Band],
    median: Option<&'a [f64]>,
    line: Option<&'a [f64]>,
}

/// The colours only a fan has, from theme tokens: its nested bands, their edge, the median, the single line and the
/// selected period's marker. Each is checked against the colours the nested bands put under it, which a [`ChartStyle`]
/// never has. The widths, grid, text, dash, font and gap are the [`ChartStyle`]'s.
#[derive(Clone, Debug, PartialEq)]
pub struct FanColours {
    /// The bands' fills, the outer first; a band past the last takes the last. A fill is faint, so it is not what
    /// shows where a band ends: its edges are.
    pub bands: Vec<Color32>,
    /// The line along each band's edges, which holds the non-text contrast over the surface and the fills.
    pub band_edge: Color32,
    /// The median line.
    pub median: Color32,
    /// The single line.
    pub line: Color32,
    /// The marker of the selected period.
    pub marker: Color32,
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

/// The faintest outer band an accent tone's bands are first tried at, as an opacity, so the bands show as tints and not
/// as the bare surface.
const ACCENT_MIN_BAND_OPACITY: f32 = 0.10;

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

/// The colours the bands' edges may take in `palette`, the first preferred: the data series, so the bands keep a data
/// colour, or the [`accent_tones`].
fn band_candidates(tokens: &Tokens, palette: Palette) -> Vec<Rgba> {
    match palette {
        Palette::Data => tokens.color.data.series.to_vec(),
        Palette::Accent => accent_tones(tokens).to_vec(),
    }
}

/// The series colour and fill strength for the bands on `surface`: the first of `candidates`, at the strongest fills,
/// whose colour holds [`PICK_CONTRAST`] as an edge over the surface and both fills; else the colour and fills that come
/// closest. The fills are faint tints of that colour.
///
/// With [`Palette::Accent`], a tone is first tried only at fills that still show ([`ACCENT_MIN_BAND_OPACITY`]) and leave normal
/// text its contrast: where the strong accent would hold only over fills too faint to see, a lighter accent tone takes
/// the edges and the fills are tints of it.
fn band_colours(
    tokens: &Tokens,
    surface: Rgba,
    candidates: &[Rgba],
    palette: Palette,
    bands: usize,
) -> (Rgba, Vec<Rgba>) {
    type Choice = (Rgba, Vec<Rgba>);
    // The fills step from the outer band's opacity to the inner one's, evenly; with two bands they are the two.
    let fills_of = |series: Rgba, (outer, inner): (f32, f32)| -> Vec<Rgba> {
        let last = bands.saturating_sub(1).max(1);
        (0..bands)
            .map(|i| {
                let opacity = if i == 0 {
                    outer
                } else if i >= last {
                    inner
                } else {
                    outer + (inner - outer) * (i as f32) / (last as f32)
                };
                painted(series.faded(opacity))
            })
            .collect()
    };
    let score = |(series, fills): &Choice| least_contrast(*series, &backdrops(surface, fills));
    if palette == Palette::Accent {
        let firm = FILL_STEPS.iter().filter(|(outer, _)| *outer >= ACCENT_MIN_BAND_OPACITY);
        let mut firm =
            candidates.iter().flat_map(|series| firm.clone().map(|step| (*series, fills_of(*series, *step))));
        // The single line and the marker, in normal text, must still hold over the firmer fills.
        let text_holds =
            |(_, fills): &Choice| least_contrast(tokens.color.text.normal, &backdrops(surface, fills)) >= PICK_CONTRAST;
        if let Some(option) = firm.find(|o| score(o) >= PICK_CONTRAST && text_holds(o)) {
            return option;
        }
    }
    // Normal text last, for a theme whose candidates are all too close to its surfaces.
    let candidates = candidates.iter().copied().chain([tokens.color.text.normal]);
    let options = candidates.flat_map(|series| FILL_STEPS.iter().map(move |step| (series, fills_of(series, *step))));
    let mut best: Option<(Choice, f64)> = None;
    for option in options {
        let s = score(&option);
        if s >= PICK_CONTRAST {
            return option;
        }
        if best.as_ref().is_none_or(|(_, b)| s > *b) {
            best = Some((option, s));
        }
    }
    best.map_or((tokens.color.text.normal, vec![Rgba([0, 0, 0, 0]); bands]), |(option, _)| option)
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

impl FanColours {
    /// [`FanColours::on_surface`] on the window's background, where craft-ui's shell body draws.
    pub fn from_tokens(tokens: &Tokens) -> FanColours {
        FanColours::on_surface(tokens, tokens.color.surface.background)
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
    /// The grid, text, widths, dash, font and gap are [`ChartStyle::on_surface`]'s.
    pub fn on_surface(tokens: &Tokens, surface: Rgba) -> FanColours {
        FanColours::on_surface_in(tokens, surface, Palette::Data)
    }

    /// [`FanColours::on_surface`] with the bands and median taken from `palette`. With [`Palette::Accent`] the bands'
    /// edges and the median take the first [`accent_tones`] tone that holds 3:1 over the surface and fills that still
    /// show (the strong accent where it can, a lighter accent tone where it can't), the fills are faint tints of that
    /// tone, and a mark that needs another colour falls back on other accent tones, not the data series.
    pub fn on_surface_in(tokens: &Tokens, surface: Rgba, palette: Palette) -> FanColours {
        FanColours::on_surface_with_bands(tokens, surface, palette, 2)
    }

    /// [`FanColours::on_surface_in`] for a fan of `bands` nested bands (at least 2; fewer are taken as 2): their fills
    /// step from the outer band's opacity to the inner one's, and each mark is checked against every fill laid over the
    /// ones outside it. With 2 bands this is [`FanColours::on_surface_in`].
    pub fn on_surface_with_bands(tokens: &Tokens, surface: Rgba, palette: Palette, bands: usize) -> FanColours {
        let spare = band_candidates(tokens, palette);
        let (series, fills) = band_colours(tokens, surface, &spare, palette, bands.max(2));
        let under = backdrops(surface, &fills);
        let text = &tokens.color.text;
        // A text colour first, then normal text, then the palette's colours other than the bands'.
        let others = |first: Rgba| -> Vec<Rgba> {
            [first, text.normal].into_iter().chain(spare.iter().copied().filter(|c| *c != series)).collect()
        };
        FanColours {
            bands: fills.iter().copied().map(color).collect(),
            band_edge: color(series),
            median: color(pick(&[series, text.normal], &under)),
            line: color(pick(&others(text.normal), &under)),
            marker: color(pick(&others(text.muted), &under)),
        }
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

    fn band_values(&self, index: usize) -> Vec<BandValues> {
        self.bands.iter().map(|b| BandValues { low: at(&b.low, index), high: at(&b.high, index) }).collect()
    }

    /// The values at period `index`, for a readout; `None` past the last period.
    pub fn readout(&self, index: usize) -> Option<FanReadout<'a>> {
        let period = self.labels.get(index)?.as_str();
        Some(FanReadout {
            index,
            period,
            bands: self.band_values(index),
            median: self.median.and_then(|m| at(m, index)),
            line: self.line.and_then(|l| at(l, index)),
        })
    }

    /// Every value as a table, for the "show as table" view: a row for each period.
    pub fn table(&self) -> FanTable<'a> {
        let rows = (0..self.len()).filter_map(|i| self.readout(i)).collect();
        FanTable { bands: self.bands.len(), has_median: self.median.is_some(), has_line: self.line.is_some(), rows }
    }

    /// The fan in numbers, for the app's translated text summary.
    pub fn summary(&self) -> FanSummary<'a> {
        let stats = |series: &[f64]| Stats::of((0..self.len()).map(|i| at(series, i)));
        FanSummary {
            periods: self.len(),
            first_period: self.labels.first().map(String::as_str),
            last_period: self.labels.last().map(String::as_str),
            bands: self.bands.iter().map(|b| BandSummary { low: stats(&b.low), high: stats(&b.high) }).collect(),
            median: self.median.map(stats),
            line: self.line.map(stats),
        }
    }

    /// Every value drawn: the [`drawable`] ones.
    fn values(&self) -> impl Iterator<Item = f64> + '_ {
        let bands = self.bands.iter().flat_map(|band| band.low.iter().chain(&band.high));
        bands
            .chain(self.median.into_iter().flatten())
            .chain(self.line.into_iter().flatten())
            .copied()
            .filter(|v| drawable(*v))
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
        style: &ChartStyle,
        value_label: &dyn Fn(f64) -> String,
    ) -> PlotLayout {
        let plan = plan(painter, rect, style, self.range(), value_label, &[]);
        PlotLayout {
            plot: plan.plot,
            low: plan.low,
            high: plan.high,
            ticks: plan.ticks,
            periods: self.len(),
            slots: false,
            places: Vec::new(),
            marks: Vec::new(),
            more: Vec::new(),
            drawn: Vec::new(),
        }
    }

    /// Paints the fan into `rect`, with the value axis's text written by `value_label`, and a marker on period
    /// `selected`.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &ChartStyle,
        colours: &FanColours,
        value_label: &dyn Fn(f64) -> String,
        selected: Option<usize>,
    ) -> PlotLayout {
        let layout = self.layout(painter, rect, style, value_label);
        let plot = layout.plot;
        if plot.width() <= 0.0 || plot.height() <= 0.0 {
            return layout;
        }
        paint_value_axis(painter, &layout, style, value_label);
        let labels: Vec<(f32, &str)> = self.labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
        paint_labels(painter, plot, style, &labels);

        let edge = PathStroke::new(style.grid_width, colours.band_edge);
        for (i, band) in self.bands.iter().enumerate() {
            let fill = colours.bands.get(i).or(colours.bands.last()).copied().unwrap_or(colours.median);
            painter.add(band_mesh(&layout, band, fill));
            for side in [&band.low, &band.high] {
                painter.add(Shape::line(points(&layout, side), edge.clone()));
            }
        }
        if let Some(median) = self.median {
            painter.add(Shape::line(points(&layout, median), PathStroke::new(style.line_width, colours.median)));
        }
        if let Some(line) = self.line {
            let pts = points(&layout, line);
            let stroke = Stroke::new(style.line_width, colours.line);
            if self.bands.is_empty() {
                painter.add(Shape::line(pts, PathStroke::from(stroke)));
            } else {
                painter.extend(Shape::dashed_line(&pts, stroke, style.dash.0, style.dash.1));
            }
        }
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            let marker = Stroke::new(style.marker_width, colours.marker);
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], marker);
            for series in [self.median, self.line].into_iter().flatten() {
                if let Some(value) = series.get(index).filter(|v| drawable(**v)) {
                    painter.circle_stroke(pos2(x, layout.y(*value)), style.line_width * 2.0, marker);
                }
            }
        }
        layout
    }
}

/// The points of `series`, skipping values that are not numbers.
fn points(layout: &PlotLayout, series: &[f64]) -> Vec<Pos2> {
    series.iter().enumerate().filter(|(_, v)| drawable(**v)).map(|(i, v)| pos2(layout.x(i), layout.y(*v))).collect()
}

/// A band as triangles between its edges, period by period: the area between two lines is not convex, so it can't be
/// one polygon.
fn band_mesh(layout: &PlotLayout, band: &Band, fill: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let edges = band.low.iter().zip(&band.high).enumerate().filter(|(_, (l, h))| drawable(**l) && drawable(**h));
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
