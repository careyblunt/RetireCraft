//! The paths chart: many whole paths over periods, each a thin line, with one that can be read in full.
//!
//! It is for a sample of simulated paths. A path that ran short is told from the others by more than its colour: its
//! line is dashed, and a mark sits on it at the period it first ran short. The focused path is drawn last, heavier
//! than the rest. Like the other charts, it paints and lays out only: it has no focus, keys or accessibility node.
//!
//! What is drawn is worked out by [`Paths::strokes`], apart from the painting, so a test or an app can read it.

use craft_theme::{Rgba, Tokens};
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

use crate::fan::{color, pick};
use crate::frame::{PlotLayout, Room, paint_labels, paint_value_axis, plan_with};
use crate::style::{ChartStyle, Dash, Marker, dashed_from, drawable, paint_marker_as};

/// How much of its colour a path not in focus keeps, so that lines lying over one another show as density and a single
/// line can still be followed.
const UNFOCUSED_OPACITY: f32 = 0.3;

/// The colours of a paths chart, from theme tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathColours {
    /// A path that lasted: the palette's main colour.
    pub lasting: Color32,
    /// A path that ran short: the theme's warning colour, with the dash and the mark.
    pub short: Color32,
    /// The path in focus, apart from both.
    pub focused: Color32,
    /// The line across the plot at the period read, which is not the focused path's colour.
    pub year: Color32,
}

impl PathColours {
    /// The colours `tokens` give on `surface`: each holds 3:1 over it where a token can, else the best there is.
    pub fn on_surface(tokens: &Tokens, surface: Rgba) -> PathColours {
        let style = ChartStyle::on_surface_in(tokens, surface, crate::style::Palette::Accent);
        let text = &tokens.color.text;
        let alone = [surface];
        PathColours {
            lasting: style.line(0),
            short: color(pick(&[tokens.color.status.warn.fg, tokens.color.status.warn.solid, text.normal], &alone)),
            focused: color(pick(&[text.normal], &alone)),
            year: style.rule,
        }
    }
}

/// One path: a value for each period, and the period it first ran short in, if it did.
#[derive(Clone, Copy, Debug)]
pub struct PathLine<'a> {
    /// The value at each period, in the order of the chart's period labels. A value that is not
    /// [`drawable`](crate::drawable) leaves a gap.
    pub values: &'a [f64],
    /// The period the path first ran short in, if it did.
    pub short_at: Option<usize>,
}

/// How one path is drawn: its runs of points, and how it is told from the others.
#[derive(Clone, Debug, PartialEq)]
pub struct PathStroke {
    /// The path's index in the chart's list.
    pub path: usize,
    /// The points of each run of consecutive values, so a gap shows as a gap.
    pub runs: Vec<Vec<Pos2>>,
    /// The points that stand alone between gaps, which a line would not show.
    pub dots: Vec<Pos2>,
    /// How the line is dashed: a path that ran short is dashed.
    pub dash: Dash,
    /// The line's width.
    pub width: f32,
    /// The line's colour.
    pub colour: Color32,
    /// Where the mark for the period the path first ran short in sits; `None` for a path that lasted.
    pub mark: Option<Pos2>,
    /// Whether this is the focused path.
    pub strong: bool,
}

/// What a paths chart draws.
#[derive(Clone, Copy, Debug)]
pub struct Paths<'a> {
    labels: &'a [String],
    lines: &'a [PathLine<'a>],
    focused: Option<usize>,
    colours: Option<PathColours>,
}

