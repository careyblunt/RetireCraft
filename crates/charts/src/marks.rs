//! Marks laid over a series chart (stacked area, stacked bar, line), each optional: a line over a stacked chart's bars
//! ([`Overline`]), a divider between recorded and projected periods ([`Divider`]), labelled marks at a period
//! ([`EventMark`]), labelled strips that span periods ([`Stage`]) and rows of text under the period labels
//! ([`AxisRow`]), such as each person's age.
//!
//! None of them is told apart by colour alone. The line over the bars has its own dash and marker and a legend entry;
//! the divider is a dashed rule with its label, and the periods before it are drawn hollow (bars and areas without
//! their fill, a line's markers as outlines); an event mark is a box holding its label; a stage is a strip with its
//! own pattern, or a plain fill with fill patterns off, and its label under it. Their colours are [`ChartStyle::overline`] and [`ChartStyle::rule`], which hold
//! their contrast over the surface and every fill, and the text colour, which holds its contrast on the surface: the
//! boxes, strips and rows lie on the surface, outside the plot.
//!
//! Event marks sit above the plot, each over its period with a stem down to it. Marks that would touch, such as two in
//! one period, are put in rows, the first nearest the plot, so none overlaps another. Where each is drawn comes back in
//! [`PlotLayout::marks`], for the app to make each one a target the pointer and the keyboard can pick.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Galley, Painter, Rect, Stroke, pos2};

use crate::data::{Readout, Series, SeriesValue};
use crate::frame::{PlotLayout, Room, text_height};
use crate::style::{ChartStyle, Dash, Pattern, dashed, hatch};

/// A line over a stacked chart's bars, with its own dash and marker.
#[derive(Clone, Copy, Debug)]
pub enum Overline<'a> {
    /// The sum of each period's stack (its net total), named `label`: the whole over its parts.
    Total(&'a str),
    /// A series of its own, such as spending and tax over the income that meets them.
    Series(Series<'a>),
}

impl<'a> Overline<'a> {
    /// The line's name.
    pub fn label(&self) -> &'a str {
        match self {
            Overline::Total(label) => label,
            Overline::Series(s) => s.label,
        }
    }

    /// The line's value at `index`, over a stack of `series`.
    pub fn at(&self, series: &[Series<'_>], index: usize) -> Option<f64> {
        match self {
            Overline::Total(_) => crate::data::total_at(series, index),
            Overline::Series(s) => s.at(index),
        }
    }
}

/// A boundary between periods, drawn as a labelled rule: the periods before `at` are recorded, from `at` on
/// projected. `at` of zero puts every period on the projected side; `at` past the last, every one on the recorded side.
#[derive(Clone, Copy, Debug)]
pub struct Divider<'a> {
    /// The first projected period.
    pub at: usize,
    /// The rule's label, in the app's words, such as "today".
    pub label: &'a str,
}

/// A labelled mark at a period, such as an event in that year.
#[derive(Clone, Copy, Debug)]
pub struct EventMark<'a> {
    /// The period it falls in. A mark past the last period is not drawn.
    pub period: usize,
    /// Its label, in the app's words.
    pub label: &'a str,
}

/// A labelled strip along the bottom of the plot, from period `first` to period `last`, such as a stage of life.
#[derive(Clone, Copy, Debug)]
pub struct Stage<'a> {
    /// Its label, in the app's words.
    pub label: &'a str,
    /// The first period it spans.
    pub first: usize,
    /// The last period it spans, at or after `first`.
    pub last: usize,
}

/// A row of text under the period labels: a name, at the left, and a text at each period, such as a person's age.
/// The texts are thinned as the period labels are, so each stands under its period's label.
#[derive(Clone, Copy, Debug)]
pub struct AxisRow<'a> {
    /// The row's name, in the app's words.
    pub label: &'a str,
    /// The text at each period; a period past the end has none.
    pub values: &'a [String],
}

/// The marks a series chart draws besides its series. The default has none, and the chart draws as it did without.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overlay<'a> {
    /// The divider between recorded and projected periods.
    pub divider: Option<Divider<'a>>,
    /// Labelled marks at periods.
    pub events: &'a [EventMark<'a>],
    /// Labelled strips that span periods.
    pub stages: &'a [Stage<'a>],
    /// Rows of text under the period labels.
    pub rows: &'a [AxisRow<'a>],
}

impl<'a> Overlay<'a> {
    /// Whether there are no marks.
    pub fn is_empty(&self) -> bool {
        self.divider.is_none() && self.events.is_empty() && self.stages.is_empty() && self.rows.is_empty()
    }

