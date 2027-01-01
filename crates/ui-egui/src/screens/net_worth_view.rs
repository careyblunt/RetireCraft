//! The Net worth destination's view (docs/07 §11.2 "Net worth", §11.4, §11.7 C1, C4, C9; #537, epic #533 N1–N7,
//! R1–R7): net worth by kind of wealth, from the recorded history to the plan's end, as stacked bars with the total as a
//! line, a "Today" divider, the plan's events, each person's stages and ages, the layer switches and the years shown;
//! the key figures over it, one fact under it, and the ways to where each part is changed. It changes nothing in the
//! household: it only reads.
//!
//! It reads the projection the Overview shows ([`ShellModel::projection`]), so it starts no run of its own, and in the
//! what-if mode it shows the what-if result, as every results screen does (C4). The plan's events are named as the
//! Events hub names them, so it reads them through the Events hub's own model.

use super::assumptions::listed;
use super::chart_parts::{AxisRow, Divider, EventMark, Overline, Stage};
use super::common::{Stamp, stamp};
use super::events::{EventKey, EventsModel};
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, SeriesChart, series_chart_headed, what_if_notices,
};
use super::needs;
use super::net_worth::{Dated, NetWorthModel, debts_layer, property_layer};
use crate::flat;
use crate::format::{basis, money, month_text};
use crate::header::Header;
use crate::i18n::{tr, trf};
use crate::pass;
use crate::projection::{Failure, ProjectionScreen, failure_notice, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use craft::egui::{Id, Ui};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use retirecraft_money::Style;
use retirecraft_ops::project::{FiguresOut, TextOut};

/// The key the chart's readout and controls are kept under.
const CHART: &str = "networth";

/// What the screen built from the shell's projection and household, and when.
type Key = (Option<Stamp>, bool, u64, bool);

/// What the screen shows, built once for each result.
#[derive(Default)]
struct Built {
    /// The household's name, the plan's name and whether the household is a sample.
    header: Option<(String, String, bool)>,
    /// The chart and the figures, once a result and the household are read.
    model: Option<NetWorthModel>,
    /// The figures and disclaimer of the result.
    figures: Option<(FiguresOut, TextOut)>,
    /// Why the last run failed, while it stands.
    failure: Option<Failure>,
}

/// The Net worth destination: what it keeps between passes.
#[derive(Default)]
pub struct NetWorthScreen {
    buffers: Buffers,
    /// The plan's events and the household as the screens show it, read as the Events hub reads them.
    events: EventsModel,
    built: Option<(Key, Built)>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
}

/// Each event on in the plan with a date within it, named as the Events hub names it, with the month it starts.
fn dated_events(events: &EventsModel) -> Vec<Dated> {
    let Ok(spans) = events.spans() else { return Vec::new() };
    events
        .rows()
        .iter()
        .filter(|row| row.enabled)
        .filter_map(|row| {
            let span = spans.get(&row.event.id)?;
            let name = events.task_item_name(&EventKey::of(row));
            Some(Dated { id: row.event.id.clone(), name, month: span.start })
        })
        .collect()
}

impl NetWorthScreen {
    /// The model the screen shows, if a result and the household are read: for tests and scripts.
    pub fn model(&self) -> Option<&NetWorthModel> {
        self.built.as_ref().and_then(|(_, built)| built.model.as_ref())
    }

    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// Reads the shell's projection and household again when either has moved on since the last pass.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        self.events.refresh(shell);
        let (now, what_if) = (stamp(shell), shell.what_if());
        let Some(screen) = shell.projection() else {
            self.built = None;
            return;
        };
        let key = (now, what_if, screen.runs(), screen.output().is_some());
        if self.built.as_ref().is_some_and(|(seen, _)| *seen == key) {
            return;
        }
        let built = build(&self.events, screen);
        self.built = Some((key, built));
    }

    /// Shows the screen over the shell's household and its current plan. Where a control on it asked to go: Accounts or
    /// Home and debts, where the parts are changed, or an event marked on the chart, on Events.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<NetWorthGo> {
        self.first = None;
        // A plan with nothing to project shows what it still needs, not a chart of zeros (#392, rule 15).
        let needs = shell.needs();
        if needs::blocks(&needs) {
            if let Some(form) = needs::page(ui, &needs, View::NetWorth) {
                shell.ask_form(form);
            }
            return None;
        }
        self.refresh(shell);
        let NetWorthScreen { buffers, events, built, .. } = self;
        let built = built.as_ref().map(|(_, b)| b);
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut drawn = Drawn::default();
            if !needs.is_empty() {
                drawn.form = needs::show(ui, &needs, View::NetWorth);
            }
            if let Some(error) = events.error() {
                Notice::new(Tone::Bad, error.to_owned()).show(ui);
            }
            if let Some(header) = built.and_then(|b| b.header.as_ref()) {
                Header { household: &header.0, plan: &header.1, sample: header.2, one_path: true }.show(ui);
            }
            if let Some(reading) = events.reading() {
                // With no result (the projection failed) the header is not drawn, but a sample is still said to be one.
                if built.is_none_or(|b| b.header.is_none()) && reading.household.sample {
                    Text::new(tr("This is a sample household, not a real one.")).shade(Shade::Muted).show(ui);
                }
                what_if_notices(ui, reading);
            }
            if let Some(failure) = built.and_then(|b| b.failure.as_ref()) {
                failure_notice(ui, failure);
            }
            match built.and_then(|b| b.model.as_ref()) {
                Some(model) => page(ui, model, buffers, &mut drawn),
                // A result with no household read to draw it over: say what that means, under the notice saying why,
                // rather than wait for ever (rule 15).
                None if built.is_some_and(|b| b.header.is_some()) => {
                    Notice::new(Tone::Bad, tr("The household could not be read, so its net worth can't be shown."))
                        .show(ui);
                }
                None if built.is_some_and(|b| b.failure.is_none()) => {
                    Text::new(tr("Projecting the plan.")).show(ui);
                }
                None => {}
            }
            if let Some((figures, disclaimer)) = built.and_then(|b| b.figures.as_ref()) {
                figures_and_disclaimer(ui, figures, disclaimer);
            }
            drawn
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        self.first = drawn.first;
        if let Some(form) = drawn.form {
            shell.ask_form(form);
            return None;
        }
        drawn.go
    }
}

