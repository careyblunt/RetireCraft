//! The Net worth destination's view (docs/07 §11.2 "Net worth", §11.4, §11.7 C1, C4, C9; #537, epic #533 N1–N7,
//! R1–R7): net worth by kind of wealth, from the recorded history to the plan's end, as stacked bars with the total as a
//! line, a "Today" divider, the plan's events, each person's stages and ages, the layer switches and the years shown;
//! the key figures as tiles over it (#640), one fact under it, and the ways to where each part is changed. It changes nothing in the
//! household: it only reads.
//!
//! It reads the projection the Overview shows ([`ShellModel::projection`]), so it starts no run of its own, and in the
//! what-if mode it shows the what-if result, as every results screen does (C4). The plan's events are named as the
//! Events hub names them, so it reads them through the Events hub's own model.

use super::assumptions::listed;
use super::chart_parts::{AxisRow, Divider, EventMark, Overline, Stage};
use super::chart_view::{Lead, person_names};
use super::common::{Stamp, stamp};
use super::data::Who;
use super::events::{EventKey, EventsModel};
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, SeriesChart, about_output_titled, series_chart_headed,
    what_if_notices,
};
use super::needs;
use super::net_worth::{Dated, NetWorthModel, debts_layer, key_figure_tiles, property_layer};
use super::timeline::{MarkKind, TimelineModel};
use crate::flat;
use crate::format::{basis, money};
use crate::header::Header;
use crate::i18n::{tr, trf};
use crate::pass;
use crate::projection::{Failure, ProjectionScreen, about_title, failure_notice, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use crate::tile::{KeyFigure, key_figures};
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use retirecraft_money::Style;
use retirecraft_ops::project::{FiguresOut, TextOut};
use std::cell::Cell;

/// The key the chart's readout and controls are kept under.
const CHART: &str = "networth";

/// The key the "Accounts only" chart's readout and controls are kept under: its periods are not the other's, so its
/// slider and switches are its own.
const ACCOUNTS_CHART: &str = "$/";

/// What the chart shows (#663): the view's own choice, never saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    /// Net worth by kind of wealth, recorded then projected.
    #[default]
    All,
    /// The accounts' balance alone, with the spending left unpaid below zero.
    Accounts,
}

/// What the screen built from the shell's projection and household, and when.
type Key = (Option<Stamp>, bool, u64, bool);

/// What the screen shows, built once for each result.
#[derive(Default)]
struct Built {
    /// The household's name, the plan's name and whether the household is a sample.
    header: Option<(String, String, bool)>,
    /// The chart and the figures, once a result and the household are read.
    model: Option<NetWorthModel>,
    /// The key figures over the chart.
    tiles: Vec<KeyFigure>,
    /// Whether the Timeline's entries could not be read, so the life events could not be marked (#663).
    life_error: bool,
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
    /// The Timeline's own entries, which the "Accounts only" view marks on its line (#663).
    timeline: TimelineModel,
    /// What the chart shows.
    shows: Shows,
    /// Whether the control that chose it takes the focus in the next pass: the chart changed under it.
    refocus: bool,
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
        self.timeline.refresh(shell);
        let (now, what_if) = (stamp(shell), shell.what_if());
        let Some(screen) = shell.projection() else {
            self.built = None;
            return;
        };
        let key = (now, what_if, screen.runs(), screen.output().is_some());
        if self.built.as_ref().is_some_and(|(seen, _)| *seen == key) {
            return;
        }
        let built = build(&self.events, &self.timeline, screen);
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
        let NetWorthScreen { buffers, events, built, shows, refocus, .. } = self;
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
                Some(model) => {
                    let figures = built.and_then(|b| b.figures.as_ref());
                    let life_error = built.is_some_and(|b| b.life_error);
                    let tiles = built.map_or(&[][..], |b| b.tiles.as_slice());
                    page(ui, model, (tiles, figures, life_error), (*shows, *refocus), buffers, &mut drawn);
                }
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
            // With no chart to hold them, the figures and disclaimer are still said (R18).
            if let Some((figures, disclaimer)) = built.filter(|b| b.model.is_none()).and_then(|b| b.figures.as_ref()) {
                figures_and_disclaimer(ui, figures, disclaimer);
            }
            drawn
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        self.first = drawn.first;
        self.refocus = false;
        if let Some(chosen) = drawn.shows.filter(|chosen| *chosen != self.shows) {
            self.shows = chosen;
            self.refocus = true;
        }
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
    /// What the chart's switch was set to this pass, when it was changed.
    shows: Option<Shows>,
}

