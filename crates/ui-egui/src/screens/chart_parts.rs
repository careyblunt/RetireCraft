//! The optional parts of a series chart (#535): a line over the bars, a divider between recorded and projected periods,
//! marks at a period such as events, stages of life along the axis, each person's age under it, and periods spaced by
//! date. Each is off by default, so a chart that sets none draws, says and tabulates what it did without them.
//!
//! What the picture shows of them, the chart's summary in words, its table and its readout also say (rule 21): the
//! line is one more value and column, the divider says which periods are recorded, a mark and a stage are named in
//! their period's row and readout, and each age is a column. Each mark is a target of its own that the keyboard
//! reaches by Tab, named by its label and period; choosing it puts the readout on its period and says so.

use super::assumptions::listed;
use super::chart_view::ChartControls;
use crate::i18n::{tr, trf, trn};
use crate::pass;
use craft::egui::accesskit::Role;
use craft::egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo};
use craft::ui::runtime::env::Env;
use retirecraft_charts::{Overlay, PlotLayout, Readout, Series};

/// The parts' own types, from the charts crate, so a screen or a test names them from here.
pub use retirecraft_charts::{AxisRow, Divider, EventMark, Overline, Stage};

/// The optional parts of a [`super::fields::SeriesChart`]. The default has none.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChartParts<'a> {
    /// A line over the stacks, with its own dash and marker: their total, or a series of its own. On a line chart it is
    /// one more line.
    pub line: Option<Overline<'a>>,
    /// The divider between recorded and projected periods, its label in the app's words.
    pub divider: Option<Divider<'a>>,
    /// Labelled marks at periods, such as events.
    pub events: &'a [EventMark<'a>],
    /// Stages that span periods, such as before and after retirement.
    pub stages: &'a [Stage<'a>],
    /// Rows under the period labels, one a person: their name and their age at each period, as text.
    pub ages: &'a [AxisRow<'a>],
    /// Where each period falls, such as months since the first, when the periods are not evenly spaced. Empty spaces
    /// them evenly.
    pub places: &'a [f64],
    /// The row of controls over the picture (#536): a switch for each layer and the years shown. `None`, the default,
    /// draws none, and the chart shows every layer over every period.
    pub controls: Option<ChartControls<'a>>,
    /// Whether the readout leaves out a layer that is zero in the period read, and says "nothing from any other layer" in
    /// its place (#560): for a chart of many layers most of which are zero in most periods. Off by default.
    pub skip_zero: bool,
    /// Whether a line chart draws a heavy line across the plot at zero (#663): for a chart with values below zero.
    /// Off by default.
    pub zero_line: bool,
    /// Whether the readout leaves out a series that has no value in the period read, rather than saying "nothing
    /// recorded" (#663): for a series that starts part-way, such as spending left unpaid. Off by default.
    pub skip_missing: bool,
}

