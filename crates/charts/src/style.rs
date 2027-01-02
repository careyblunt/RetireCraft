//! The look the stacked, bar, line, histogram and timeline charts share: colours picked from theme tokens so every mark
//! holds its contrast, and the patterns, dashes and marker shapes that tell series apart when colour does not.

use craft_theme::{Rgba, Tokens, over};
use egui::epaint::{Mesh, PathStroke, Vertex, WHITE_UV};
use egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::fan::{PICK_CONTRAST, color, family, least_contrast, painted, pick, readable};

/// Where a chart takes its series colours from. Every chart takes the theme's data series unless its caller opts into
/// another palette, so choosing one for a chart leaves the others as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Palette {
    /// The theme's categorical data series (`data.series`), one colour a series.
    #[default]
    Data,
    /// Tones of the app's accent: the strong accent on the marks, where it holds its contrast, and light tints of it on
    /// the fills. One hue, so series differ by pattern, dash and marker alone.
    Accent,
}

/// The accent tones a mark may take, the strong one first: `accent.strong` (the strong accent the lead chose for small
/// marks, #359), then the lighter tones a dark theme gives its accent, for a surface the strong one is too close to.
// craft-libs CL-25: craft-theme has no accent-based data ramp, so the accent palette is built here from the accent
// tokens, its fills by fading them.
pub fn accent_tones(tokens: &Tokens) -> [Rgba; 5] {
    let a = &tokens.color.accent;
    [a.strong, a.solid, a.border, a.on_soft, a.text]
}

/// The fill pattern of a series, drawn as lines in the series' edge colour, so two series differ by more than colour.
/// Eight, as many as the theme has data series; a ninth series repeats the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// No lines: the fill alone.
    Solid,
    /// Lines rising to the right.
    Diagonal,
    /// Lines falling to the right.
    AntiDiagonal,
    /// Horizontal lines.
    Horizontal,
    /// Vertical lines.
    Vertical,
    /// Both diagonals.
    Cross,
    /// Horizontal and vertical lines.
    Grid,
    /// Rising lines, twice as close.
    Dense,
}

impl Pattern {
    /// Every pattern, in the order series take them.
    pub const ALL: [Pattern; 8] = [
        Pattern::Solid,
        Pattern::Diagonal,
        Pattern::AntiDiagonal,
        Pattern::Horizontal,
        Pattern::Vertical,
        Pattern::Cross,
        Pattern::Grid,
        Pattern::Dense,
    ];

    /// The line families: the unit normal of the lines and how far apart they lie, in multiples of the pattern gap.
    fn families(self) -> &'static [([f32; 2], f32)] {
        const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
        match self {
            Pattern::Solid => &[],
            Pattern::Diagonal => &[([D, D], 1.0)],
            Pattern::AntiDiagonal => &[([D, -D], 1.0)],
            Pattern::Horizontal => &[([0.0, 1.0], 1.0)],
            Pattern::Vertical => &[([1.0, 0.0], 1.0)],
            Pattern::Cross => &[([D, D], 1.5), ([D, -D], 1.5)],
            Pattern::Grid => &[([0.0, 1.0], 1.5), ([1.0, 0.0], 1.5)],
            Pattern::Dense => &[([D, D], 0.5)],
        }
    }
}

/// How a line is drawn, so line series differ by more than colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dash {
    /// Unbroken.
    Solid,
    /// Dashes.
    Dashed,
    /// Short dashes, close together.
    Dotted,
    /// Long dashes.
    Long,
}

/// The shape at a point of a line, or at a point on a timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Marker {
    /// A circle.
    Circle,
    /// A square.
    Square,
    /// A diamond.
    Diamond,
    /// A triangle pointing up.
    Triangle,
}