/// Where a control on the Net worth destination asked to go.
#[derive(Clone, Debug, PartialEq)]
pub enum NetWorthGo {
    /// A view, where a part is changed.
    View(View),
    /// The event with this id, opened in its task on Events (#541).
    Event(String),
}

/// What one pass drew: the screen's first control, and what was asked.
#[derive(Default)]
struct Drawn {
    first: Option<Id>,
    /// Where a link asked to go.
    go: Option<NetWorthGo>,
    /// The form a button of what the plan still needs asked for.
    form: Option<needs::AddForm>,
}

/// What the screen shows of the projection `screen` holds, over the household and events `events` read.
fn build(events: &EventsModel, screen: &ProjectionScreen) -> Built {
    let failure = screen.failure().cloned();
    let Some(output) = screen.output() else { return Built { failure, ..Built::default() } };
    let header = (output.household.name.clone(), output.scenario.name.clone(), output.household.sample);
    let model = events
        .reading()
        .map(|reading| NetWorthModel::of(output, &reading.household, &output.scenario.id, &dated_events(events)));
    Built { header: Some(header), model, figures: Some((output.figures.clone(), output.disclaimer.clone())), failure }
}

/// The money of `model` in words.
fn amount(model: &NetWorthModel, value: f64) -> String {
    money(&model.currency, value, Style::NoMinor)
}

/// One key figure (#533 N3): its short label over its amount, and the full sentence that is its accessible name.
struct Figure {
    /// The short label shown over the amount.
    label: String,
    /// The amount, or what stands for it.
    amount: String,
    /// The whole figure in one sentence: its accessible name.
    sentence: String,
}