impl<'a> ChartParts<'a> {
    /// The marks the chart draws besides its series.
    pub fn overlay(&self) -> Overlay<'a> {
        Overlay { divider: self.divider, events: self.events, stages: self.stages, rows: self.ages }
    }

    /// Whether none of the parts is on.
    pub fn is_empty(&self) -> bool {
        self.line.is_none() && self.overlay().is_empty() && self.places.is_empty() && self.controls.is_none()
    }

    /// The line's values at each of `periods`, over a stack of `series`: for a line chart, which draws it as one more
    /// series.
    pub fn line_values(&self, series: &[Series<'_>], periods: usize) -> Option<(&'a str, Vec<f64>)> {
        let line = self.line?;
        Some((line.label(), (0..periods).map(|i| line.at(series, i).unwrap_or(f64::NAN)).collect()))
    }

    /// The sentences the chart's summary adds for the parts, about periods `labels`.
    pub fn words(&self, labels: &[String]) -> Vec<String> {
        let period = |i: usize| labels.get(i).cloned().unwrap_or_default();
        let mut said = Vec::new();
        if let Some(divider) = self.divider {
            let n = labels.len();
            said.push(match (divider.at.min(n), n) {
                (0, _) => trf("{divider}: every period is projected.", &[("divider", divider.label)]),
                (at, n) if at >= n => trf("{divider}: every period is recorded.", &[("divider", divider.label)]),
                (at, _) => trf(
                    "{divider}: recorded to {last}, projected from {first}.",
                    &[("divider", divider.label), ("last", &period(at - 1)), ("first", &period(at))],
                ),
            });
        }
        let events: Vec<String> = self
            .events
            .iter()
            .filter(|e| e.period < labels.len())
            .map(|e| trf("{event} in {period}", &[("event", e.label), ("period", &period(e.period))]))
            .collect();
        if !events.is_empty() {
            let count = trn(u64::try_from(events.len()).unwrap_or(u64::MAX), "{n} mark", "{n} marks");
            said.push(trf("{count}: {events}.", &[("count", &count), ("events", &events.join("; "))]));
        }
        let stages: Vec<String> = self
            .stages
            .iter()
            .filter(|s| s.first <= s.last && s.first < labels.len())
            .map(|s| {
                let last = period(s.last.min(labels.len().saturating_sub(1)));
                trf(
                    "{stage} from {first} to {last}",
                    &[("stage", s.label), ("first", &period(s.first)), ("last", &last)],
                )
            })
            .collect();
        if !stages.is_empty() {
            said.push(trf("Stages: {stages}.", &[("stages", &stages.join("; "))]));
        }
        let ages: Vec<String> = self
            .ages
            .iter()
            .filter_map(|row| {
                let first = row.values.iter().take(labels.len()).find(|v| !v.is_empty())?;
                let last = row.values.iter().take(labels.len()).rfind(|v| !v.is_empty())?;
                Some(trf("{person} aged {first} to {last}", &[("person", row.label), ("first", first), ("last", last)]))
            })
            .collect();
        if !ages.is_empty() {
            said.push(trf("Ages: {ages}.", &[("ages", &ages.join("; "))]));
        }
        said
    }

    /// The lines on how to read the parts that are on, for the chart's key line: what is drawn hollow, what the line is,
    /// what the strips and the boxes are. Over `stacked` bars the line has its own dash and markers; on a line chart it
    /// is one more line, styled as a series. The strips are called patterned only with fill `patterns` on (#556).
    pub fn key(&self, stacked: bool, patterns: bool) -> Vec<String> {
        let mut said = Vec::new();
        if let Some(line) = self.line {
            said.push(if stacked {
                trf("The dashed line with diamond markers is {line}.", &[("line", line.label())])
            } else {
                trf("{line} is one of the lines, named in the legend.", &[("line", line.label())])
            });
        }
        if self.zero_line {
            said.push(tr("The heavy horizontal line is zero.").to_owned());
        }
        if let Some(divider) = self.divider {
            said.push(trf(
                "Before {divider} the amounts are recorded and drawn hollow; from it on they are projected.",
                &[("divider", divider.label)],
            ));
        }
        if !self.stages.is_empty() {
            // A stage's strip is hatched only with "Patterns on charts" on (#556).
            let strips = if patterns {
                tr("The patterned strips under the chart are the stages, each named under its strip.")
            } else {
                tr("The strips under the chart are the stages, each named under its strip.")
            };
            said.push(strips.to_owned());
        }
        if !self.events.is_empty() {
            said.push(
                tr("The boxes over the chart mark what happens in a period; a box with a number holds more of them.")
                    .to_owned(),
            );
        }
        said
    }

    /// What the readout of `readout`'s period adds for the parts: the line's value, written by `amount`, each age, the
    /// stage, which side of the divider, and the marks.
    pub fn read(&self, readout: &Readout<'_>, amount: &dyn Fn(f64) -> String) -> Vec<String> {
        let mut said = Vec::new();
        if let Some(line) = readout.line {
            said.push(match line.value {
                Some(v) => trf("{series} {amount}", &[("series", line.label), ("amount", &amount(v))]),
                None => trf("{series} nothing recorded", &[("series", line.label)]),
            });
        }
        for row in self.ages {
            if let Some(age) = row.values.get(readout.index).filter(|a| !a.is_empty()) {
                said.push(trf("{person} aged {age}", &[("person", row.label), ("age", age)]));
            }
        }
        if !readout.stages.is_empty() {
            let stages: Vec<String> = readout.stages.iter().map(|s| (*s).to_owned()).collect();
            said.push(match stages.as_slice() {
                [one] => trf("stage: {stage}", &[("stage", one)]),
                _ => trf("stages: {stages}", &[("stages", &listed(&stages))]),
            });
        }
        match readout.recorded {
            Some(true) => said.push(tr("recorded").to_owned()),
            Some(false) => said.push(tr("projected").to_owned()),
            None => {}
        }
        if !readout.events.is_empty() {
            said.push(trf("marks: {events}", &[("events", &readout.events.join(", "))]));
        }
        said
    }

    /// The table's columns for the parts, after the series' (and the line's, which the caller adds as a series).
    pub fn headers(&self) -> Vec<String> {
        let mut headers: Vec<String> =
            self.ages.iter().map(|r| trf("{person}'s age", &[("person", r.label)])).collect();
        if !self.stages.is_empty() {
            headers.push(tr("Stage").to_owned());
        }
        if self.divider.is_some() {
            headers.push(tr("Recorded or projected").to_owned());
        }
        if !self.events.is_empty() {
            headers.push(tr("Marks").to_owned());
        }
        headers
    }

    /// Period `index`'s cells in the columns [`ChartParts::headers`] names.
    pub fn cells(&self, index: usize) -> Vec<String> {
        let overlay = self.overlay();
        let mut cells: Vec<String> =
            self.ages.iter().map(|r| r.values.get(index).cloned().unwrap_or_default()).collect();
        if !self.stages.is_empty() {
            cells.push(overlay.stages_at(index).join(", "));
        }
        if self.divider.is_some() {
            let side = if overlay.recorded(index).unwrap_or(false) { tr("recorded") } else { tr("projected") };
            cells.push(side.to_owned());
        }
        if !self.events.is_empty() {
            cells.push(overlay.events_at(index).join(", "));
        }
        cells
    }

    /// Makes each mark drawn in `layout`, and each box gathering the marks of a period with no room of their own, a
    /// target the pointer and the keyboard reach, in the order of their periods, under `key`. A mark is named by its
    /// label and the period it falls in (`labels`); a gathering box by what it shows ("+3"), its period and the marks it
    /// holds. Returns the period of a target chosen this pass. A target with the focus has the theme's focus ring.
    pub fn targets(&self, ui: &mut Ui, key: &str, layout: &PlotLayout, labels: &[String]) -> Option<usize> {
        // Only in the real run: a widget made in a measuring run would be made twice in one pass.
        if !pass::real(ui.ctx()) {
            return None;
        }
        let tokens = Env::of(ui).tokens.clone();
        let [r, g, b, a] = tokens.color.line.focus.0;
        let ring = Stroke::new(tokens.stroke.thick, Color32::from_rgba_unmultiplied(r, g, b, a));
        let period_of = |i: usize| labels.get(i).map(String::as_str).unwrap_or_default();
        // (period, order within it, rect, name, id salt)
        let mut targets: Vec<(usize, usize, Rect, String, usize)> = Vec::new();
        for (k, (event, rect)) in self.events.iter().zip(&layout.marks).enumerate() {
            if rect.is_positive() {
                let name = trf("{event}, {period}", &[("event", event.label), ("period", period_of(event.period))]);
                targets.push((event.period, k, *rect, name, k));
            }
        }
        for (m, more) in layout.more.iter().enumerate() {
            if !more.rect.is_positive() {
                continue;
            }
            let held: Vec<&str> = more.hidden.iter().filter_map(|k| self.events.get(*k)).map(|e| e.label).collect();
            let count = u64::try_from(held.len()).unwrap_or(u64::MAX);
            let name = trf(
                "{count}, {period}: {marks}",
                &[
                    ("count", &trn(count, "+{n} more", "+{n} more")),
                    ("period", period_of(more.period)),
                    ("marks", &held.join(", ")),
                ],
            );
            targets.push((more.period, usize::MAX, more.rect, name, self.events.len() + m));
        }
        targets.sort_by_key(|t| (t.0, t.1));
        let mut chosen = None;
        for (period, _, rect, name, salt) in targets {
            let response = ui.interact(rect, ui.scope_id().with((key, '#', salt)), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if response.has_focus() {
                ui.painter().rect_stroke(rect.expand(ring.width), CornerRadius::ZERO, ring, StrokeKind::Outside);
            }
            if response.clicked() {
                chosen = Some(period);
            }
        }
        chosen
    }
}