/// What the screen shows of the projection `screen` holds, over the household and events `events` read.
fn build(events: &EventsModel, timeline: &TimelineModel, screen: &ProjectionScreen) -> Built {
    let failure = screen.failure().cloned();
    let Some(output) = screen.output() else { return Built { failure, ..Built::default() } };
    let header = (output.household.name.clone(), output.scenario.name.clone(), output.household.sample);
    // Each person's name as the chart names them (#663), by id.
    let people: Vec<(String, String)> = events
        .reading()
        .map(|reading| {
            let names: Vec<&str> = reading.household.people.iter().map(|p| p.name.as_str()).collect();
            let named = person_names(&names);
            reading.household.people.iter().zip(named).map(|(p, name)| (p.id.clone(), name)).collect()
        })
        .unwrap_or_default();
    let life = life_marks(timeline, &people);
    let life_error = timeline.error().is_some();
    let model = events.reading().map(|reading| {
        NetWorthModel::with_life(output, &reading.household, &output.scenario.id, &dated_events(events), &life)
    });
    let tiles = model.as_ref().map(|m| key_figure_tiles(m, output)).unwrap_or_default();
    Built {
        header: Some(header),
        model,
        tiles,
        life_error,
        figures: Some((output.figures.clone(), output.disclaimer.clone())),
        failure,
    }
}

/// The plan's life events as the Timeline has them, for the "Accounts only" view to mark (#663): each retirement and
/// assumed death, each entitlement such as a State Pension starting, each event (spending steps among them), annuity
/// purchase, move and debt cleared, in the Timeline's order. The pack's milestones are left to the Timeline. A mark of
/// a person is named with them ("Ellis: Retires"); an event's `id` opens it on Events, the others have none.
fn life_marks(timeline: &TimelineModel, people: &[(String, String)]) -> Vec<Dated> {
    timeline
        .entries()
        .into_iter()
        .filter(|placed| placed.mark.kind != MarkKind::Milestone)
        .map(|placed| {
            let mark = placed.mark;
            let lane = timeline.lanes().get(placed.lane);
            let (id, name) = match (&mark.kind, lane) {
                (MarkKind::Event(id), _) => (id.clone(), mark.label.clone()),
                (_, Some(lane)) if lane.who.is_some() => {
                    // A person is named as the age rows name them, so an unnamed one, or two of one name, are told apart.
                    let named = match &lane.who {
                        Some(Who::Person(id)) => people.iter().find(|(p, _)| p == id).map(|(_, name)| name.as_str()),
                        _ => None,
                    };
                    let who = named.unwrap_or(&lane.name);
                    (String::new(), trf("{who}: {entry}", &[("who", who), ("entry", &mark.label)]))
                }
                _ => (String::new(), mark.label.clone()),
            };
            Dated { id, name, month: mark.start }
        })
        .collect()
}

/// The money of `model` in words.
fn amount(model: &NetWorthModel, value: f64) -> String {
    money(&model.currency, value, Style::NoMinor)
}