/// The key figures (#533 N3): net worth now, at each person's retirement and at the plan's end.
fn key_figures(model: &NetWorthModel) -> Vec<Figure> {
    let mut figures = Vec::new();
    figures.push(match model.now {
        Some((month, total)) => {
            let total = amount(model, total);
            Figure {
                label: tr("Now").to_owned(),
                sentence: trf(
                    "Now: net worth {amount}, as recorded in {month}.",
                    &[("amount", &total), ("month", &month_text(month))],
                ),
                amount: total,
            }
        }
        None => Figure {
            label: tr("Now").to_owned(),
            amount: tr("Nothing recorded yet").to_owned(),
            sentence: tr("Now: nothing is recorded yet.").to_owned(),
        },
    });
    for at in &model.retirements {
        let total = amount(model, at.amount);
        let (label, sentence) = match at.age {
            Some(age) => (
                trf(
                    "At {person}'s retirement ({age}, {year})",
                    &[("person", &at.person), ("age", &age.to_string()), ("year", &at.label)],
                ),
                trf(
                    "At {person}'s retirement ({age}, {year}): net worth {amount}, at age {age} in tax year {year}.",
                    &[("person", &at.person), ("age", &age.to_string()), ("year", &at.label), ("amount", &total)],
                ),
            ),
            None => (
                trf("At {person}'s retirement ({year})", &[("person", &at.person), ("year", &at.label)]),
                trf(
                    "At {person}'s retirement ({year}): net worth {amount}, in tax year {year}.",
                    &[("person", &at.person), ("year", &at.label), ("amount", &total)],
                ),
            ),
        };
        figures.push(Figure { label, amount: total, sentence });
    }
    if let Some(end) = &model.end {
        let total = amount(model, end.amount);
        let sentence = if end.ages.is_empty() {
            trf("At the plan's end ({year}): net worth {amount}.", &[("year", &end.label), ("amount", &total)])
        } else {
            trf(
                "At the plan's end ({year}): net worth {amount}, with {ages}.",
                &[("year", &end.label), ("ages", &end.ages.join(", ")), ("amount", &total)],
            )
        };
        figures.push(Figure {
            label: trf("At the plan's end ({year})", &[("year", &end.label)]),
            amount: total,
            sentence,
        });
    }
    figures
}