/// The colours, widths, patterns and font of the stacked, bar, line, histogram, band bar and timeline charts, from
/// theme tokens. Series `i` takes entry `i` of each list, and a series past the end wraps round.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartStyle {
    /// The fill of each series. Faint: it is not what shows a mark, its edge and pattern are.
    pub fills: Vec<Color32>,
    /// The edge and pattern lines of each series, which hold the non-text contrast over the surface and every fill.
    pub edges: Vec<Color32>,
    /// The line of each line series, which holds the non-text contrast over the surface.
    pub lines: Vec<Color32>,
    /// The grid lines across the plot.
    pub grid: Color32,
    /// The axes' and legend's text.
    pub text: Color32,
    /// The marker of the selected period or item.
    pub marker: Color32,
    /// The line over a stacked chart's bars ([`crate::Overline`]), which holds the non-text contrast over the surface
    /// and every fill it crosses.
    pub overline: Color32,
    /// The rules and outlines of a chart's marks ([`crate::Overlay`]): the divider, the zero line, an event mark's box
    /// and a stage's pattern. It holds the non-text contrast over the surface and every fill.
    pub rule: Color32,
    /// The surface the chart is drawn on, which the boxes of event marks are filled with so a stem passing behind one
    /// is hidden.
    pub surface: Color32,
    /// The width of a line series and of a bar's outline.
    pub line_width: f32,
    /// The width of a grid line, an area's edge and a pattern's lines.
    pub grid_width: f32,
    /// The width of the selected marker.
    pub marker_width: f32,
    /// The length of a dash and of the gap after it.
    pub dash: (f32, f32),
    /// The distance between a pattern's lines.
    pub pattern_gap: f32,
    /// The thickness of the band bar's bar.
    pub bar_height: f32,
    /// The widest a stacked bar's column is drawn. A period with more room than this, one of a few, keeps a column
    /// this wide in the middle of its slot, so one period does not fill the plot.
    pub bar_width: f32,
    /// The narrowest a stacked bar's column is drawn where its neighbours leave it room (periods placed by date);
    /// crowded columns are narrower rather than moved off their dates.
    pub min_bar_width: f32,
    /// The axes' and legend's font.
    pub font: FontId,
    /// Half the room between the axes' text and the plot; also the gap between bars.
    pub gap: f32,
    /// Where the series colours came from.
    pub palette: Palette,
    /// Whether fills carry their series' pattern (#556): on from the constructors, set by the app's "Patterns on
    /// charts" setting through [`ChartStyle::with_patterns`]. Off, a fill is its colour alone, its swatch too, and a
    /// stage's strip a plain fill; lines keep their dashes and markers, and a recorded period, which has no fill, keeps
    /// its pattern lines either way.
    pub patterns: bool,
}

/// The fill opacities to try, the strongest first. A fainter fill leaves the edges more contrast.
const FILL_STEPS: [f32; 8] = [0.40, 0.32, 0.25, 0.18, 0.13, 0.09, 0.06, 0.03];

/// The faintest fill an accent tone is first tried at, as an opacity, so the fill shows as a tint and not as the bare
/// surface.
const ACCENT_MIN_FILL_OPACITY: f32 = 0.18;

/// The colours a mark is drawn over: `surface`, then each of `fills` over it. (The charts here never lay one fill over
/// another; the fan's `backdrops` is for bands that do.)
pub fn fill_backdrops(surface: Rgba, fills: &[Rgba]) -> Vec<Rgba> {
    std::iter::once(surface).chain(fills.iter().map(|f| over(*f, surface))).collect()
}

impl ChartStyle {
    /// [`ChartStyle::on_surface`] on the window's background, where craft-ui's shell body draws.
    pub fn from_tokens(tokens: &Tokens) -> ChartStyle {
        ChartStyle::on_surface(tokens, tokens.color.surface.background)
    }

    /// The style a theme's resolved tokens give on `surface`. Series `i` takes data series `i`; every mark takes the
    /// first token that holds 3:1 over the surface and every fill it can lie on, else the best it can:
    /// - the edge (and pattern) of series `i`: its data colour, else normal text, else another data colour; the fills
    ///   are the strongest of a few opacities that lets every edge hold;
    /// - the line of series `i`: the same, over the surface alone;
    /// - the selected marker: muted text, else normal text, else a data colour. Not the focus ring's colour, which
    ///   would read as keyboard focus.
    ///
    /// The grid is the divider and the text is in the caption role, muted text else normal text, whichever first holds
    /// [`TEXT_CONTRAST`] on the surface.
    pub fn on_surface(tokens: &Tokens, surface: Rgba) -> ChartStyle {
        ChartStyle::on_surface_in(tokens, surface, Palette::Data)
    }