    /// The labels of the event marks at period `index`, in the order given.
    pub fn events_at(&self, index: usize) -> Vec<&'a str> {
        self.events.iter().filter(|e| e.period == index).map(|e| e.label).collect()
    }

    /// The labels of every stage that spans period `index`, in the order given.
    pub fn stages_at(&self, index: usize) -> Vec<&'a str> {
        self.stages.iter().filter(|s| s.first <= index && index <= s.last).map(|s| s.label).collect()
    }

    /// Whether period `index` is recorded (before the divider) rather than projected; `None` with no divider.
    pub fn recorded(&self, index: usize) -> Option<bool> {
        self.divider.map(|d| index < d.at)
    }

    /// The text of row `row` at period `index`.
    pub fn row_at(&self, row: usize, index: usize) -> Option<&'a str> {
        self.rows.get(row).and_then(|r| r.values.get(index)).map(String::as_str)
    }

    /// Whether period `index` is drawn hollow: it lies before the divider, so it is recorded. With the divider past the
    /// last period every period is hollow; with no divider, none is.
    pub(crate) fn hollow(&self, index: usize) -> bool {
        self.recorded(index).unwrap_or(false)
    }

    /// The room the marks take beyond the plot.
    pub(crate) fn room(&self, painter: &Painter, style: &ChartStyle) -> Room<'a> {
        Room { side: self.rows.iter().map(|r| r.label).collect(), below: self.below(painter, style) }
    }

    /// The lane each stage is drawn in, so stages that share a period lie one under another rather than over each
    /// other (`None` for a stage whose last period is before its first), and how many lanes there are.
    pub(crate) fn stage_lanes(&self) -> (Vec<Option<usize>>, usize) {
        let mut lanes: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut out = Vec::new();
        for stage in self.stages {
            if stage.first > stage.last {
                out.push(None);
                continue;
            }
            let free = |taken: &Vec<(usize, usize)>| taken.iter().all(|(f, l)| stage.last < *f || stage.first > *l);
            let lane = lanes.iter().position(free).unwrap_or(lanes.len());
            if lane == lanes.len() {
                lanes.push(Vec::new());
            }
            if let Some(taken) = lanes.get_mut(lane) {
                taken.push((stage.first, stage.last));
            }
            out.push(Some(lane));
        }
        (out, lanes.len())
    }

    /// The height of the stage strips, their labels included, and the room under them; zero with no stages.
    fn stage_height(&self, painter: &Painter, style: &ChartStyle) -> f32 {
        let (_, lanes) = self.stage_lanes();
        if lanes == 0 {
            return 0.0;
        }
        lanes as f32 * lane_height(painter, style) + style.gap / 2.0
    }

    /// The height the marks take under the plot besides the period labels: the stage strips and the rows.
    fn below(&self, painter: &Painter, style: &ChartStyle) -> f32 {
        let rows = self.rows.len() as f32 * row_height(painter, style);
        self.stage_height(painter, style) + rows
    }

    /// The top of the period labels, under the plot and the stage strips.
    pub(crate) fn labels_top(&self, painter: &Painter, layout: &PlotLayout, style: &ChartStyle) -> f32 {
        layout.plot.bottom() + style.clearance() + self.stage_height(painter, style)
    }

    /// Adds to `readout` what the marks say of its period: the line over the bars' value, the event marks, the stages
    /// and which side of the divider it is.
    pub(crate) fn read(&self, readout: &mut Readout<'a>, line: Option<SeriesValue<'a>>) {
        readout.line = line;
        readout.events = self.events_at(readout.index);
        readout.stages = self.stages_at(readout.index);
        readout.recorded = self.recorded(readout.index);
    }
}

/// The marks at one period that the rows above the plot have no room for, gathered in one box that says how many
/// ("+3"). The app names it with the marks it holds; choosing it reads out the period, which lists every mark.
#[derive(Clone, Debug, PartialEq)]
pub struct MoreMarks {
    /// The period the marks fall in.
    pub period: usize,
    /// Where the box is drawn.
    pub rect: Rect,
    /// The marks it holds, by their place in [`Overlay::events`].
    pub hidden: Vec<usize>,
}

/// The share of the plot's height the rows of boxes above it may take at most, though one row may take up to half a low
/// plot's height; marks past it are gathered in a [`MoreMarks`] box.
const MARK_SHARE: f32 = 0.25;

/// The height of a stage's patterned strip.
fn strip_height(style: &ChartStyle) -> f32 {
    (style.pattern_gap * 2.0).max(style.gap * 2.0)
}