/// The chart, the key figures over it, the fact under it and the ways to where each part is changed.
fn page(
    ui: &mut Ui,
    model: &NetWorthModel,
    (tiles, figures, life_error): (&[KeyFigure], Option<&(FiguresOut, TextOut)>, bool),
    (shows, refocus): (Shows, bool),
    buffers: &mut Buffers,
    drawn: &mut Drawn,
) {
    key_figures(ui, CHART, tiles);
    let accounts = shows == Shows::Accounts;
    let only = &model.accounts_only;
    // With a history, the heading says its money differs from the projection's (C6, #549 review).
    let heading = if accounts {
        trf("Accounts only by tax year, {basis}", &[("basis", basis(model.real))])
    } else if model.recorded > 0 {
        trf("Net worth by kind of wealth: recorded, then {basis}", &[("basis", basis(model.real))])
    } else {
        trf("Net worth by kind of wealth, {basis}", &[("basis", basis(model.real))])
    };
    let divider = (!accounts && model.recorded > 0).then(|| Divider { at: model.recorded, label: tr("Today") });
    // The plan's events, and each item first recorded after the history's first month, where it starts (#538): its
    // layer rises there because it is first counted, not because anything grew.
    let started: Vec<(String, usize)> = if accounts {
        Vec::new()
    } else {
        model.first_recorded.iter().map(|s| (trf("{item} first recorded", &[("item", &s.name)]), s.period)).collect()
    };
    let marks: &[super::net_worth::Marked] = if accounts { &only.marks } else { &model.events };
    let events: Vec<EventMark<'_>> = started
        .iter()
        .map(|(label, period)| EventMark { period: *period, label })
        .chain(only.short.iter().filter(|_| accounts).map(|s| EventMark { period: s.period, label: &s.text }))
        .chain(marks.iter().map(|e| EventMark { period: e.period, label: &e.name }))
        .collect();
    let started_lines: Vec<String> = if accounts {
        Vec::new()
    } else {
        model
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
            .collect()
    };
    let stages: Vec<Stage<'_>> = if accounts {
        Vec::new()
    } else {
        model.stages.iter().map(|(label, first, last)| Stage { label, first: *first, last: *last }).collect()
    };
    let age_rows = if accounts { &only.ages } else { &model.ages };
    let ages: Vec<AxisRow<'_>> = age_rows.iter().map(|(label, values)| AxisRow { label, values }).collect();
    let picked: Cell<Option<Shows>> = Cell::new(None);
    let switch: Cell<Option<Id>> = Cell::new(None);
    // The choice of view leads the chart's row of controls, outside the fold, its label beside it (#663).
    let lead = |ui: &mut Ui| {
        Text::new(tr("Net worth view:")).show(ui);
        let entries = [
            Entry::new(Shows::All, tr("All of net worth").to_owned()),
            Entry::new(Shows::Accounts, tr("Accounts only").to_owned()),
        ];
        let mut chosen = shows;
        let select = Select::new(tr("Net worth view").to_owned(), Bind::bound(&mut chosen), &entries).show(ui);
        switch.set(Some(select.response.id));
        // The chart changed under the control: the focus stays on it, and what it now shows is said.
        if refocus && pass::real(ui.ctx()) {
            select.response.request_focus();
        }
        if chosen != shows {
            picked.set(Some(chosen));
        }
    };
    let (labels, series, ranges) = if accounts {
        (&only.labels, &only.series, &only.ranges)
    } else {
        (&model.labels, &model.series, &model.ranges)
    };
    let chart = SeriesChart {
        heading: &heading,
        labels,
        series,
        kind: if accounts { ChartKind::Lines } else { ChartKind::Stacked },
        currency: &model.currency,
        shares: false,
        point: if accounts { tr("Tax year on the accounts chart") } else { tr("Period on the chart") },
        parts: ChartParts {
            line: if accounts { None } else { Some(Overline::Total(tr("Total net worth"))) },
            divider,
            events: &events,
            stages: &stages,
            ages: &ages,
            places: if accounts { &[] } else { &model.places },
            controls: Some(ChartControls { ranges, kept: None, lead: Some(Lead(&lead)) }),
            skip_zero: false,
            zero_line: accounts,
            skip_missing: accounts,
        },
    };
    let head = |_: &mut Ui| {};
    let mut asked = None;
    let key = if accounts { ACCOUNTS_CHART } else { CHART };
    let pick = series_chart_headed(ui, key, &chart, buffers, ChartNotes::Tall, head, |ui, pick| {
        // The events of the period the readout is on, each a way to its own task on Events (#541, epic #533 R3): a mark
        // pressed puts the readout on its period, and these follow it.
        let marked: Vec<_> =
            if accounts { only.events_at(pick.index).collect() } else { model.events_at(pick.index).collect() };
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
        if accounts {
            if life_error {
                Text::new(tr("The plan's life events could not be marked, as the timeline could not be read."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            // One fact, and nothing more (R17).
            let fact = match &only.short {
                Some(short) => short.fact.clone(),
                None => tr("On this path, spending is paid in full in every tax year of the plan.").to_owned(),
            };
            Text::new(fact).show(ui);
            return;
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
    // What the chart rests on, in its fold, closed until the user opens it (#660): what the accounts view counts, then
    // the figures and the disclaimer.
    // The fold is the screen's, shared by both views; its title names the figures' tax years, so they are said without
    // opening it (#660).
    let title = figures.map_or_else(|| tr("About this chart").to_owned(), |(figures, _)| about_title(figures));
    about_output_titled(ui, CHART, &title, &[], buffers, |ui| {
        if accounts {
            for line in [
                tr(
                    "Accounts only counts the balance of every account at the end of each tax year. Property and debts are left out.",
                ),
                tr(
                    "Balances stop at zero. Spending that can't be paid is not carried forward as a debt: below zero, the chart adds up what could not be paid, from the plan's start to each tax year.",
                ),
                tr(
                    "Each mark is a date in the plan. Where marks fall close together they are gathered into one box that says how many.",
                ),
                tr("This is one path, the plan's own assumptions at the deterministic rate. It is not a forecast."),
            ] {
                Text::new(line).shade(Shade::Muted).show(ui);
            }
        }
        if let Some((figures, disclaimer)) = figures {
            figures_and_disclaimer(ui, figures, disclaimer);
        }
    });
    drawn.shows = picked.get();
    if let Some(chosen) = picked.get() {
        let said = match chosen {
            Shows::All => tr("Showing all of net worth."),
            Shows::Accounts => tr("Showing accounts only."),
        };
        pass::announce(ui.ctx(), || [said]);
    }
    // The choice of view comes first in the chart's row of controls, so it is the screen's first stop.
    drawn.first = drawn.first.or(switch.get()).or(pick.first);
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