    /// [`ChartStyle::on_surface`] with the series colours taken from `palette`. With [`Palette::Accent`] there is one
    /// series colour, which every series takes: the first [`accent_tones`] tone (the strong accent first) that holds
    /// 3:1 over the surface and a tint of itself that still shows, the tint as the fill; other accent tones, not the
    /// data series, where a mark needs another colour. The grid, text, widths, patterns and font don't change with the
    /// palette.
    pub fn on_surface_in(tokens: &Tokens, surface: Rgba, palette: Palette) -> ChartStyle {
        let text = &tokens.color.text;
        let (data, spare): (Vec<Rgba>, Vec<Rgba>) = match palette {
            Palette::Data => (tokens.color.data.series.to_vec(), tokens.color.data.series.to_vec()),
            Palette::Accent => {
                let tones = accent_tones(tokens);
                (vec![pick(&tones, &[surface])], tones.to_vec())
            }
        };
        let data = &data;
        let candidates = |i: usize| -> Vec<Rgba> {
            data.get(i)
                .copied()
                .into_iter()
                .chain([text.normal])
                .chain(spare.iter().copied().filter(|c| Some(c) != data.get(i)))
                .collect()
        };
        let choose = |step: f32| -> (Vec<Rgba>, Vec<Rgba>, f64) {
            let fills: Vec<Rgba> = data.iter().map(|s| painted(s.faded(step))).collect();
            let under = fill_backdrops(surface, &fills);
            let edges: Vec<Rgba> = (0..data.len()).map(|i| pick(&candidates(i), &under)).collect();
            let score = edges.iter().map(|e| least_contrast(*e, &under)).fold(f64::INFINITY, f64::min);
            (fills, edges, score)
        };
        // The accent palette keeps its own tone on the edges and fades the fill until that tone holds: the strong
        // accent on the small marks, a light tint on the area (#359). Only where no fill lets it does an edge take
        // another colour.
        let own = |tones: &[Rgba], step: f32| -> (Vec<Rgba>, Vec<Rgba>, f64) {
            let fills: Vec<Rgba> = tones.iter().map(|s| painted(s.faded(step))).collect();
            let under = fill_backdrops(surface, &fills);
            let score = tones.iter().map(|e| least_contrast(*e, &under)).fold(f64::INFINITY, f64::min);
            (fills, tones.to_vec(), score)
        };
        let mut best: Option<(Vec<Rgba>, Vec<Rgba>, f64)> = match palette {
            Palette::Data => None,
            Palette::Accent => {
                // Each tone at fills that still show, the strong accent first; then the tone that holds on the
                // surface, at any fill.
                let firm = FILL_STEPS.iter().filter(|s| **s >= ACCENT_MIN_FILL_OPACITY);
                let tones = accent_tones(tokens);
                let firm = tones.iter().flat_map(|t| firm.clone().map(move |s| (*t, *s)));
                firm.map(|(tone, step)| own(&[tone], step))
                    .chain(FILL_STEPS.iter().map(|s| own(data, *s)))
                    .find(|o| o.2 >= PICK_CONTRAST)
            }
        };
        if best.is_none() {
            for step in FILL_STEPS {
                let option = choose(step);
                if option.2 >= PICK_CONTRAST {
                    best = Some(option);
                    break;
                }
                if best.as_ref().is_none_or(|b| option.2 > b.2) {
                    best = Some(option);
                }
            }
        }
        let (fills, edges, _) = best.unwrap_or_default();
        let alone = [surface];
        let lines: Vec<Color32> = (0..data.len()).map(|i| color(pick(&candidates(i), &alone))).collect();
        let others =
            |first: Rgba| -> Vec<Rgba> { [first, text.normal].into_iter().chain(spare.iter().copied()).collect() };
        let under = fill_backdrops(surface, &fills);
        let caption = tokens.typography.caption;
        ChartStyle {
            fills: fills.iter().copied().map(color).collect(),
            edges: edges.iter().copied().map(color).collect(),
            lines,
            grid: color(tokens.color.line.divider),
            text: color(readable(&[text.muted, text.normal], surface)),
            marker: color(pick(&others(text.muted), &under)),
            overline: color(pick(&others(text.normal), &under)),
            rule: color(pick(&others(text.muted), &under)),
            surface: color(surface),
            line_width: tokens.stroke.thick,
            grid_width: tokens.stroke.thin,
            marker_width: tokens.stroke.thick,
            dash: (tokens.stroke.dash, tokens.stroke.dash_gap),
            pattern_gap: tokens.space.gap.item.max(tokens.stroke.dash),
            bar_height: tokens.size.control.md,
            bar_width: tokens.size.control.md * 2.0,
            min_bar_width: tokens.size.control.md / 4.0,
            font: FontId::new(caption.size, family(caption.font)),
            gap: tokens.space.gap.tight,
            palette,
            patterns: true,
        }
    }

