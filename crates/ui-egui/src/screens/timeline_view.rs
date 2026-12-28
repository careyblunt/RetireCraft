//! The Timeline destination's view (docs/07 §11.2 "Timeline", §11.4, §11.7 C1, C7, C9; #557, #141): the timeline first, a
//! `retirecraft-charts` timeline in a picture named by its summary, each entry named on it where its name fits, and the
//! key to its shapes under it. Each entry is a target the keyboard reaches by Tab, and the arrow keys walk between them;
//! one chosen (or focused) puts the readout on it, and an event's readout has Open, which opens its task on Events. A
//! "Show as table" view lists the same entries. Under them, a line counts the run's warnings, and a fold, "About this
//! timeline", closed until the user opens it, says how to read the lanes, what lies before the plan's start and the
//! warnings themselves; one link goes to Events, where events are added and changed. The Events screen an entry opens is
//! the shell's own ([`super::events_view::EventsScreen`]): the timeline asks the shell for it (#510).

use super::fields::reading_notices;
use super::timeline::{MarkKind, Placed, TimelineModel, axis_time};
use crate::chart::{TableData, TableOptions, table, table_toggle};
use crate::flat;
use crate::format::{decimal, month_text};
use crate::i18n::{tr, trf, trn};
use crate::panel::Panel;
use crate::pass;
use crate::shell::results::Month;
use crate::shell::{ShellModel, View};
use craft::egui::accesskit::Role;
use craft::egui::{
    Color32, CornerRadius, CursorIcon, EventFilter, Id, Key, Modifiers, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::runtime::env::Env;
use craft::ui::sections::Section;
use retirecraft_charts::{ChartStyle, Item, Marker, Row, Timeline, TimelineLayout};
use std::cell::RefCell;

/// The Timeline destination: the timeline's view model and what the timeline's view keeps.
#[derive(Default)]
pub struct TimelineScreen {
    /// The timeline's view model.
    pub model: TimelineModel,
    /// The entry the readout is on, as the timeline numbers its entries.
    selected: usize,
    /// Whether the entries are shown as a table.
    as_table: bool,
    /// Whether "About this timeline" is open. Only a click on it changes this: it never opens by itself, not when the
    /// warnings change and not when a run lands (the lead, 2026-12-18).
    about_open: bool,
    /// The warnings the count line last said, so a change is announced once, outside the fold.
    said: Option<Vec<String>>,
    /// The timeline's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
}

/// A point on the axis as its label: the year, or the year with its decimal when a tick falls inside one.
fn year_text(time: f64) -> String {
    if time.fract() == 0.0 { format!("{time:.0}") } else { decimal(time, 1) }
}

/// What the timeline asked for.
enum Go {
    /// The task of the event of this id, with it chosen.
    Event(String),
    /// The Events screen, where events are added and changed.
    Events,
}

/// What the marks on the picture did this pass: where the focus is, which was chosen, and the first.
#[derive(Default)]
struct Targets {
    /// The entry that has the focus.
    focused: Option<usize>,
    /// The entry chosen by a click, Enter or Space.
    chosen: Option<usize>,
    /// The mark that is the Tab stop (the chosen entry), where F6 puts the focus.
    first: Option<Id>,
}

/// A marker's shape in words, for the key.
fn shape_name(marker: Marker) -> &'static str {
    match marker {
        Marker::Circle => tr("circle"),
        Marker::Square => tr("square"),
        Marker::Diamond => tr("diamond"),
        Marker::Triangle => tr("triangle"),
    }
}

