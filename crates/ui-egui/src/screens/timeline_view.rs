//! The Timeline destination's views (docs/07 §11.2 "Timeline", §11.4, §11.7 C1, C7, C9): the timeline, a
//! `retirecraft-charts` timeline in a picture named by its summary, with a slider that reads out each entry, the entry's
//! "Open in the event editor", and a "Show as table" view of the same entries; and the event editor
//! ([`EventsScreen`]), which an entry opens.

use super::events_view::EventsScreen;
use super::fields::reading_notices;
use super::needs::AddForm;
use super::timeline::{MarkKind, Placed, TimelineModel, axis_time};
use crate::chart::{TableData, TableOptions, table, table_toggle};
use crate::flat;
use crate::format::{decimal, month_text};
use crate::i18n::{tr, trf, trn};
use crate::panel::Panel;
use crate::shell::ShellModel;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{ChartStyle, Item, Row, Timeline};

/// The Timeline destination: the timeline's view model, the event editor, and what the timeline's view keeps.
#[derive(Default)]
pub struct TimelineScreen {
    /// The timeline's view model.
    pub model: TimelineModel,
    /// The event editor, which an event on the timeline opens.
    pub events: EventsScreen,
    /// The entry the readout is on.
    selected: f64,
    /// Whether the entries are shown as a table.
    as_table: bool,
    /// The timeline's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
}

/// A point on the axis as its label: the year, or the year with its decimal when a tick falls inside one.
fn year_text(time: f64) -> String {
    if time.fract() == 0.0 { format!("{time:.0}") } else { decimal(time, 1) }
}

/// What the timeline asked for: an event in the editor, or the editor's new event form.
enum Go {
    /// The event of this id.
    Event(String),
    /// The editor's new event form.
    Editor,
}