    /// The style with fill patterns on or off (#556). A chart on [`Palette::Accent`] keeps them whatever `on` says: its
    /// series share one hue, so without patterns its fills could not be told apart.
    #[must_use]
    pub fn with_patterns(mut self, on: bool) -> ChartStyle {
        self.patterns = on || self.palette == Palette::Accent;
        self
    }

    /// Series `i`'s entry of `list`, wrapping round; transparent when the list is empty.
    fn nth(list: &[Color32], i: usize) -> Color32 {
        list.get(i.checked_rem(list.len()).unwrap_or(0)).copied().unwrap_or(Color32::TRANSPARENT)
    }

    /// The fill of series `i`.
    pub fn fill(&self, i: usize) -> Color32 {
        Self::nth(&self.fills, i)
    }

    /// The edge of series `i`.
    pub fn edge(&self, i: usize) -> Color32 {
        Self::nth(&self.edges, i)
    }

    /// The line of series `i`.
    pub fn line(&self, i: usize) -> Color32 {
        Self::nth(&self.lines, i)
    }

    /// The pattern of series `i`: its own, whether or not fills show it. A recorded period, drawn hollow, shows it
    /// always (#556).
    pub fn pattern(&self, i: usize) -> Pattern {
        let all = Pattern::ALL;
        all.get(i.checked_rem(all.len()).unwrap_or(0)).copied().unwrap_or(Pattern::Solid)
    }

    /// The pattern series `i`'s fill and swatch carry: its own with [`ChartStyle::patterns`] on. Off (#556), none for a
    /// series with a colour of its own; a series past the last colour, whose colour repeats an earlier series', keeps a
    /// pattern with lines, one for each time the colours have come round, so no two series look the same (#201).
    pub fn fill_pattern(&self, i: usize) -> Pattern {
        if self.patterns {
            return self.pattern(i);
        }
        let colours = self.fills.len();
        let round = i.checked_div(colours).unwrap_or(0);
        if round == 0 {
            return Pattern::Solid;
        }
        // Every pattern but the plain one, which the first series of each colour has.
        let lined = Pattern::ALL.len() - 1;
        Pattern::ALL.get(1 + (round - 1) % lined).copied().unwrap_or(Pattern::Diagonal)
    }

    /// Whether a chart of `series` series has some that share a colour with an earlier one, which are told apart by a
    /// pattern even with [`ChartStyle::patterns`] off ([`ChartStyle::fill_pattern`]).
    pub fn colours_repeat(&self, series: usize) -> bool {
        series > self.fills.len()
    }

    /// How line series `i` is dashed. With [`ChartStyle::marker_of`], the first eight series each get a pair no other
    /// has.
    pub fn dash_of(&self, i: usize) -> Dash {
        const ALL: [Dash; 4] = [Dash::Solid, Dash::Dashed, Dash::Dotted, Dash::Long];
        ALL.get((i % 4 + i / 4) % 4).copied().unwrap_or(Dash::Solid)
    }

    /// The marker shape of series `i`.
    pub fn marker_of(&self, i: usize) -> Marker {
        const ALL: [Marker; 4] = [Marker::Circle, Marker::Square, Marker::Diamond, Marker::Triangle];
        ALL.get(i % 4).copied().unwrap_or(Marker::Circle)
    }

    /// How the line over a stacked chart's bars is dashed: by its own dash, as no bar has one.
    pub fn overline_dash(&self) -> Dash {
        Dash::Long
    }

    /// The marker shape on the line over a stacked chart's bars at each period.
    pub fn overline_marker(&self) -> Marker {
        Marker::Diamond
    }

    /// The reach of a marker shape from its centre.
    pub fn marker_radius(&self) -> f32 {
        self.line_width * 2.0 + self.marker_width / 2.0
    }

    /// How far the frame round a selected timeline item reaches beyond the item: its gap and its stroke, drawn outside.
    /// An app's focus ring on the same item reaches as far, so a name is kept this far from every item.
    pub fn frame_reach(&self) -> f32 {
        self.marker_width * 2.0 + self.gap
    }

    /// The room between the plot and the axes' text.
    pub(crate) fn clearance(&self) -> f32 {
        (self.marker_radius() + self.gap).max(self.gap * 2.0)
    }
}