/// Makes each entry drawn in `layout` a target of its own that the pointer and the keyboard reach, in time order: named
/// by what it is, when and whose, with whether the readout is on it. The marks are one Tab stop, as a row of a list
/// is: the entry the readout is on takes the Tab, and the left and right arrow keys move the focus itself, and the
/// readout with it, to the entry before or after, so the keyboard walks the entries without tabbing through each. A
/// mark with the focus has the theme's focus ring. Only in a real run: a widget made in a measuring run would be made
/// twice in one pass.
fn mark_targets(
    ui: &mut Ui,
    chart: &Timeline<'_>,
    layout: &TimelineLayout,
    style: &ChartStyle,
    model: &TimelineModel,
    entries: &[Placed<'_>],
    selected: usize,
) -> Targets {
    let mut out = Targets::default();
    if !pass::real(ui.ctx()) {
        return out;
    }
    let tokens = Env::of(ui).tokens.clone();
    let [r, g, b, a] = tokens.color.line.focus.0;
    let ring = Stroke::new(tokens.stroke.thick, Color32::from_rgba_unmultiplied(r, g, b, a));
    // A focused mark keeps the left and right arrow keys, which would otherwise move the focus to whatever is nearest.
    let keeps = EventFilter { horizontal_arrows: true, vertical_arrows: false, tab: false, escape: false };
    let mut ids: Vec<Id> = Vec::new();
    for (i, placed) in entries.iter().enumerate() {
        let Some(rect) = chart.item_rect(layout, style, i) else { continue };
        let rect = rect.expand(style.gap);
        let name = model.mark_name(placed);
        // Only the chosen entry is a Tab stop; the others are reached by the arrow keys, or by the pointer.
        let sense = if i == selected { Sense::click() } else { Sense::CLICK };
        // The tooltip is the entry's whole name, which the chart may have cut short.
        let response = ui.interact(rect, ui.scope_id().with(('#', i)), sense).on_hover_text(placed.mark.label.clone());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, i == selected, &name));
        // How to move between the entries is said where a screen reader lands, on the Tab stop, in its accessible
        // description only (rule 21).
        if i == selected && ui.ctx().has_accesskit_node(response.id) {
            let how =
                tr("The left and right arrow keys move between the entries. Enter shows this one in the readout.");
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(how));
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect.expand(ring.width), CornerRadius::ZERO, ring, StrokeKind::Outside);
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, keeps));
            out.focused = Some(i);
        }
        if response.clicked() {
            out.chosen = Some(i);
        }
        // The Tab stop is the chosen entry, so that is where F6 puts the focus; the first entry if none is.
        if i == selected || out.first.is_none() {
            out.first = Some(response.id);
        }
        ids.push(response.id);
    }
    if let Some(at) = out.focused {
        let step = ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                Some(1_isize)
            } else if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                Some(-1)
            } else {
                None
            }
        });
        let next =
            step.and_then(|step| at.checked_add_signed(step)).and_then(|next| ids.get(next).map(|id| (next, *id)));
        if let Some((next, id)) = next {
            ui.memory_mut(|memory| memory.request_focus_with_filter(id, keeps));
            out.focused = Some(next);
        }
    }
    out
}