impl<'a> Paths<'a> {
    /// A chart over periods named `labels`, a line for each of `lines`.
    pub fn new(labels: &'a [String], lines: &'a [PathLine<'a>]) -> Self {
        Paths { labels, lines, focused: None, colours: None }
    }

    /// The same chart with the path at `focused` drawn strong, over the rest.
    #[must_use]
    pub fn focused(mut self, focused: Option<usize>) -> Self {
        self.focused = focused.filter(|i| *i < self.lines.len());
        self
    }

    /// The same chart in `colours`; without them it takes the style's first two line colours and its marker.
    #[must_use]
    pub fn colours(mut self, colours: PathColours) -> Self {
        self.colours = Some(colours);
        self
    }

    fn colours_in(&self, style: &ChartStyle) -> PathColours {
        self.colours.unwrap_or(PathColours {
            lasting: style.line(0),
            short: style.line(1),
            focused: style.marker,
            year: style.rule,
        })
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
        self.lines
            .iter()
            .flat_map(|l| l.values.iter().take(self.len()).copied().filter(|v| drawable(*v)))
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
        let p = plan_with(painter, rect, style, self.range(), value_label, &[], &Room::default());
        PlotLayout {
            plot: p.plot,
            low: p.low,
            high: p.high,
            ticks: p.ticks,
            periods: self.len(),
            slots: false,
            places: Vec::new(),
            marks: Vec::new(),
            more: Vec::new(),
            drawn: Vec::new(),
        }
    }

    /// How every path is drawn in `layout`, in the order it is painted: the paths that ran short, then those that
    /// lasted over them (they are the fewer to follow, and a solid line reads over dashes), then the focused path.
    pub fn strokes(&self, layout: &PlotLayout, style: &ChartStyle) -> Vec<PathStroke> {
        let thin = style.grid_width.max(1.0);
        let mut out: Vec<PathStroke> = (0..self.lines.len())
            .filter(|i| Some(*i) != self.focused)
            .filter_map(|i| self.stroke(i, layout, style, thin, false))
            .collect();
        out.sort_by_key(|s| s.dash == Dash::Solid);
        if let Some(stroke) = self.focused.and_then(|i| self.stroke(i, layout, style, style.line_width * 2.0, true)) {
            out.push(stroke);
        }
        out
    }

    fn stroke(
        &self,
        i: usize,
        layout: &PlotLayout,
        style: &ChartStyle,
        width: f32,
        strong: bool,
    ) -> Option<PathStroke> {
        let line = self.lines.get(i)?;
        let colours = self.colours_in(style);
        let mut runs: Vec<Vec<Pos2>> = Vec::new();
        let mut dots: Vec<Pos2> = Vec::new();
        let mut run: Vec<Pos2> = Vec::new();
        for p in 0..=self.len() {
            match line.values.get(p).copied().filter(|v| p < self.len() && drawable(*v)) {
                Some(v) => run.push(pos2(layout.x(p), layout.y(v))),
                None => {
                    match run.len() {
                        0 => {}
                        1 => dots.extend(run.first().copied()),
                        _ => runs.push(std::mem::take(&mut run)),
                    }
                    run.clear();
                }
            }
        }
        let short = line.short_at.filter(|p| *p < self.len());
        let mark = short
            .and_then(|p| line.values.get(p).copied().filter(|v| drawable(*v)).map(|v| (p, v)))
            .map(|(p, v)| pos2(layout.x(p), layout.y(v)));
        let colour = if strong {
            colours.focused
        } else if short.is_some() {
            colours.short.gamma_multiply(UNFOCUSED_OPACITY)
        } else {
            colours.lasting.gamma_multiply(UNFOCUSED_OPACITY)
        };
        Some(PathStroke {
            path: i,
            runs,
            dots,
            dash: if short.is_some() { Dash::Dashed } else { Dash::Solid },
            width,
            colour,
            mark,
            strong,
        })
    }

    /// The path whose line is nearest `at` in `layout`, read at the period nearest `at`'s x, and that period; `None`
    /// with no path that has a value there. For a pointer.
    pub fn nearest(&self, layout: &PlotLayout, at: Pos2) -> Option<(usize, usize)> {
        let period = layout.index_at(at.x)?;
        let best = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let v = l.values.get(period).copied().filter(|v| drawable(*v))?;
                Some((i, (layout.y(v) - at.y).abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((best.0, period))
    }

    /// Paints the chart into `rect`, with the value axis's text written by `value_label`, and a line across the plot at
    /// period `selected`.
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
        paint_value_axis(painter, &layout, style, value_label);
        let places: Vec<(f32, &str)> = self.labels.iter().enumerate().map(|(i, l)| (layout.x(i), l.as_str())).collect();
        paint_labels(painter, plot, style, &places);
        if let Some(index) = selected.filter(|i| *i < self.len()) {
            let x = layout.x(index);
            painter.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(style.grid_width, self.colours_in(style).year),
            );
        }
        let radius = style.marker_radius();
        let strokes = self.strokes(&layout, style);
        for stroke in &strokes {
            let line = Stroke::new(stroke.width, stroke.colour);
            for run in &stroke.runs {
                dashed_from(painter, run.clone(), line, stroke.dash, style, stroke.path as f32 * 0.618_034);
            }
            for dot in &stroke.dots {
                painter.circle_filled(*dot, stroke.width, stroke.colour);
            }
        }
        // The marks over every line, so none is hidden by a line drawn after it.
        for stroke in &strokes {
            if let Some(at) = stroke.mark {
                let size = if stroke.strong { radius } else { radius * 0.6 };
                paint_marker_as(painter, Marker::Square, at, size, stroke.colour, None);
            }
        }
        // The focused path at the period read, so a value can be found on it.
        if let (Some(i), Some(index)) = (self.focused, selected.filter(|i| *i < self.len()))
            && let Some(v) = self.lines.get(i).and_then(|l| l.values.get(index)).copied().filter(|v| drawable(*v))
        {
            painter.circle_stroke(
                pos2(layout.x(index), layout.y(v)),
                radius + style.marker_width,
                Stroke::new(style.marker_width, self.colours_in(style).focused),
            );
        }
        layout
    }
}