/// Whether `v` can be drawn: a finite number small enough that arithmetic on a few of them cannot overflow. Anything
/// else (NaN, infinite, beyond ±1e100) counts as missing in every chart here.
pub fn drawable(v: f64) -> bool {
    v.is_finite() && v.abs() <= 1e100
}

/// Fills the polygon `corners` (convex, in either winding) with `fill`, then its pattern lines in `edge`.
pub(crate) fn fill_polygon(
    painter: &Painter,
    corners: &[Pos2],
    fill: Color32,
    pattern: Pattern,
    edge: Color32,
    style: &ChartStyle,
) {
    if corners.len() < 3 || corners.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return;
    }
    let mut mesh = Mesh::default();
    for p in corners {
        mesh.vertices.push(Vertex { pos: *p, uv: WHITE_UV, color: fill });
    }
    for k in 1..corners.len().saturating_sub(1) {
        let k = u32::try_from(k).unwrap_or(0);
        mesh.indices.extend([0, k, k + 1]);
    }
    painter.add(mesh);
    hatch(painter, corners, pattern, edge, style);
}

/// Paints one bar, `rect`, as the charts' bars are painted: the fill and pattern of series `series`, and its edge. For an
/// app that lays bars over a chart's own axes, such as counts under a [`crate::Line`] on the same periods.
pub fn paint_bar(painter: &Painter, rect: egui::Rect, style: &ChartStyle, series: usize) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    fill_polygon(painter, &corners, style.fill(series), style.fill_pattern(series), style.edge(series), style);
    painter.rect_stroke(rect, 0.0, egui::Stroke::new(style.grid_width, style.edge(series)), egui::StrokeKind::Inside);
}

/// The pattern's lines over the convex polygon `corners`, anchored to the screen's origin so they carry on from one
/// polygon to the next.
pub(crate) fn hatch(painter: &Painter, corners: &[Pos2], pattern: Pattern, edge: Color32, style: &ChartStyle) {
    let area: f32 = corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    if !area.is_finite() || area.abs() < f32::EPSILON {
        return;
    }
    let sign = area.signum();
    let stroke = Stroke::new(style.grid_width, edge);
    let reach = corners.iter().fold(0.0f32, |m, p| m.max(p.x.abs()).max(p.y.abs())) * 2.0 + 1.0;
    for (normal, spacing) in pattern.families() {
        let step = (style.pattern_gap * spacing).max(1.0);
        let n = vec2(normal[0], normal[1]);
        let along = vec2(-n.y, n.x);
        let offsets = corners.iter().map(|p| p.x * n.x + p.y * n.y);
        let (low, high) = offsets.fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), o| (l.min(o), h.max(o)));
        let (first, last) = ((low / step).ceil(), (high / step).floor());
        if (last - first).is_nan() || last - first >= 4000.0 {
            continue;
        }
        let mut k = first;
        while k <= last {
            let origin = pos2(0.0, 0.0) + n * (k * step);
            if let Some((a, b)) = clip(corners, sign, origin, along, reach) {
                painter.line_segment([a, b], stroke);
            }
            k += 1.0;
        }
    }
}

/// The part of the line `origin + t * dir`, `t` within ±`reach`, inside the convex polygon (Cyrus-Beck).
fn clip(corners: &[Pos2], sign: f32, origin: Pos2, dir: egui::Vec2, reach: f32) -> Option<(Pos2, Pos2)> {
    let (mut enter, mut leave) = (-reach, reach);
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let edge = *b - *a;
        let inside = |p: Pos2| (edge.x * (p.y - a.y) - edge.y * (p.x - a.x)) * sign;
        let at_origin = inside(origin);
        let slope = (edge.x * dir.y - edge.y * dir.x) * sign;
        if slope.abs() < 1e-6 {
            if at_origin < 0.0 {
                return None;
            }
            continue;
        }
        let t = -at_origin / slope;
        if slope > 0.0 {
            enter = enter.max(t);
        } else {
            leave = leave.min(t);
        }
    }
    (enter < leave).then(|| (origin + dir * enter, origin + dir * leave))
}

/// A line through `points` in `dash`, solid when the dash lengths are not usable.
pub(crate) fn dashed(painter: &Painter, points: Vec<Pos2>, stroke: Stroke, dash: Dash, style: &ChartStyle) {
    dashed_from(painter, points, stroke, dash, style, 0.0);
}