/// The height of one lane of stages: its strip and its label.
fn lane_height(painter: &Painter, style: &ChartStyle) -> f32 {
    strip_height(style) + style.gap / 2.0 + text_height(painter, style) + style.gap / 2.0
}

/// The height of one row under the period labels.
fn row_height(painter: &Painter, style: &ChartStyle) -> f32 {
    text_height(painter, style) + style.gap / 2.0
}

/// `text` on one line at most `width` wide, cut short with an ellipsis when it is wider.
fn one_line(painter: &Painter, text: &str, width: f32, style: &ChartStyle) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(style.font.clone(), style.text));
    job.wrap =
        TextWrapping { max_width: width.max(style.gap), max_rows: 1, break_anywhere: true, ..Default::default() };
    painter.layout_job(job)
}

/// The x of the divider before period `at`: halfway between it and the period before, the plot's edge at either end.
pub(crate) fn divider_x(layout: &PlotLayout, at: usize) -> f32 {
    if at == 0 || layout.periods == 0 {
        layout.plot.left()
    } else if at >= layout.periods {
        layout.plot.right()
    } else {
        (layout.x(at - 1) + layout.x(at)) / 2.0
    }
}

/// What a box above the plot is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    /// The divider's label.
    Divider,
    /// An event mark, by its place in [`Overlay::events`].
    Event(usize),
    /// The marks of a period with no room of their own.
    More { period: usize, hidden: Vec<usize> },
}

/// A box above the plot.
struct Placed {
    /// The x its stem or rule falls at.
    x: f32,
    /// Its left and right.
    span: (f32, f32),
    /// Its row, the first nearest the plot; `None` for the divider's label when no row has room, which then sits at the
    /// plot's top.
    row: Option<usize>,
    galley: Arc<Galley>,
    kind: Kind,
}

/// A box above the plot as [`fit`] placed it, which [`paint`] draws as it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    /// The x its stem or rule falls at.
    x: f32,
    /// Where it is drawn.
    rect: Rect,
    galley: Arc<Galley>,
    kind: Kind,
}

/// The rows of boxes above the plot, each the spans it holds.
type Rows = Vec<Vec<(f32, f32)>>;

/// The first row, of at most `most`, in which `span` touches no other box, taking it there.
fn take_row(rows: &mut Rows, span: (f32, f32), pad: f32, most: usize) -> Option<usize> {
    let clear = |taken: &Vec<(f32, f32)>| taken.iter().all(|(l, r)| span.1 + pad <= *l || span.0 >= *r + pad);
    let row = rows.iter().position(clear).unwrap_or(rows.len());
    if row >= most {
        return None;
    }
    if row == rows.len() {
        rows.push(Vec::new());
    }
    rows.get_mut(row)?.push(span);
    Some(row)
}