impl TimelineScreen {
    /// Shows the timeline over the shell's household. The id of the event asked to be opened, whose task the shell then
    /// opens on Events, with it chosen, and shows; "Go to Events" asks the shell for the Events screen itself.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<String> {
        self.model.refresh(shell);
        // A timeline with nothing dated has no control.
        self.first = None;
        let mut shown =
            Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| self.page(ui));
        // The body may run twice in a pass: what the real run asked for is what counts.
        match shown.settle(|_, open| open.take()).flatten() {
            Some(Go::Event(id)) => Some(id),
            Some(Go::Events) => {
                shell.go_to(View::Events);
                None
            }
            None => None,
        }
    }

    /// The timeline's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// The page; where a control on it asked to go.
    fn page(&mut self, ui: &mut Ui) -> Option<Go> {
        if let Some(reading) = self.model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return None;
        }
        let (start, last) = self.model.months()?;
        let scenario = self.model.scenario_name();
        let heading = trf(
            "Timeline of {scenario}, from {start} to {last}, the last month of the plan",
            &[("scenario", &scenario), ("start", &month_text(start)), ("last", &month_text(last))],
        );
        Panel::new(heading.clone()).show(ui, |ui| self.chart(ui, start, &heading)).flatten()
    }

    /// What the timeline's panel holds under its title: the chart, its key, the readout and the button that opens the
    /// event shown, the table, the warnings' count and the fold, and the link to Events; where one asked to go.
    fn chart(&mut self, ui: &mut Ui, start: Month, heading: &str) -> Option<Go> {
        let mut go = None;
        let first = self.picture(ui, start, heading, &mut go);
        let mut first = first;
        let warnings: Vec<String> = self.model.warnings().iter().map(|w| w.sentence.clone()).collect();
        self.warnings_line(ui, &warnings);
        self.about(ui, &warnings);
        let events = flat::icon_button(tr("Go to Events"), flat::ROW_CLOSED)
            .description(tr("Opens Events, where the plan's events are added and changed."))
            .show(ui);
        first = first.or(Some(events.response.id));
        if events.clicks > 0 {
            go = Some(Go::Events);
        }
        self.first = first;
        go
    }

    /// The picture with its key, readout, Open and table; the id of its first control.
    fn picture(&mut self, ui: &mut Ui, start: Month, heading: &str, go: &mut Option<Go>) -> Option<Id> {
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
        let mut chart = Timeline::new(&rows).labelled();
        // From the plan's start, or the first entry if that is earlier, not from the first entry's own tick.
        if let Some((from, to)) = model.axis() {
            chart = chart.with_span(from, to);
        }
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
        self.selected = self.selected.min(entries.len() - 1);
        let patterns = crate::chart::patterns(ui);
        let style = ChartStyle::from_tokens(&Env::of(ui).tokens).with_patterns(patterns);
        // As high as its lanes need and no higher, up to the 4:1 it is at its lowest.
        let high = chart.height(ui.painter(), &style);
        let aspect = if high > 0.0 { (ui.available_width() / high).max(4.0) } else { 4.0 };
        let index = self.selected;
        let laid: RefCell<Option<TimelineLayout>> = RefCell::new(None);
        Picture::painter(name, ThumbAspect::from_ratio(aspect), |cx: &ContentPainterCx<'_>, rect| {
            let style = ChartStyle::from_tokens(cx.style_cx().tokens).with_patterns(patterns);
            *laid.borrow_mut() = Some(chart.paint(&cx.painter, rect, &style, &year_text, Some(index)));
        })
        .extent(PictureSize::Fill)
        .show(ui);
        // Each mark is a target of its own, after the picture, so Tab goes to the first when it leaves the picture.
        let targets = laid
            .borrow()
            .as_ref()
            .map(|layout| mark_targets(ui, &chart, layout, &style, model, &entries, index))
            .unwrap_or_default();
        // A mark chosen, or the arrow keys' move to another, puts the readout on it; the Tab stop follows it.
        if let Some(at) = targets.chosen.or(targets.focused) {
            self.selected = at;
        }
        let at = self.selected.min(entries.len() - 1);
        let readout = entries.get(at).map(|placed| self.model.entry_text(placed)).unwrap_or_default();
        if targets.chosen.is_some() {
            // The focus stays on the mark, and the readout moved: it is said.
            let said = readout.clone();
            pass::announce(ui.ctx(), || [said]);
        }
        // The key: each lane's marker shape, and what a bar and a marker are.
        let shapes: Vec<String> = lanes
            .iter()
            .enumerate()
            .map(|(i, lane)| trf("{lane}: {shape}", &[("lane", &lane.name), ("shape", shape_name(style.marker_of(i)))]))
            .collect();
        Text::new(trf(
            "Key: a bar lasts a span, such as an event; a marker is one month, such as a retirement, a pension starting or a milestone. Marker shapes by lane: {shapes}.",
            &[("shapes", &shapes.join("; "))],
        ))
        .shade(Shade::Muted)
        .show(ui);
        Text::new(readout).show(ui);
        if let Some(Placed { mark, .. }) = entries.get(at)
            && let MarkKind::Event(id) = &mark.kind
            && flat::icon_button(trf("Open {event} on Events", &[("event", &mark.label)]), flat::OPEN)
                .description(tr(
                    "Opens the event's task on Events, with it chosen, where its dates and effects can be changed.",
                ))
                .show(ui)
                .clicks
                > 0
        {
            *go = Some(Go::Event(id.clone()));
        }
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
        targets.first
    }

    /// The line under the chart that counts the warnings and points to the fold that says them (rule 15). A change in
    /// the warnings is announced, since the fold stays closed; it is never opened for the user.
    fn warnings_line(&mut self, ui: &mut Ui, warnings: &[String]) {
        let count = u64::try_from(warnings.len()).unwrap_or(u64::MAX);
        let line = trn(count, "{n} warning: see About this timeline.", "{n} warnings: see About this timeline.");
        if !warnings.is_empty() {
            Notice::new(Tone::Warn, line.clone()).show(ui);
        }
        if pass::real(ui.ctx()) {
            // The first sight of a page is read as the page is; a change after it is said.
            if self.said.as_deref().is_some_and(|said| said != warnings) && !warnings.is_empty() {
                pass::announce(ui.ctx(), || [line]);
            }
            self.said = Some(warnings.to_vec());
        }
    }

    /// The fold "About this timeline": how to read the lanes, what lies before the plan's start, and the warnings.
    /// Closed at first, and opened only by the user's click.
    fn about(&mut self, ui: &mut Ui, warnings: &[String]) {
        let mut open = self.about_open;
        let model = &self.model;
        Section::new(tr("About this timeline").to_owned()).id_salt('~').open(Bind::bound(&mut open)).show(
            ui,
            |ui, _| {
                Text::new(tr(
                    "Each person and dependant has a lane, with their age now; the household's lane, when something is about no one in particular, comes last. A bar lasts a span; a point is one month. An entry's name is drawn on the chart where it fits, and every entry is in the readout and the table.",
                ))
                .shade(Shade::Muted)
                .show(ui);
                if !model.passed().is_empty() {
                    Text::new(trf(
                        "Before the plan's start, so not on the timeline: {entries}.",
                        &[("entries", &model.passed().join("; "))],
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                }
                for warning in warnings {
                    Notice::new(Tone::Warn, warning.clone()).show(ui);
                }
            },
        );
        if pass::real(ui.ctx()) {
            self.about_open = open;
        }
    }
}