/// [`dashed`], starting `phase` of the way (0 to 1) through a dash and its gap, so that many lines that start at the same
/// place don't put their dashes in the same columns.
pub(crate) fn dashed_from(
    painter: &Painter,
    points: Vec<Pos2>,
    stroke: Stroke,
    dash: Dash,
    style: &ChartStyle,
    phase: f32,
) {
    let (on, off) = style.dash;
    let lengths = match dash {
        Dash::Solid => None,
        Dash::Dashed => Some((on, off)),
        Dash::Dotted => Some((stroke.width.max(1.0), off)),
        Dash::Long => Some((on * 2.0, off)),
    };
    match lengths.filter(|(a, b)| *a > 0.5 && *b > 0.5 && a.is_finite() && b.is_finite()) {
        Some((a, b)) if points.len() >= 2 => {
            painter.extend(Shape::dashed_line_with_offset(&points, stroke, &[a], &[b], phase.fract() * (a + b)));
        }
        _ => {
            painter.add(Shape::line(points, PathStroke::from(stroke)));
        }
    }
}

/// A marker of `shape` at `center`, filled, `radius` from the centre to a corner.
pub(crate) fn paint_marker(painter: &Painter, shape: Marker, center: Pos2, radius: f32, color: Color32) {
    paint_marker_as(painter, shape, center, radius, color, None);
}

/// [`paint_marker`], drawn as an outline `outline` wide, not filled, when `outline` is given: a recorded point beside
/// projected ones.
pub(crate) fn paint_marker_as(
    painter: &Painter,
    shape: Marker,
    center: Pos2,
    radius: f32,
    color: Color32,
    outline: Option<f32>,
) {
    if !center.x.is_finite() || !center.y.is_finite() {
        return;
    }
    let (fill, stroke) = match outline {
        Some(width) => (Color32::TRANSPARENT, Stroke::new(width, color)),
        None => (color, Stroke::NONE),
    };
    let points = match shape {
        Marker::Circle => {
            if let Some(width) = outline {
                painter.circle_stroke(center, radius - width / 2.0, stroke);
            } else {
                painter.circle_filled(center, radius, color);
            }
            return;
        }
        Marker::Square => {
            let r = radius * 0.8;
            vec![center + vec2(-r, -r), center + vec2(r, -r), center + vec2(r, r), center + vec2(-r, r)]
        }
        Marker::Diamond => {
            vec![
                center + vec2(0.0, -radius),
                center + vec2(radius, 0.0),
                center + vec2(0.0, radius),
                center + vec2(-radius, 0.0),
            ]
        }
        Marker::Triangle => {
            vec![center + vec2(0.0, -radius), center + vec2(radius, radius * 0.8), center + vec2(-radius, radius * 0.8)]
        }
    };
    painter.add(Shape::convex_polygon(points, fill, stroke));
}

/// A legend swatch for an area or bar series: its fill, pattern and outline in `rect`.
pub(crate) fn fill_swatch(painter: &Painter, rect: Rect, style: &ChartStyle, i: usize) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    fill_polygon(painter, &corners, style.fill(i), style.fill_pattern(i), style.edge(i), style);
    painter.rect_stroke(rect, 0.0, Stroke::new(style.grid_width, style.edge(i)), egui::StrokeKind::Inside);
}

/// A legend swatch for a line series: a short stretch of its line with its marker.
pub(crate) fn line_swatch(painter: &Painter, rect: Rect, style: &ChartStyle, i: usize) {
    let y = rect.center().y;
    let stroke = Stroke::new(style.line_width, style.line(i));
    dashed(painter, vec![pos2(rect.left(), y), pos2(rect.right(), y)], stroke, style.dash_of(i), style);
    paint_marker(painter, style.marker_of(i), rect.center(), rect.height() / 4.0, style.line(i));
}

/// A legend swatch for the line over a stacked chart's bars: a short stretch of it with its marker.
pub(crate) fn over_swatch(painter: &Painter, rect: Rect, style: &ChartStyle) {
    let y = rect.center().y;
    let stroke = Stroke::new(style.line_width, style.overline);
    dashed(painter, vec![pos2(rect.left(), y), pos2(rect.right(), y)], stroke, style.overline_dash(), style);
    paint_marker(painter, style.overline_marker(), rect.center(), rect.height() / 3.0, style.overline);
}