/// Where the boxes above the plot go, by their x (which the plot's top does not move), and the height they take above
/// it. A box takes the first row in which it touches no other. The rows take at most [`MARK_SHARE`] of the plot's
/// height: a period whose marks do not all fit shows those that do and a "+N" box for the rest.
fn place(painter: &Painter, layout: &PlotLayout, style: &ChartStyle, overlay: &Overlay<'_>) -> (Vec<Placed>, f32) {
    let plot = layout.plot;
    let widest = (plot.width() / 3.0).max(style.gap);
    let pad = style.gap;
    let h = box_height(painter, style);
    // At least one row where it leaves the plot half its height, so a low chart still shows its marks.
    let most = if plot.height() > 0.0 && plot.width() > 0.0 {
        let share = ((plot.height() * MARK_SHARE - style.gap) / h).floor().max(0.0) as usize;
        let one = usize::from(h + style.gap <= plot.height() * 0.5);
        share.max(one)
    } else {
        0
    };
    let mut rows: Rows = Vec::new();
    let mut placed: Vec<Placed> = Vec::new();
    let boxed = |x: f32, galley: Arc<Galley>, kind: Kind| {
        let w = galley.size().x + pad * 2.0;
        let left = (x - w / 2.0).min(plot.right() - w).max(plot.left());
        Placed { x, span: (left, left + w), row: Some(0), galley, kind }
    };
    if let Some(divider) = overlay.divider {
        let x = divider_x(layout, divider.at);
        let galley = one_line(painter, divider.label, widest, style);
        let w = galley.size().x;
        // Beside the rule, on the projected side unless it would run past the plot.
        let span = if x + pad + w <= plot.right() { (x + pad, x + pad + w) } else { (x - pad - w, x - pad) };
        // With no row free, the label sits at the plot's top, so the rule is still named.
        let row = take_row(&mut rows, span, pad, most);
        placed.push(Placed { x, span, row, galley, kind: Kind::Divider });
    }
    let mut events: Vec<(usize, &EventMark<'_>)> =
        overlay.events.iter().enumerate().filter(|(_, e)| e.period < layout.periods).collect();
    events.sort_by(|a, b| layout.x(a.1.period).total_cmp(&layout.x(b.1.period)).then(a.0.cmp(&b.0)));
    let mut at = 0;
    while at < events.len() {
        let period = events.get(at).map_or(0, |e| e.1.period);
        let group: Vec<(usize, &EventMark<'_>)> =
            events.iter().skip(at).take_while(|e| e.1.period == period).copied().collect();
        at += group.len().max(1);
        let x = layout.x(period);
        let items: Vec<Placed> =
            group.iter().map(|(k, e)| boxed(x, one_line(painter, e.label, widest, style), Kind::Event(*k))).collect();
        // As many of the period's marks as fit, the rest in a "+N" box; fewer shown when the box needs their room.
        for shown in (0..=items.len()).rev() {
            let mut trial = rows.clone();
            let mut taken: Vec<Placed> = Vec::new();
            let mut fits = true;
            for item in items.iter().take(shown) {
                match take_row(&mut trial, item.span, pad, most) {
                    Some(row) => taken.push(Placed {
                        row: Some(row),
                        galley: item.galley.clone(),
                        kind: item.kind.clone(),
                        ..*item
                    }),
                    None => fits = false,
                }
            }
            let hidden: Vec<usize> = group.iter().skip(shown).map(|(k, _)| *k).collect();
            if fits && !hidden.is_empty() {
                let text = format!("+{}", hidden.len());
                let more = boxed(
                    x,
                    painter.layout_no_wrap(text, style.font.clone(), style.text),
                    Kind::More { period, hidden },
                );
                match take_row(&mut trial, more.span, pad, most) {
                    Some(row) => taken.push(Placed { row: Some(row), ..more }),
                    None => fits = false,
                }
            }
            if fits {
                rows = trial;
                placed.extend(taken);
                break;
            }
        }
    }
    let height = if rows.is_empty() { 0.0 } else { rows.len() as f32 * h + style.gap };
    (placed, height)
}

/// The height of a row of boxes above the plot, the gap between rows included.
fn box_height(painter: &Painter, style: &ChartStyle) -> f32 {
    text_height(painter, style) + style.gap * 2.0
}

/// The box `p` is drawn in, over the plot of `layout`.
fn box_rect(painter: &Painter, layout: &PlotLayout, style: &ChartStyle, p: &Placed) -> Rect {
    let h = box_height(painter, style);
    let bottom = match p.row {
        Some(row) => layout.plot.top() - style.gap - row as f32 * h,
        None => layout.plot.top() + h,
    };
    Rect::from_min_max(pos2(p.span.0, bottom - (h - style.gap)), pos2(p.span.1, bottom))
}

/// Makes room above the plot of `layout` for the boxes, and records where each event mark, and each box of marks with
/// no room of their own, is drawn, and every box as [`paint`] draws it: the rows are decided here, once. When the plot
/// is left with no room, nothing is drawn and no place is recorded.
pub(crate) fn fit(painter: &Painter, layout: &mut PlotLayout, style: &ChartStyle, overlay: &Overlay<'_>) {
    let (placed, height) = place(painter, layout, style, overlay);
    let plot = layout.plot;
    layout.plot = Rect::from_min_max(pos2(plot.left(), (plot.top() + height).min(plot.bottom())), plot.max);
    let mut marks = vec![Rect::NOTHING; overlay.events.len()];
    let mut more = Vec::new();
    let mut drawn = Vec::new();
    // `place` puts no box over a plot with no room, and leaves the plot at least half its height; only the divider's
    // label, which sits inside the plot, needs the plot to have room.
    let room = layout.plot.width() > 0.0 && layout.plot.height() > 0.0;
    for p in placed.into_iter().filter(|_| room) {
        let rect = box_rect(painter, layout, style, &p);
        match &p.kind {
            Kind::Event(k) => {
                if let Some(slot) = marks.get_mut(*k) {
                    *slot = rect;
                }
            }
            Kind::More { period, hidden } => more.push(MoreMarks { period: *period, rect, hidden: hidden.clone() }),
            Kind::Divider => {}
        }
        drawn.push(Drawn { x: p.x, rect, galley: p.galley, kind: p.kind });
    }
    layout.marks = marks;
    layout.more = more;
    layout.drawn = drawn;
}

/// Paints the marks over a chart already painted in `layout`; `drawn` are the periods whose labels were drawn, which
/// the rows under them keep to.
pub(crate) fn paint(
    painter: &Painter,
    layout: &PlotLayout,
    style: &ChartStyle,
    overlay: &Overlay<'_>,
    drawn: &[usize],
) {
    let plot = layout.plot;
    let rule = Stroke::new(style.line_width, style.rule);
    let thin = Stroke::new(style.grid_width, style.rule);
    // The stages: a patterned strip under the plot for each, in its lane, its label under it.
    let strip = strip_height(style);
    let lane_h = lane_height(painter, style);
    let (lanes, _) = overlay.stage_lanes();
    for (i, (stage, lane)) in overlay.stages.iter().zip(lanes).enumerate() {
        let Some(lane) = lane else { continue };
        if stage.first >= layout.periods {
            continue;
        }
        let top = plot.bottom() + style.clearance() + lane as f32 * lane_h;
        let (left, _) = layout.slot(stage.first);
        let (_, right) = layout.slot(stage.last.min(layout.periods.saturating_sub(1)));
        let band = Rect::from_min_max(pos2(left, top), pos2(right, top + strip));
        let corners = [band.left_top(), band.right_top(), band.right_bottom(), band.left_bottom()];
        if style.patterns {
            // Every pattern but the plain one, so each stage shows lines and two side by side differ.
            let pattern = Pattern::ALL.get(1 + i % (Pattern::ALL.len() - 1)).copied().unwrap_or(Pattern::Diagonal);
            hatch(painter, &corners, pattern, style.rule, style);
        } else {
            // Patterns off (#556): a plain fill in the grid's colour; its outline and its label under it name it.
            painter.rect_filled(band, 0.0, style.grid);
        }
        painter.rect_stroke(band, 0.0, thin, egui::StrokeKind::Inside);
        let room = band.width() - style.gap * 2.0;
        if room > text_height(painter, style) {
            let galley = one_line(painter, stage.label, room, style);
            let at = pos2(band.center().x - galley.size().x / 2.0, band.bottom() + style.gap / 2.0);
            painter.galley(at, galley, style.text);
        }
    }
    // The boxes above the plot, and the divider's rule, as `fit` placed them. The stems and the rule first, then the
    // boxes over them: a stem that passes behind another box shows reaching its own.
    for p in &layout.drawn {
        let r = p.rect;
        match p.kind {
            Kind::Divider => {
                let top = r.top().min(plot.top());
                dashed(painter, vec![pos2(p.x, top), pos2(p.x, plot.bottom())], rule, Dash::Dashed, style)
            }
            _ => {
                painter.line_segment([pos2(p.x, r.bottom()), pos2(p.x, plot.top())], thin);
            }
        }
    }
    for p in &layout.drawn {
        let r = p.rect;
        if matches!(p.kind, Kind::Divider) {
            // With no row free, the label sits in the plot, over the bars: on the surface, whose contrast its text holds.
            let at = pos2(r.left(), r.center().y - p.galley.size().y / 2.0);
            if r.top() > plot.top() {
                painter.rect_filled(r.union(Rect::from_min_size(at, p.galley.size())), 0.0, style.surface);
            }
            painter.galley(at, p.galley.clone(), style.text);
            continue;
        }
        painter.rect_filled(r, 0.0, style.surface);
        painter.rect_stroke(r, 0.0, thin, egui::StrokeKind::Inside);
        let at = pos2(r.center().x - p.galley.size().x / 2.0, r.center().y - p.galley.size().y / 2.0);
        painter.galley(at, p.galley.clone(), style.text);
    }
    // The rows under the period labels, each named in the gutter.
    let row_h = row_height(painter, style);
    let first = overlay.labels_top(painter, layout, style) + row_h;
    for (r, row) in overlay.rows.iter().enumerate() {
        let y = first + r as f32 * row_h;
        let name = pos2(plot.left() - style.clearance(), y);
        painter.text(name, Align2::RIGHT_TOP, row.label, style.font.clone(), style.text);
        for i in drawn {
            let Some(text) = row.values.get(*i) else { continue };
            let galley = painter.layout_no_wrap(text.clone(), style.font.clone(), style.text);
            let width = galley.size().x;
            let left = (layout.x(*i) - width / 2.0).min(plot.right() - width).max(plot.left());
            painter.galley(pos2(left, y), galley, style.text);
        }
    }
}