impl TimelineScreen {
    /// Shows the timeline over the shell's household. `true` when an event was opened in the event editor, which the
    /// shell then shows; "Add an event" asks the shell for the editor's new event form itself.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> bool {
        self.model.refresh(shell);
        // A timeline with nothing dated has no control.
        self.first = None;
        let mut shown =
            Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| self.page(ui));
        // The body may run twice in a pass: what the real run asked for is what counts.
        match shown.settle(|_, open| open.take()).flatten() {
            Some(Go::Event(id)) => self.events.model.open(shell, &id),
            Some(Go::Editor) => {
                // The editor opens on its new shared event form, as its own "Add a shared event" does.
                shell.ask_form(AddForm::Event);
                false
            }
            None => false,
        }
    }

    /// The timeline's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// Shows the event editor over the shell's household.
    pub fn show_events(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.events.show(ui, shell);
    }

    /// The page; the event to open in the editor, or the new event form, when one was asked for.
    fn page(&mut self, ui: &mut Ui) -> Option<Go> {
        if let Some(reading) = self.model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return None;
        }
        let (start, last) = self.model.months()?;
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let scenario = self.model.scenario_name();
        let heading = trf(
            "Timeline of {scenario}, from {start} to {last}, the last month of the plan",
            &[("scenario", &scenario), ("start", &month_text(start)), ("last", &month_text(last))],
        );
        let open = Panel::new(heading.clone()).show(ui, |ui| self.chart(ui, start, &heading)).flatten().map(Go::Event);
        // A new household has no events: say so, with the way to add one (#392).
        let events = self.model.entries().iter().any(|placed| matches!(placed.mark.kind, MarkKind::Event(_)));
        if !events {
            Text::new(tr("No events yet. A dated change, such as a move, a gift or a sale, is an event."))
                .shade(Shade::Muted)
                .show(ui);
            let add = flat::icon_button(tr("Add an event"), flat::ADD)
                .description(tr("Opens the event editor on the form for a new shared event."))
                .show(ui);
            self.first = self.first.or(Some(add.response.id));
            if add.clicks > 0 {
                return Some(Go::Editor);
            }
        }
        open
    }

    /// What the timeline's panel holds under its title: the lanes' key, the chart or its table, the readout and the
    /// button that opens the event shown; the id of the event to open, when one was asked for.
    fn chart(&mut self, ui: &mut Ui, start: Month, heading: &str) -> Option<String> {
        Text::new(tr(
            "Each person and dependant has a lane, with their age now; the household's lane holds what is about no one in particular. A bar lasts a span; a point is one month.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if !self.model.passed().is_empty() {
            Text::new(trf(
                "Before the plan's start, so not on the timeline: {entries}.",
                &[("entries", &self.model.passed().join("; "))],
            ))
            .shade(Shade::Muted)
            .show(ui);
        }

        let model = &self.model;
        let lanes = model.lanes();
        let lane_names: Vec<String> = lanes
            .iter()
            .enumerate()
            .map(|(i, lane)| match model.age(i, start) {
                Some(age) => trf("{name} ({age} now)", &[("name", &lane.name), ("age", &age.to_string())]),
                None => lane.name.clone(),
            })
            .collect();
        let items: Vec<Vec<Item<'_>>> = lanes
            .iter()
            .map(|lane| {
                lane.marks
                    .iter()
                    .map(|m| Item { label: &m.label, start: axis_time(m.start), end: m.end.map(axis_time) })
                    .collect()
            })
            .collect();
        let rows: Vec<Row<'_>> = lane_names.iter().zip(&items).map(|(label, items)| Row { label, items }).collect();
        let chart = Timeline::new(&rows);
        let entries = model.entries();
        if entries.is_empty() {
            Text::new(tr("Nothing is dated in this scenario yet.")).shade(Shade::Muted).show(ui);
            return None;
        }
        let summary = chart.summary();
        let lanes_text: Vec<String> = summary
            .rows
            .iter()
            .map(|r| {
                let points = trn(u64::try_from(r.points).unwrap_or(u64::MAX), "{n} point", "{n} points");
                let bars = trn(u64::try_from(r.bars).unwrap_or(u64::MAX), "{n} span", "{n} spans");
                trf("{lane}: {points} and {bars}", &[("lane", r.label), ("points", &points), ("bars", &bars)])
            })
            .collect();
        let count = trn(u64::try_from(entries.len()).unwrap_or(u64::MAX), "{n} entry", "{n} entries");
        let name = trf(
            "{heading}: {count}. {lanes}.",
            &[("heading", heading), ("count", &count), ("lanes", &lanes_text.join("; "))],
        );
        let top = entries.len().saturating_sub(1) as f64;
        self.selected = self.selected.clamp(0.0, top);
        let index = (self.selected.round().max(0.0) as usize).min(entries.len() - 1);
        // Wide and low: about a line and a half a lane, with the axis under them, so the readout stays in view.
        let ratio = (32.0 / (1.0 + rows.len() as f32)).clamp(3.0, 10.0);
        Picture::painter(name, ThumbAspect::from_ratio(ratio), |cx: &ContentPainterCx<'_>, rect| {
            let style = ChartStyle::from_tokens(cx.style_cx().tokens);
            chart.paint(&cx.painter, rect, &style, &year_text, Some(index));
        })
        .extent(PictureSize::Fill)
        .show(ui);
        Text::new(tr(
            "Each lane is named at its left, with its own marker shape and fill. Names of the entries are not painted on the chart yet: the readout below and the table name each one.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        let readout = entries.get(index).map(|placed| self.model.entry_text(placed)).unwrap_or_default();
        let mut first = None;
        Field::new(tr("Entry shown")).show(ui, |ui, _| {
            let slider =
                Slider::new(Bind::bound(&mut self.selected), 0.0..=top).step(1.0).value_text(readout.clone()).show(ui);
            first = Some(slider.response.id);
        });
        Text::new(readout).show(ui);
        self.first = first;
        let mut open = None;
        if let Some(Placed { mark, .. }) = entries.get(index)
            && let MarkKind::Event(id) = &mark.kind
            && flat::icon_button(trf("Open {event} in the event editor", &[("event", &mark.label)]), flat::OPEN)
                .description(tr("Shows the event's dates and effects, where you can change them."))
                .show(ui)
                .clicks
                > 0
        {
            open = Some(id.clone());
        }
        Text::new(tr(
            "Dragging an event on the timeline to move it, and the first shortfall after a projection, are not built yet. Change an event's dates in the event editor.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        table_toggle(ui, &mut self.as_table);
        if self.as_table {
            let headers = vec![
                tr("Month").to_owned(),
                tr("Last month").to_owned(),
                tr("Lane").to_owned(),
                tr("Age").to_owned(),
                tr("Entry").to_owned(),
                tr("Source").to_owned(),
            ];
            let rows: Vec<Vec<String>> = self
                .model
                .entries()
                .iter()
                .map(|placed| {
                    let lane = self.model.lanes().get(placed.lane).map(|l| l.name.clone()).unwrap_or_default();
                    vec![
                        month_text(placed.mark.start),
                        placed.mark.last().map(month_text).unwrap_or_default(),
                        lane,
                        self.model.age(placed.lane, placed.mark.start).map(|a| a.to_string()).unwrap_or_default(),
                        placed.mark.label.clone(),
                        placed.mark.source.clone().unwrap_or_default(),
                    ]
                })
                .collect();
            table(ui, &TableData { label: heading.to_owned(), headers, rows }, &TableOptions::full_height());
        }
        open
    }
}