/// Draws `figure`: its label in caption type over its amount in strong type. A screen reader reads the label as the
/// whole sentence, which starts with the label, and skips the amount, so the figure is said once, in full.
fn show_figure(ui: &mut Ui, figure: &Figure) {
    Stack::new().gap(Gap::None).show(ui, |ui, _| {
        let label = Text::new(figure.label.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        let shown = Text::new(figure.amount.clone()).role(TypeRole::BodyStrong).show(ui);
        // Only the nodes the texts wrote in this run: a measuring run writes none.
        let ctx = ui.ctx().clone();
        if ctx.has_accesskit_node(label.id) && ctx.has_accesskit_node(shown.id) {
            ctx.accesskit_node_builder(label.id, |node| node.set_label(figure.sentence.clone()));
            ctx.accesskit_node_builder(shown.id, |node| node.set_hidden());
        }
    });
}

/// The chart, the key figures over it, the fact under it and the ways to where each part is changed.
fn page(ui: &mut Ui, model: &NetWorthModel, buffers: &mut Buffers, drawn: &mut Drawn) {
    // With a history, the heading says its money differs from the projection's (C6, #549 review).
    let heading = if model.recorded > 0 {
        trf("Net worth by kind of wealth: recorded, then {basis}", &[("basis", basis(model.real))])
    } else {
        trf("Net worth by kind of wealth, {basis}", &[("basis", basis(model.real))])
    };
    let divider = (model.recorded > 0).then(|| Divider { at: model.recorded, label: tr("Today") });
    // The plan's events, and each item first recorded after the history's first month, where it starts (#538): its
    // layer rises there because it is first counted, not because anything grew.
    let started: Vec<(String, usize)> =
        model.first_recorded.iter().map(|s| (trf("{item} first recorded", &[("item", &s.name)]), s.period)).collect();
    let events: Vec<EventMark<'_>> = started
        .iter()
        .map(|(label, period)| EventMark { period: *period, label })
        .chain(model.events.iter().map(|e| EventMark { period: e.period, label: &e.name }))
        .collect();
    let started_lines: Vec<String> = model
        .first_recorded
        .iter()
        .map(|s| {
            let month = model.labels.get(s.period).cloned().unwrap_or_default();
            if s.opens {
                trf(
                    "{item} was first recorded in {month}: {group} starts there.",
                    &[("item", &s.name), ("month", &month), ("group", &s.group)],
                )
            } else {
                trf(
                    "{item} was first recorded in {month}: {group} counts it from there, so the rise is not growth.",
                    &[("item", &s.name), ("month", &month), ("group", &s.group)],
                )
            }
        })
        .collect();
    let stages: Vec<Stage<'_>> =
        model.stages.iter().map(|(label, first, last)| Stage { label, first: *first, last: *last }).collect();
    let ages: Vec<AxisRow<'_>> = model.ages.iter().map(|(label, values)| AxisRow { label, values }).collect();
    let chart = SeriesChart {
        heading: &heading,
        labels: &model.labels,
        series: &model.series,
        kind: ChartKind::Stacked,
        currency: &model.currency,
        shares: false,
        point: tr("Period on the chart"),
        parts: ChartParts {
            line: Some(Overline::Total(tr("Total net worth"))),
            divider,
            events: &events,
            stages: &stages,
            ages: &ages,
            places: &model.places,
            controls: Some(ChartControls { ranges: &model.ranges, kept: None, lead: None }),
            skip_zero: false,
        },
    };
    let figures = key_figures(model);
    let head = |ui: &mut Ui| {
        // The Overview's words for the single path are the model (#537).
        // One row of labelled figures (#549 review), each label kept with its amount; it wraps when it must.
        Row::new().wrap(true).gap(Gap::Section).show(ui, |ui, _| {
            for figure in &figures {
                show_figure(ui, figure);
            }
        });
    };
    let mut asked = None;
    let pick = series_chart_headed(ui, CHART, &chart, buffers, ChartNotes::Tall, head, |ui, pick| {
        // The events of the period the readout is on, each a way to its own task on Events (#541, epic #533 R3): a mark
        // pressed puts the readout on its period, and these follow it.
        let marked: Vec<_> = model.events_at(pick.index).collect();
        if pick.clicked.is_some() && !marked.is_empty() {
            let names: Vec<String> = marked.iter().map(|e| e.name.clone()).collect();
            pass::announce(ui.ctx(), || {
                [trf("Under the chart: open {events} on Events.", &[("events", &listed(&names))])]
            });
        }
        for event in marked {
            let open = flat::icon_button(trf("Open {event} on Events", &[("event", &event.name)]), flat::ROW_CLOSED)
                .description(tr("Opens the event's own task on Events, where what it does is changed."))
                .show(ui);
            if open.clicks > 0 {
                asked = Some(event.id.clone());
            }
        }
        let has = |layer: &str| model.series.iter().any(|(name, _)| name == layer);
        let key = match (has(property_layer()), has(debts_layer())) {
            (true, true) => tr("Above zero: accounts by role, and property. Below zero: debts."),
            (false, true) => tr("Above zero: accounts by role. Below zero: debts."),
            (true, false) => tr("Above zero: accounts by role, and property. Nothing is owed."),
            (false, false) => tr("Above zero: accounts by role. Nothing is owed."),
        };
        Text::new(key).shade(Shade::Muted).show(ui);
        if model.recorded > 0 {
            Text::new(tr("Before Today each amount is as recorded, in the money of its month."))
                .shade(Shade::Muted)
                .show(ui);
        }
        for line in &started_lines {
            Text::new(line.clone()).shade(Shade::Muted).show(ui);
        }
        // One fact, and nothing more (#533 N7, R17).
        if let Some((year, highest)) = &model.highest {
            Text::new(trf(
                "On this path, net worth is highest in tax year {year}: {amount}.",
                &[("year", year), ("amount", &amount(model, *highest))],
            ))
            .show(ui);
        }
    });
    drawn.first = drawn.first.or(pick.first);
    if let Some(id) = asked {
        drawn.go = Some(NetWorthGo::Event(id));
    }
    // Where each part is changed (#533 N5).
    // Named as the rail names the destination, with the tab each opens (#549 review).
    Text::new(tr(
        "Accounts are changed on Assets and debts, on its Accounts tab, and property and debts on its Home and debts tab.",
    ))
    .show(ui);
    let accounts = flat::icon_button(tr("Go to Assets and debts: Accounts"), flat::ROW_CLOSED)
        .description(tr("Opens the Accounts tab of Assets and debts, where accounts and their balances are changed."))
        .show(ui);
    let home = flat::icon_button(tr("Go to Assets and debts: Home and debts"), flat::ROW_CLOSED)
        .description(tr(
            "Opens the Home and debts tab of Assets and debts, where property, debts and their amounts are changed.",
        ))
        .show(ui);
    drawn.first = drawn.first.or(Some(accounts.response.id));
    if accounts.clicks > 0 {
        drawn.go = Some(NetWorthGo::View(View::Accounts));
    }
    if home.clicks > 0 {
        drawn.go = Some(NetWorthGo::View(View::HomeAndDebts));
    }
}
