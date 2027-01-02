//! The paths chart: many whole paths over periods, each a thin line, with one that can be read in full.
//!
//! It is for a sample of simulated paths. A path that ran short is told from the others by more than its colour: its
//! line is dashed, and a mark sits on it at the period it first ran short. The focused path is drawn last, heavier
//! than the rest. Like the other charts, it paints and lays out only: it has no focus, keys or accessibility node.
//!
//! What is drawn is worked out by [`Paths::strokes`], apart from the painting, so a test or an app can read it.

use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

use crate::frame::{PlotLayout, Room, paint_labels, paint_value_axis, plan_with};
use crate::style::{ChartStyle, Dash, Marker, dashed, drawable, paint_marker_as};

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
}

impl<'a> Paths<'a> {
    /// A chart over periods named `labels`, a line for each of `lines`.
    pub fn new(labels: &'a [String], lines: &'a [PathLine<'a>]) -> Self {
        Paths { labels, lines, focused: None }
    }

    /// The same chart with the path at `focused` drawn strong, over the rest.
    #[must_use]
    pub fn focused(mut self, focused: Option<usize>) -> Self {
        self.focused = focused.filter(|i| *i < self.lines.len());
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

    /// How every path is drawn in `layout`, in the order it is painted: the paths that lasted, then those that ran
    /// short, then the focused path over them.
    pub fn strokes(&self, layout: &PlotLayout, style: &ChartStyle) -> Vec<PathStroke> {
        let thin = style.grid_width.max(1.0);
        let mut out: Vec<PathStroke> = (0..self.lines.len())
            .filter(|i| Some(*i) != self.focused)
            .filter_map(|i| self.stroke(i, layout, style, thin, false))
            .collect();
        // Those that lasted underneath, so the marked ones are not hidden by them.
        out.sort_by_key(|s| s.dash != Dash::Solid);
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
        let mut runs: Vec<Vec<Pos2>> = Vec::new();
        let mut run: Vec<Pos2> = Vec::new();
        for p in 0..=self.len() {
            match line.values.get(p).copied().filter(|v| p < self.len() && drawable(*v)) {
                Some(v) => run.push(pos2(layout.x(p), layout.y(v))),
                None => {
                    if run.len() > 1 {
                        runs.push(std::mem::take(&mut run));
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
            style.marker
        } else if short.is_some() {
            style.line(1)
        } else {
            style.line(0)
        };
        Some(PathStroke {
            path: i,
            runs,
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
                Stroke::new(style.grid_width, style.marker),
            );
        }
        let radius = style.marker_radius();
        for stroke in self.strokes(&layout, style) {
            let line = Stroke::new(stroke.width, stroke.colour);
            for run in stroke.runs {
                dashed(painter, run, line, stroke.dash, style);
            }
            if let Some(at) = stroke.mark {
                let size = if stroke.strong { radius } else { radius * 0.75 };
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
                Stroke::new(style.marker_width, style.marker),
            );
        }
        layout
    }
}
