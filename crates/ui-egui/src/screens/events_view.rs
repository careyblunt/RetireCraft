//! The event editor's view (docs/07 §5.9, §11.2 "Timeline", §11.7 C1, C5, C7, C9): the events of the current scenario,
//! the form for a new one, the editor of the event shown with its dates, anchors and effects, and for a shared event the
//! scenario's override, "Reset" and "Make this scenario's own". It reads the [`EventsModel`] and turns what the user
//! does into [`EventsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! **Points held until complete.** A point in the plan (a start, an end) is chosen in two steps: what it follows, then
//! what that needs (a person, a month, an age). A choice that needs a value is held, beside a line that says so, until
//! the value is given: no person, month or age is made up ([`PointDraft`]).

use super::common::new_id;
use super::common::{Names, PendingRemoval, boundary_words, owners_text, people_names};
use super::data::{
    Boundary, EffectData, EventCategory, EventData, EventEdge, EventEndData, EventOverrideData, EventRow, EventScope,
    FieldSet, Growth, HouseholdData, IncomeCharacter, MilestoneData, OverpaymentData, PlannedLoanData, PropertyUse,
    Role, SpendingClass, StreamDirection, Who,
};
use super::events::{
    EffectDraft, EventDraft, EventKey, EventsIntent, EventsModel, LoanDraft, NewEffect, category_name, new_effect_name,
};
use super::fields::{
    Buffers, Number, NumberInput, Questions, choice, choice_at, field_key, form, month_field, number_field,
    pack_defaults, pack_form_labelled, questions_fold, reading_notices, removal_question, required_text_field,
    text_field, text_field_at,
};
use super::home_debts::{HomeDebtsModel, RepaymentKind};
use super::income::{IncomeModel, character_words};
use super::needs::AddForm;
use crate::flat::{self, flat};
use crate::format::{label_text, money, rate_trimmed};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::access::Politeness;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// What a point in the plan follows, as the editor offers it (docs/07 §5.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    /// The plan's first month.
    PlanStart,
    /// The plan's last month.
    PlanEnd,
    /// A fixed month.
    Date,
    /// When a person retires.
    AtRetirement,
    /// When a person dies.
    AtDeath,
    /// When a person or dependant reaches an age.
    AtAge,
    /// Months before a person's death.
    BeforeDeath,
    /// One of the pack's milestones.
    Milestone,
    /// When a debt is cleared.
    DebtCleared,
    /// Relative to another event.
    Event,
}

impl PointKind {
    /// Every kind, in the order the editor lists them.
    pub const ALL: [PointKind; 10] = [
        PointKind::PlanStart,
        PointKind::PlanEnd,
        PointKind::Date,
        PointKind::AtRetirement,
        PointKind::AtDeath,
        PointKind::AtAge,
        PointKind::BeforeDeath,
        PointKind::Milestone,
        PointKind::DebtCleared,
        PointKind::Event,
    ];

    /// The kind in words.
    pub fn name(self) -> &'static str {
        match self {
            PointKind::PlanStart => tr("The start of the plan"),
            PointKind::PlanEnd => tr("The end of the plan"),
            PointKind::Date => tr("A month"),
            PointKind::AtRetirement => tr("When someone retires"),
            PointKind::AtDeath => tr("At someone's death"),
            PointKind::AtAge => tr("When someone reaches an age"),
            PointKind::BeforeDeath => tr("Months before someone's death"),
            PointKind::Milestone => tr("A milestone the rules set"),
            PointKind::DebtCleared => tr("When a debt is cleared"),
            PointKind::Event => tr("Relative to another event"),
        }
    }
}

/// A point being chosen: what it follows, and what that needs, each held until given.
#[derive(Clone, Debug, PartialEq)]
pub struct PointDraft {
    /// What it follows; `None` until chosen.
    pub kind: Option<PointKind>,
    /// The person, for a retirement, a death or months before one.
    pub person: Option<String>,
    /// The person or dependant whose age it follows.
    pub who: Option<Who>,
    /// The month.
    pub month: Option<Month>,
    /// The age.
    pub age: Option<u8>,
    /// Months before a death.
    pub months: Option<u32>,
    /// The milestone: its person and code.
    pub milestone: Option<(String, String)>,
    /// The debt.
    pub debt: Option<String>,
    /// The other event.
    pub event: Option<String>,
    /// The other event's start or end.
    pub edge: EventEdge,
    /// Months after (positive) or before (negative) that edge.
    pub offset: Option<i32>,
}

impl Default for PointDraft {
    fn default() -> Self {
        PointDraft {
            kind: None,
            person: None,
            who: None,
            month: None,
            age: None,
            months: None,
            milestone: None,
            debt: None,
            event: None,
            edge: EventEdge::Start,
            offset: None,
        }
    }
}

impl PointDraft {
    /// The draft of a point already set: complete.
    pub fn of(point: &Boundary) -> PointDraft {
        let blank = PointDraft::default();
        match point {
            Boundary::PlanStart => PointDraft { kind: Some(PointKind::PlanStart), ..blank },
            Boundary::PlanEnd => PointDraft { kind: Some(PointKind::PlanEnd), ..blank },
            Boundary::Date(month) => PointDraft { kind: Some(PointKind::Date), month: Some(*month), ..blank },
            Boundary::AtRetirement(who) => {
                PointDraft { kind: Some(PointKind::AtRetirement), person: Some(who.clone()), ..blank }
            }
            Boundary::AtDeath(who) => PointDraft { kind: Some(PointKind::AtDeath), person: Some(who.clone()), ..blank },
            Boundary::AtAge(who, age) => {
                PointDraft { kind: Some(PointKind::AtAge), who: Some(who.clone()), age: Some(*age), ..blank }
            }
            Boundary::BeforeDeath { who, months } => PointDraft {
                kind: Some(PointKind::BeforeDeath),
                person: Some(who.clone()),
                months: Some(*months),
                ..blank
            },
            Boundary::Milestone { who, code } => {
                PointDraft { kind: Some(PointKind::Milestone), milestone: Some((who.clone(), code.clone())), ..blank }
            }
            Boundary::DebtCleared(debt) => {
                PointDraft { kind: Some(PointKind::DebtCleared), debt: Some(debt.clone()), ..blank }
            }
            Boundary::Event { id, edge, offset_months } => PointDraft {
                kind: Some(PointKind::Event),
                event: Some(id.clone()),
                edge: *edge,
                offset: Some(*offset_months),
                ..blank
            },
        }
    }

    /// The point, once everything its kind needs is given.
    pub fn build(&self) -> Option<Boundary> {
        Some(match self.kind? {
            PointKind::PlanStart => Boundary::PlanStart,
            PointKind::PlanEnd => Boundary::PlanEnd,
            PointKind::Date => Boundary::Date(self.month?),
            PointKind::AtRetirement => Boundary::AtRetirement(self.person.clone()?),
            PointKind::AtDeath => Boundary::AtDeath(self.person.clone()?),
            PointKind::AtAge => Boundary::AtAge(self.who.clone()?, self.age?),
            PointKind::BeforeDeath => Boundary::BeforeDeath { who: self.person.clone()?, months: self.months? },
            PointKind::Milestone => {
                let (who, code) = self.milestone.clone()?;
                Boundary::Milestone { who, code }
            }
            PointKind::DebtCleared => Boundary::DebtCleared(self.debt.clone()?),
            PointKind::Event => {
                Boundary::Event { id: self.event.clone()?, edge: self.edge, offset_months: self.offset? }
            }
        })
    }
}

/// How an event ends, as the editor offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EndKind {
    /// It has no end: a single moment.
    Moment,
    /// After a number of months.
    For,
    /// At a point.
    Until,
}

/// What a point can follow in this household: its people and dependants, the pack's milestones, its debts and its
/// events, each with its name.
#[derive(Clone, Debug, Default)]
pub struct Anchors {
    /// The names everything is written with.
    pub names: Names,
    /// The people, by id and name.
    pub people: Vec<(String, String)>,
    /// The people and dependants.
    pub whos: Vec<(Who, String)>,
    /// The milestones, by person and code, in words with the person.
    pub milestones: Vec<((String, String), String)>,
    /// The debts.
    pub debts: Vec<(String, String)>,
    /// The events a point can follow: for a scenario's own event, or its change to a shared one, those on in the
    /// scenario; for a shared event, the shared events ([`Anchors::for_shared`]). The core refuses any other (#337).
    pub events: Vec<(String, String)>,
    /// The shared events, as stored, by id and name: those a shared event can follow.
    pub shared_events: Vec<(String, String)>,
    /// The events known to have no end, so that nothing can be dated from their end: of [`Anchors::events`], as the
    /// scenario has them; for a shared event, of the shared events as stored ([`Anchors::for_shared`]). The core
    /// refuses a date from the end of one (#384).
    pub open_events: Vec<String>,
    /// The shared events, as stored, that have no end.
    pub shared_open_events: Vec<String>,
    /// The event whose start and end are being chosen, if any: its start can't follow it, and its end can follow only
    /// its start, since any other way is a cycle (#357).
    pub own: Option<String>,
    /// The accounts, with their roles.
    pub accounts: Vec<(String, String, Role)>,
    /// The current scenario's streams, which a scaling can multiply.
    pub streams: Vec<(String, String)>,
    /// The properties, owned or planned by a purchase, which a sale can sell.
    pub properties: Vec<(String, String)>,
    /// The fields of a property's pack facts, for a purchase.
    pub property_fields: FieldSet,
    /// The ids of every debt held or planned, in any scenario: a new loan takes none of them.
    pub taken_debts: Vec<String>,
    /// Whether the streams offered are those a shared event can scale: those in every scenario that has it.
    pub shared_streams: bool,
}

impl Anchors {
    /// What `model`'s household offers.
    pub fn of(model: &EventsModel) -> Anchors {
        let names = model.names();
        let mut anchors = Anchors::default();
        if let Some(reading) = model.reading() {
            let h = &reading.household;
            anchors.people = h.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
            anchors.whos = h.people.iter().map(|p| (Who::Person(p.id.clone()), p.name.clone())).collect();
            anchors.whos.extend(h.dependants.iter().map(|d| (Who::Dependant(d.id.clone()), d.name.clone())));
            anchors.debts = h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())).collect();
            anchors.accounts = h.accounts.iter().map(|a| (a.id.clone(), a.name.clone(), a.role())).collect();
            anchors.properties = h.properties.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
            if let Some(scenario) = h.scenarios.iter().find(|s| Some(s.id.as_str()) == model.scenario()) {
                anchors.streams = scenario.streams.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
            }
        }
        // What the events plan: the properties purchases buy, and the loans they start, which a sale or an
        // overpayment can name.
        let events = model.shared().iter().chain(model.rows().iter().map(|r| &r.event));
        for effect in events.flat_map(|e| &e.effects) {
            if let EffectData::BuyProperty { property, loan, .. } = effect {
                if !anchors.properties.iter().any(|(id, _)| *id == property.id) {
                    anchors.properties.push((property.id.clone(), property.name.clone()));
                }
                if let Some(loan) = loan
                    && !anchors.debts.iter().any(|(id, _)| *id == loan.id)
                {
                    anchors.debts.push((loan.id.clone(), loan.name.clone()));
                }
            }
        }
        anchors.property_fields = model.property_fields().clone();
        anchors.taken_debts = model.planning().debts;
        anchors.milestones = names
            .milestones
            .iter()
            .map(|((who, code), label)| {
                (
                    (who.clone(), code.clone()),
                    trf("{person}: {milestone}", &[("person", &names.person(who)), ("milestone", label)]),
                )
            })
            .collect();
        // A shared event the scenario switches off is left out of its plan, so nothing there can follow it (#337). A
        // detached copy takes its id, and the plan holds the copy; were an id twice among those on, the first is
        // kept, as the core keeps it.
        // A row's event has the scenario's change applied, so its end is the one in force there.
        for row in model.rows().iter().filter(|r| r.enabled) {
            if !anchors.events.iter().any(|(id, _)| *id == row.event.id) {
                anchors.events.push((row.event.id.clone(), row.event.name.clone()));
                if row.event.end.is_none() {
                    anchors.open_events.push(row.event.id.clone());
                }
            }
        }
        anchors.shared_events = model.shared().iter().map(|e| (e.id.clone(), e.name.clone())).collect();
        anchors.shared_open_events = model.shared().iter().filter(|e| e.end.is_none()).map(|e| e.id.clone()).collect();
        anchors.names = names;
        anchors
    }

    /// What `household` offers a point that is not an event's: its people and dependants, the pack's `milestones` in
    /// the scenario, its debts and its accounts. No other event is offered.
    pub fn of_household(household: &HouseholdData, milestones: &[MilestoneData]) -> Anchors {
        let h = household;
        let mut names = Names::default();
        names.people.extend(h.people.iter().map(|p| (p.id.clone(), p.name.clone())));
        names.people.extend(h.dependants.iter().map(|d| (d.id.clone(), d.name.clone())));
        names.debts.extend(h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())));
        names
            .milestones
            .extend(milestones.iter().map(|m| ((m.who.clone(), m.code.clone()), label_text(&m.label, &h.currency))));
        let milestones = names
            .milestones
            .iter()
            .map(|((who, code), label)| {
                (
                    (who.clone(), code.clone()),
                    trf("{person}: {milestone}", &[("person", &names.person(who)), ("milestone", label)]),
                )
            })
            .collect();
        let mut whos: Vec<(Who, String)> =
            h.people.iter().map(|p| (Who::Person(p.id.clone()), p.name.clone())).collect();
        whos.extend(h.dependants.iter().map(|d| (Who::Dependant(d.id.clone()), d.name.clone())));
        Anchors {
            people: h.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect(),
            whos,
            milestones,
            debts: h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())).collect(),
            events: Vec::new(),
            shared_events: Vec::new(),
            open_events: Vec::new(),
            shared_open_events: Vec::new(),
            own: None,
            accounts: h.accounts.iter().map(|a| (a.id.clone(), a.name.clone(), a.role())).collect(),
            streams: Vec::new(),
            properties: h.properties.iter().map(|p| (p.id.clone(), p.name.clone())).collect(),
            property_fields: FieldSet::default(),
            taken_debts: Vec::new(),
            shared_streams: false,
            names,
        }
    }
}

impl Anchors {
    /// What a shared event, `event` (none for one not added yet), can name: as these, but with only the streams in every
    /// scenario that doesn't switch the event off, since the core needs a stream it scales in each of them, and only
    /// the shared events to follow, since another scenario has none of this one's own.
    #[must_use]
    pub fn for_shared(&self, household: &HouseholdData, event: Option<&str>) -> Anchors {
        /// The part of a scenario's override of a shared event that switches it off.
        #[derive(serde::Deserialize)]
        struct Switch {
            enabled: Option<bool>,
        }
        let off = |overrides: &BTreeMap<String, Value>| {
            event
                .and_then(|id| overrides.get(id))
                .and_then(|o| serde_json::from_value::<Switch>(o.clone()).ok())
                .is_some_and(|o| o.enabled == Some(false))
        };
        let mut kept = household.scenarios.iter().filter(|s| !off(&s.event_overrides));
        let streams = match kept.next() {
            Some(first) => {
                let rest: Vec<_> = kept.collect();
                first
                    .streams
                    .iter()
                    .filter(|stream| rest.iter().all(|s| s.streams.iter().any(|other| other.id == stream.id)))
                    .map(|stream| (stream.id.clone(), stream.name.clone()))
                    .collect()
            }
            None => Vec::new(),
        };
        Anchors {
            streams,
            shared_streams: true,
            events: self.shared_events.clone(),
            open_events: self.shared_open_events.clone(),
            ..self.clone()
        }
    }
}

/// What the editor holds between passes: what is typed, and the points and ends being chosen, by field key. Cleared when
/// the model's revision moves on, so every field shows the value in force.
#[derive(Default)]
pub struct EditorState {
    /// What the fields hold as typed.
    pub buffers: Buffers,
    points: BTreeMap<String, PointDraft>,
    ends: BTreeMap<String, EndKind>,
    /// The fields of how an amount rises, or how much an overpayment pays, that wait for a value to be typed.
    fixed: BTreeSet<String>,
    /// The loans being added to, or changed on, a purchase, until everything they need is given.
    loans: BTreeMap<String, LoanDraft>,
    /// The one-off amounts switched from out to in that wait for a cash or taxable account to go to.
    incoming: BTreeSet<String>,
    seen: u64,
}

impl EditorState {
    /// Clears what is typed and held when the model's revision moved on.
    pub fn sync(&mut self, revision: u64) {
        self.buffers.sync(revision);
        if revision != self.seen {
            self.points.clear();
            self.ends.clear();
            self.fixed.clear();
            self.loans.clear();
            self.incoming.clear();
            self.seen = revision;
        }
    }

    /// Drops what is typed and held in the fields keyed under `prefix`: for a form that closes or opens again, so it
    /// shows its draft and not what was typed into it before.
    pub fn forget(&mut self, prefix: &str) {
        self.buffers.forget(prefix);
        let under = |key: &String| key == prefix || key.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'));
        self.points.retain(|key, _| !under(key));
        self.ends.retain(|key, _| !under(key));
        self.fixed.retain(|key| !under(key));
        self.incoming.retain(|key| !under(key));
        self.loans.retain(|key, _| !under(key));
    }
}

/// A choice of one of `options`, or none yet, which `none` names.
fn optional<T: Clone + PartialEq + Send + Sync + std::fmt::Debug + 'static>(
    none: &str,
    options: impl Iterator<Item = (T, String)>,
) -> Vec<Entry<Option<T>>> {
    let mut entries = vec![Entry::new(None, none.to_owned())];
    entries.extend(options.map(|(value, name)| Entry::new(Some(value), name)));
    entries
}

/// A point in the plan labelled `label`, showing `current` (none for a point not yet set): what it follows, and what
/// that needs. The point when a complete one that differs from `current` is chosen; while it lacks something, a line
/// beside it says what, and nothing commits.
pub fn point_field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    current: Option<&Boundary>,
    anchors: &Anchors,
    state: &mut EditorState,
) -> Option<Boundary> {
    point_of(ui, label, key, current, anchors, EventEdge::Start, state)
}

/// [`point_field`] for the `side` of the event [`Anchors::own`] names: its start is offered every event but itself, and
/// its end only the start of itself (#357). Nothing is offered the end of an event known to have no end (#384).
fn point_of(
    ui: &mut Ui,
    label: &str,
    key: &str,
    current: Option<&Boundary>,
    anchors: &Anchors,
    side: EventEdge,
    state: &mut EditorState,
) -> Option<Boundary> {
    let own = anchors.own.as_deref();
    let follows = |id: &str| side == EventEdge::End || own != Some(id);
    let draft =
        state.points.entry(key.to_owned()).or_insert_with(|| current.map(PointDraft::of).unwrap_or_default()).clone();
    let mut next = draft.clone();
    let kinds = optional(tr("Choose what it follows"), PointKind::ALL.iter().map(|k| (*k, k.name().to_owned())));
    if let Some(kind) = choice(ui, label, draft.kind, &kinds)
        && kind != draft.kind
    {
        // What the new kind needs starts empty, except the person, who carries over between the kinds that name one.
        next = PointDraft { kind, person: draft.person.clone(), ..PointDraft::default() };
    }
    let sub = |part: &str| trf("{point}: {part}", &[("point", label), ("part", part)]);
    let buffers = &mut state.buffers;
    match next.kind {
        None | Some(PointKind::PlanStart | PointKind::PlanEnd) => {}
        Some(PointKind::Date) => {
            if let Some(month) = month_field(ui, &sub(tr("month")), buffers, &field_key(key, 1), next.month) {
                next.month = Some(month);
            }
        }
        Some(PointKind::AtRetirement | PointKind::AtDeath | PointKind::BeforeDeath) => {
            let people = optional(tr("Choose someone"), anchors.people.iter().cloned());
            if let Some(person) = choice(ui, &sub(tr("whose")), next.person.clone(), &people) {
                next.person = person;
            }
            if next.kind == Some(PointKind::BeforeDeath) {
                let months_key = field_key(key, 2);
                let label = sub(tr("months before"));
                let input = NumberInput::new(
                    &label,
                    &months_key,
                    next.months.map(f64::from),
                    Number::Whole(Some(tr("months"))),
                )
                .range(Some(1.0), Some(1200.0))
                .required();
                if let Some(Some(months)) = number_field(ui, buffers, input) {
                    next.months = Some(months as u32);
                }
            }
        }
        Some(PointKind::AtAge) => {
            let whos = optional(tr("Choose someone"), anchors.whos.iter().cloned());
            if let Some(who) = choice(ui, &sub(tr("whose age")), next.who.clone(), &whos) {
                next.who = who;
            }
            let age_key = field_key(key, 3);
            let label = sub(tr("age"));
            let input = NumberInput::new(&label, &age_key, next.age.map(f64::from), Number::Whole(Some(tr("years"))))
                .range(Some(0.0), Some(120.0))
                .required();
            if let Some(Some(age)) = number_field(ui, buffers, input) {
                next.age = Some(age as u8);
            }
        }
        Some(PointKind::Milestone) => {
            let milestones = optional(tr("Choose a milestone"), anchors.milestones.iter().cloned());
            if let Some(milestone) = choice(ui, &sub(tr("milestone")), next.milestone.clone(), &milestones) {
                next.milestone = milestone;
            }
            if anchors.milestones.is_empty() {
                Text::new(tr("The rules set no milestones in this scenario, or they could not be read."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        }
        Some(PointKind::DebtCleared) => {
            let debts = optional(tr("Choose a debt"), anchors.debts.iter().cloned());
            if let Some(debt) = choice(ui, &sub(tr("debt")), next.debt.clone(), &debts) {
                next.debt = debt;
            }
        }
        Some(PointKind::Event) => {
            let offered = || anchors.events.iter().filter(|(id, _)| follows(id));
            let mut events = optional(tr("Choose an event"), offered().cloned());
            // An event already set that this point can no longer follow is still shown, by name, and kept until
            // another is picked; a line says the point can't be worked out from it.
            let stray = next.event.clone().filter(|id| !offered().any(|(offered, _)| offered == id));
            if let Some(id) = &stray {
                let name = anchors.names.events.get(id).cloned().unwrap_or_else(|| id.clone());
                events.push(Entry::new(Some(id.clone()), name));
            }
            if let Some(event) = choice(ui, &sub(tr("event")), next.event.clone(), &events) {
                // An end set to follow its own event, or a point set to follow an event with no end, follows its
                // start, the one edge offered with it.
                let open = event.as_ref().is_some_and(|id| anchors.open_events.contains(id));
                if event.is_some() && (event.as_deref() == own || open) {
                    next.edge = EventEdge::Start;
                }
                next.event = event;
            }
            if let Some(id) = stray.filter(|id| next.event.as_ref() == Some(id)) {
                let name = anchors.names.events.get(&id).cloned().unwrap_or(id);
                Text::new(trf(
                    "{event} is not among the events this point can follow here, so it can't be worked out from it. Choose another.",
                    &[("event", &name)],
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
            let itself = own.is_some() && next.event.as_deref() == own;
            let open = next.event.as_ref().is_some_and(|id| anchors.open_events.contains(id));
            // An end already set to its own end, or a point to the end of an event with no end, as a file can hold
            // it, is still shown by name, beside a line that says why it can't be.
            let mut edges = vec![Entry::new(EventEdge::Start, tr("Its start"))];
            if !(itself || open) || next.edge == EventEdge::End {
                edges.push(Entry::new(EventEdge::End, tr("Its end")));
            }
            if let Some(edge) = choice(ui, &sub(tr("from")), next.edge, &edges) {
                next.edge = edge;
            }
            if itself && next.edge == EventEdge::End {
                Text::new(tr("An event can't end at its own end. Choose its start.")).shade(Shade::Muted).show(ui);
            } else if let Some(id) = next.event.as_ref().filter(|_| open && next.edge == EventEdge::End) {
                let name = anchors.names.events.get(id).cloned().unwrap_or_else(|| id.clone());
                Text::new(trf(
                    "{event} has no end, so nothing can be dated from its end. Choose its start.",
                    &[("event", &name)],
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
            let offset_key = field_key(key, 4);
            let label = sub(tr("months after"));
            let input =
                NumberInput::new(&label, &offset_key, next.offset.map(f64::from), Number::Whole(Some(tr("months"))))
                    .range(Some(-1200.0), Some(1200.0))
                    .help(tr("A negative number is months before."))
                    .required();
            if let Some(Some(offset)) = number_field(ui, buffers, input) {
                next.offset = Some(offset as i32);
            }
        }
    }
    state.points.insert(key.to_owned(), next.clone());
    match next.build() {
        Some(point) => (current != Some(&point)).then_some(point),
        None => {
            Text::new(trf("{point} changes once everything it needs is given.", &[("point", label)]))
                .shade(Shade::Muted)
                .show(ui);
            None
        }
    }
}

/// How an event ends, labelled `label`, showing `current`: `Some` with the new end when one is chosen that differs. With
/// `moment` the choices take in "a single moment" (no end). A choice that needs a value is held until it is given.
pub fn end_field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    current: Option<&EventEndData>,
    moment: bool,
    anchors: &Anchors,
    state: &mut EditorState,
) -> Option<Option<EventEndData>> {
    let now = match current {
        None => EndKind::Moment,
        Some(EventEndData::For { .. }) => EndKind::For,
        Some(EventEndData::Until(_)) => EndKind::Until,
    };
    let kind = *state.ends.entry(key.to_owned()).or_insert(now);
    let mut kinds = Vec::new();
    if moment || kind == EndKind::Moment {
        kinds.push(Entry::new(EndKind::Moment, tr("No end: a single moment")));
    }
    kinds.push(Entry::new(EndKind::For, tr("After a number of months")));
    kinds.push(Entry::new(EndKind::Until, tr("At a point in the plan")));
    let mut kind = kind;
    if let Some(picked) = choice(ui, label, kind, &kinds) {
        kind = picked;
        state.ends.insert(key.to_owned(), picked);
    }
    match kind {
        EndKind::Moment => (current.is_some() && moment).then_some(None),
        EndKind::For => {
            let shown = match current {
                Some(EventEndData::For { months }) => Some(f64::from(*months)),
                _ => None,
            };
            let months_key = field_key(key, 5);
            let months_label = trf("{end}: months", &[("end", label)]);
            let input = NumberInput::new(&months_label, &months_key, shown, Number::Whole(Some(tr("months"))))
                .range(Some(1.0), Some(1200.0))
                .required();
            if shown.is_none() {
                Text::new(trf("{end} changes once the months are typed.", &[("end", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            match number_field(ui, &mut state.buffers, input) {
                Some(Some(months)) => Some(Some(EventEndData::For { months: months as u32 })),
                _ => None,
            }
        }
        EndKind::Until => {
            let until = match current {
                Some(EventEndData::Until(point)) => Some(point),
                _ => None,
            };
            let point_label = trf("{end}: point", &[("end", label)]);
            point_of(ui, &point_label, &field_key(key, 6), until, anchors, EventEdge::End, state)
                .map(|point| Some(EventEndData::Until(point)))
        }
    }
}

/// The name of `id` among `options`, or the id when it has none.
fn named(options: &[(String, String)], id: &str) -> String {
    options.iter().find(|(o, _)| o == id).map_or_else(|| id.to_owned(), |(_, name)| name.clone())
}

/// An effect in words.
pub fn effect_words(effect: &EffectData, anchors: &Anchors, currency: &str) -> String {
    let amount = |v: f64| money(currency, v, Style::Full);
    let account = |id: &str| {
        anchors.accounts.iter().find(|(a, _, _)| a == id).map_or_else(|| id.to_owned(), |(_, name, _)| name.clone())
    };
    let debt = |id: &str| anchors.names.debts.get(id).cloned().unwrap_or_else(|| id.to_owned());
    match effect {
        EffectData::Flow { direction: super::data::StreamDirection::Income, annual_amount, .. } => {
            trf("Income of {amount} a year, in plan-start money", &[("amount", &amount(*annual_amount))])
        }
        EffectData::Flow { direction: super::data::StreamDirection::Expense, annual_amount, .. } => {
            trf("Spending of {amount} a year, in plan-start money", &[("amount", &amount(*annual_amount))])
        }
        EffectData::LumpSum { direction, amount: value, real, account: to, .. } => {
            let basis = if *real { tr("in today's money") } else { tr("in the money of its date") };
            let place = to.as_deref().map(account);
            match (direction, place) {
                (super::data::StreamDirection::Income, Some(place)) => trf(
                    "{amount} in, {basis}, to {account}",
                    &[("amount", &amount(*value)), ("basis", basis), ("account", &place)],
                ),
                (super::data::StreamDirection::Income, None) => {
                    trf("{amount} in, {basis}", &[("amount", &amount(*value)), ("basis", basis)])
                }
                (super::data::StreamDirection::Expense, Some(place)) => trf(
                    "{amount} out, {basis}, from {account}",
                    &[("amount", &amount(*value)), ("basis", basis), ("account", &place)],
                ),
                (super::data::StreamDirection::Expense, None) => trf(
                    "{amount} out, {basis}, by the usual order of withdrawals",
                    &[("amount", &amount(*value)), ("basis", basis)],
                ),
            }
        }
        EffectData::ScaleStream { stream, factor } => trf(
            "Multiplies the stream {stream} by {factor}",
            &[("stream", &named(&anchors.streams, stream)), ("factor", &rate_trimmed(*factor, 2))],
        ),
        EffectData::ScaleContribution { account: to, factor } => trf(
            "Multiplies the contributions to {account} by {factor}",
            &[("account", &account(to)), ("factor", &rate_trimmed(*factor, 2))],
        ),
        EffectData::Overpay { liability, amount: OverpaymentData::Fixed(value), .. } => {
            trf("Pays {amount} off {debt}", &[("amount", &amount(*value)), ("debt", &debt(liability))])
        }
        EffectData::Overpay { liability, amount: OverpaymentData::ClearInFull, .. } => {
            trf("Clears {debt} in full", &[("debt", &debt(liability))])
        }
        EffectData::SellProperty { property, share, .. } => trf(
            "Sells {share} of the property {property}",
            &[("share", &rate_trimmed(*share, 2)), ("property", &named(&anchors.properties, property))],
        ),
        EffectData::BuyProperty { property, price, loan, .. } => {
            let bought =
                trf("Buys {property} for {price}", &[("property", &property.name), ("price", &amount(*price))]);
            match loan {
                Some(loan) => {
                    trf("{bought}, with a loan of {loan}", &[("bought", &bought), ("loan", &amount(loan.amount))])
                }
                None => bought,
            }
        }
    }
}

/// The choices of whom an event is about: no one in particular, or a person or dependant.
fn about_entries(anchors: &Anchors) -> Vec<Entry<Option<Who>>> {
    optional(tr("No one in particular"), anchors.whos.iter().cloned())
}

fn category_entries() -> Vec<Entry<EventCategory>> {
    EventCategory::ALL.iter().map(|c| Entry::new(*c, category_name(*c))).collect()
}

/// A field's label within an effect: the field's own name, after the effect's (such as "Effect 2") when it has one, so
/// that no two fields of a form share a name (rule 21).
fn effect_label(effect: Option<&str>, field: &str) -> String {
    match effect {
        Some(effect) => trf("{effect}: {field}", &[("effect", effect), ("field", field)]),
        None => field.to_owned(),
    }
}

/// How a yearly amount rises, as a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rise {
    Prices,
    Fixed,
    Flat,
}

impl Rise {
    fn of(growth: &Growth) -> Rise {
        match growth {
            Growth::Inflation { .. } => Rise::Prices,
            Growth::Fixed(_) => Rise::Fixed,
            Growth::None => Rise::Flat,
        }
    }
}

/// How a yearly amount rises: with prices, held between a lowest and a highest yearly rate when they are typed; by a
/// fixed yearly rate; or not at all. A switch to a fixed rate is held until the rate is typed. The new growth when one
/// is complete.
fn rise_field(
    ui: &mut Ui,
    effect: Option<&str>,
    key: &str,
    current: &Growth,
    state: &mut EditorState,
) -> Option<Growth> {
    let set = Rise::of(current);
    let shown = if state.fixed.contains(key) { Rise::Fixed } else { set };
    let entries = vec![
        Entry::new(Rise::Prices, tr("With inflation")),
        Entry::new(Rise::Fixed, tr("By a fixed yearly rate")),
        Entry::new(Rise::Flat, tr("Not at all")),
    ];
    let mut out = None;
    if let Some(picked) = choice(ui, &effect_label(effect, tr("Rises")), shown, &entries)
        && picked != shown
    {
        state.fixed.remove(key);
        match picked {
            Rise::Prices => out = Some(Growth::Inflation { floor: None, cap: None }),
            Rise::Flat => out = Some(Growth::None),
            Rise::Fixed if set != Rise::Fixed => {
                state.fixed.insert(key.to_owned());
            }
            Rise::Fixed => {}
        }
    }
    if out.is_some() {
        return out;
    }
    let held = state.fixed.contains(key);
    match current {
        _ if held || matches!(current, Growth::Fixed(_)) => {
            let now = match current {
                Growth::Fixed(rate) if !held => Some(*rate),
                _ => None,
            };
            if now.is_none() {
                Text::new(tr("Type the yearly rate: how it rises changes once it is typed."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let rate_key = field_key(key, 1);
            let label = effect_label(effect, tr("Yearly rise"));
            let input =
                NumberInput::new(&label, &rate_key, now, Number::Percent).range(Some(-1.0), Some(1.0)).required();
            if let Some(Some(rate)) = number_field(ui, &mut state.buffers, input) {
                state.fixed.remove(key);
                out = Some(Growth::Fixed(rate));
            }
        }
        Growth::Inflation { floor, cap } => {
            // The lowest and highest rates are advanced (#429 row 67, #432): folded away, open when one is typed. The
            // fold is named apart from a purchase's "Advanced" pack facts, so no two share a name (rule 21).
            let (floor_key, cap_key) = (field_key(key, 2), field_key(key, 3));
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                let label = effect_label(effect, tr("Rises at least"));
                let input = NumberInput::new(&label, &floor_key, *floor, Number::Percent)
                    .range(Some(-1.0), Some(1.0))
                    .help(tr("A yearly rate it never rises less than, whatever prices do. Empty: no lowest rate."));
                if let Some(floor) = number_field(ui, buffers, input) {
                    out = Some(Growth::Inflation { floor, cap: *cap });
                }
                let label = effect_label(effect, tr("Rises at most"));
                let input = NumberInput::new(&label, &cap_key, *cap, Number::Percent)
                    .range(Some(-1.0), Some(1.0))
                    .help(tr("A yearly rate it never rises more than, whatever prices do. Empty: no highest rate."));
                if let Some(cap) = number_field(ui, buffers, input) {
                    out = Some(Growth::Inflation { floor: *floor, cap });
                }
                out.as_ref().map(|g| matches!(g, Growth::Inflation { floor, cap } if floor.is_some() || cap.is_some()))
            };
            let questions = Questions {
                valued: floor.is_some() || cap.is_some(),
                alerts: vec![floor_key.clone(), cap_key.clone()],
                body: &mut body,
            };
            let title = effect_label(effect, tr("Advanced: how it rises"));
            questions_fold(ui, &field_key(key, 4), &title, questions, &mut state.buffers);
        }
        Growth::Fixed(_) | Growth::None => {}
    }
    out
}

/// Whether spending is essential or a guardrail may cut it: the class picked when it changes.
fn class_field(ui: &mut Ui, effect: Option<&str>, current: SpendingClass) -> Option<SpendingClass> {
    let entries = vec![
        Entry::new(SpendingClass::Essential, tr("Essential: never cut")),
        Entry::new(SpendingClass::Discretionary, tr("Discretionary: a guardrail may cut it")),
    ];
    choice(ui, &effect_label(effect, tr("Spending is")), current, &entries).filter(|c| *c != current)
}

/// What income is, for tax, among `offered`, and the character `current` when it is not one of them, which is named as
/// it is: the code picked when it changes.
fn character_field(ui: &mut Ui, effect: Option<&str>, current: &str, offered: &[IncomeCharacter]) -> Option<String> {
    let mut entries: Vec<Entry<String>> = offered.iter().map(|c| Entry::new(c.code(), character_words(*c))).collect();
    if !offered.iter().any(|c| c.code() == current) {
        entries.push(Entry::new(current.to_owned(), IncomeModel::character_name(current)));
    }
    choice(ui, &effect_label(effect, tr("What the income is")), current.to_owned(), &entries).filter(|c| c != current)
}

/// Who pays or receives an amount: no one named, or one of the household's people or dependants. The new one when it
/// changes.
fn counterparty_field(
    ui: &mut Ui,
    effect: Option<&str>,
    current: Option<&Who>,
    anchors: &Anchors,
) -> Option<Option<Who>> {
    let entries = optional(tr("No one named"), anchors.whos.iter().cloned());
    choice(ui, &effect_label(effect, tr("Paid to or by")), current.cloned(), &entries)
        .filter(|picked| picked.as_ref() != current)
}

/// The account an amount goes to (`incoming`: a cash or taxable account, as the core needs) or comes from (any, or the
/// usual order of withdrawals). The account set is offered even when it is of another role, so it is never shown as
/// something else. The new one when it changes.
fn account_field(
    ui: &mut Ui,
    effect: Option<&str>,
    incoming: bool,
    current: Option<&str>,
    anchors: &Anchors,
) -> Option<Option<String>> {
    let (label, none) = if incoming {
        (tr("Goes to"), tr("Choose a cash or taxable account"))
    } else {
        (tr("Paid from"), tr("The usual order of withdrawals"))
    };
    account_choice(ui, &effect_label(effect, label), none, incoming, current, anchors)
}

/// A choice of account labelled `label`, `none` naming no account: only cash and taxable accounts when `deposit`, as
/// money coming in needs, else any. The account set is offered even when it is of another role, or unknown, so it is
/// never shown as something else. The new one when it changes.
fn account_choice(
    ui: &mut Ui,
    label: &str,
    none: &str,
    deposit: bool,
    current: Option<&str>,
    anchors: &Anchors,
) -> Option<Option<String>> {
    let accounts: Vec<(String, String)> = anchors
        .accounts
        .iter()
        .filter(|(id, _, role)| !deposit || matches!(role, Role::Cash | Role::Taxable) || Some(id.as_str()) == current)
        .map(|(id, name, _)| (id.clone(), name.clone()))
        .collect();
    id_choice(ui, label, none, current, &accounts)
}

/// A choice labelled `label` of one of `options` by id, `none` naming none yet; `current` is offered even when it is
/// not one of them, by its id. The new one when it changes.
fn id_choice(
    ui: &mut Ui,
    label: &str,
    none: &str,
    current: Option<&str>,
    options: &[(String, String)],
) -> Option<Option<String>> {
    let mut entries = optional(none, options.iter().cloned());
    if let Some(current) = current
        && !options.iter().any(|(id, _)| id == current)
    {
        entries.push(Entry::new(Some(current.to_owned()), current.to_owned()));
    }
    choice(ui, label, current.map(str::to_owned), &entries).filter(|picked| picked.as_deref() != current)
}

/// For a shared event, why the streams offered may be fewer than the current scenario has.
fn shared_streams_note(ui: &mut Ui, anchors: &Anchors) {
    if anchors.shared_streams {
        Text::new(tr(
            "A shared event can scale only a stream that every scenario that has the event holds, so only those are offered.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    }
}

/// What a scaling multiplies by, as a percentage: the new factor when it is typed.
fn factor_field(
    ui: &mut Ui,
    effect: Option<&str>,
    key: &str,
    current: Option<f64>,
    state: &mut EditorState,
) -> Option<f64> {
    let label = effect_label(effect, tr("Multiplied by"));
    let input = NumberInput::new(&label, key, current, Number::Percent)
        .range(Some(0.0), Some(10.0))
        .help(tr("100% leaves it as it is, 50% halves it and 0% stops it."))
        .required();
    number_field(ui, &mut state.buffers, input).flatten()
}

/// An amount of money labelled `field`: the new amount when it is typed, `Some(None)` when it is emptied.
fn money_field(
    ui: &mut Ui,
    (effect, field): (Option<&str>, &str),
    key: &str,
    current: Option<f64>,
    currency: &str,
    state: &mut EditorState,
) -> Option<Option<f64>> {
    let label = effect_label(effect, field);
    let input = NumberInput::new(&label, key, current, Number::Money(currency)).range(Some(0.0), None);
    number_field(ui, &mut state.buffers, input)
}

/// How much an overpayment pays, as a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HowMuch {
    All,
    Fixed,
}

/// How much an overpayment pays: the whole balance, or a fixed amount, held until the amount is typed. The new
/// overpayment when one is complete.
fn overpayment_field(
    ui: &mut Ui,
    effect: Option<&str>,
    key: &str,
    current: OverpaymentData,
    currency: &str,
    state: &mut EditorState,
) -> Option<OverpaymentData> {
    let set = match current {
        OverpaymentData::Fixed(_) => HowMuch::Fixed,
        OverpaymentData::ClearInFull => HowMuch::All,
    };
    let shown = if state.fixed.contains(key) { HowMuch::Fixed } else { set };
    let entries = vec![
        Entry::new(HowMuch::All, tr("All of it: clears the debt")),
        Entry::new(HowMuch::Fixed, tr("A fixed amount")),
    ];
    if let Some(picked) = choice(ui, &effect_label(effect, tr("How much")), shown, &entries)
        && picked != shown
    {
        state.fixed.remove(key);
        match picked {
            HowMuch::All => return Some(OverpaymentData::ClearInFull),
            HowMuch::Fixed if set != HowMuch::Fixed => {
                state.fixed.insert(key.to_owned());
            }
            HowMuch::Fixed => {}
        }
    }
    let held = state.fixed.contains(key);
    if !held && set == HowMuch::All {
        return None;
    }
    let now = match current {
        OverpaymentData::Fixed(amount) if !held => Some(amount),
        _ => None,
    };
    if now.is_none() {
        Text::new(tr("Type the amount: how much it pays changes once it is typed.")).shade(Shade::Muted).show(ui);
    }
    let amount_key = field_key(key, 1);
    let label = effect_label(effect, tr("Amount paid off"));
    let input = NumberInput::new(&label, &amount_key, now, Number::Money(currency)).range(Some(0.0), None).required();
    match number_field(ui, &mut state.buffers, input) {
        Some(Some(amount)) => {
            state.fixed.remove(key);
            Some(OverpaymentData::Fixed(amount))
        }
        _ => None,
    }
}

/// The choices of who owns a property a purchase buys: each person in full, and, with more than one, everyone in equal
/// shares; and `current` when it is neither, in words.
fn owners_entries(current: &[(String, f64)], anchors: &Anchors) -> Vec<Entry<Vec<(String, f64)>>> {
    let mut entries: Vec<Entry<Vec<(String, f64)>>> =
        anchors.people.iter().map(|(id, name)| Entry::new(vec![(id.clone(), 1.0)], name.clone())).collect();
    if anchors.people.len() > 1 {
        let n = anchors.people.len() as f64;
        let everyone: Vec<(String, f64)> = anchors.people.iter().map(|(id, _)| (id.clone(), 1.0 / n)).collect();
        entries.push(Entry::new(everyone, tr("Everyone, in equal shares")));
    }
    if !current.is_empty() && !entries.iter().any(|e| e.value().is_some_and(|v| v.as_slice() == current)) {
        let people: BTreeMap<String, String> = anchors.people.iter().cloned().collect();
        entries.push(Entry::new(current.to_vec(), owners_text(current, &people)));
    }
    entries
}

fn usage_entries() -> Vec<Entry<PropertyUse>> {
    [PropertyUse::MainHome, PropertyUse::Other]
        .into_iter()
        .map(|u| Entry::new(u, HomeDebtsModel::usage_name(u)))
        .collect()
}

/// The fields of a loan a purchase starts: its name, amount, interest rate and how it is repaid. The draft as it is to
/// be, when one changes.
fn loan_fields(
    ui: &mut Ui,
    effect: Option<&str>,
    key: &str,
    loan: &LoanDraft,
    currency: &str,
    state: &mut EditorState,
) -> Option<LoanDraft> {
    let mut next = loan.clone();
    let label = |field: &str| effect_label(effect, field);
    if let Some(name) =
        required_text_field(ui, &label(tr("Loan name")), &mut state.buffers, &field_key(key, 1), &loan.name)
    {
        next.name = name;
    }
    let amount_key = field_key(key, 2);
    let amount_label = label(tr("Amount borrowed"));
    let input = NumberInput::new(&amount_label, &amount_key, loan.amount, Number::Money(currency))
        .range(Some(0.0), None)
        .required();
    if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input) {
        next.amount = Some(amount);
    }
    let rate_key = field_key(key, 3);
    let rate_label = label(tr("Loan interest rate"));
    let input =
        NumberInput::new(&rate_label, &rate_key, loan.rate, Number::Percent).range(Some(0.0), Some(1.0)).required();
    if let Some(Some(rate)) = number_field(ui, &mut state.buffers, input) {
        next.rate = Some(rate);
    }
    let ways = vec![
        Entry::new(RepaymentKind::Term, tr("Repaid by a month")),
        Entry::new(RepaymentKind::Payment, tr("A fixed monthly payment")),
        Entry::new(RepaymentKind::InterestOnly, tr("Interest only")),
    ];
    if let Some(way) = choice(ui, &label(tr("Loan repaid")), loan.repayment, &ways) {
        next.repayment = way;
    }
    match next.repayment {
        RepaymentKind::Payment => {
            let monthly_key = field_key(key, 4);
            let monthly_label = label(tr("Monthly payment"));
            let input = NumberInput::new(&monthly_label, &monthly_key, loan.monthly, Number::Money(currency))
                .range(Some(0.0), None)
                .required();
            if let Some(Some(monthly)) = number_field(ui, &mut state.buffers, input) {
                next.monthly = Some(monthly);
            }
        }
        RepaymentKind::Term | RepaymentKind::InterestOnly => {
            let ends_label =
                label(if next.repayment == RepaymentKind::Term { tr("Cleared by") } else { tr("Balance due") });
            if let Some(month) = month_field(ui, &ends_label, &mut state.buffers, &field_key(key, 5), loan.ends) {
                next.ends = Some(month);
            }
        }
    }
    (next != *loan).then_some(next)
}

/// The loan of a purchase already planned, `current`, or the button to add one: its fields, held until everything it
/// needs is given, and "Remove the loan". `Some` with the loan as it is to be, when it changes.
fn planned_loan(
    ui: &mut Ui,
    effect: Option<&str>,
    key: &str,
    (property, current): (&str, Option<&PlannedLoanData>),
    (anchors, currency): (&Anchors, &str),
    state: &mut EditorState,
) -> Option<Option<PlannedLoanData>> {
    let held = state.loans.get(key).cloned();
    let Some(draft) = held.or_else(|| current.map(LoanDraft::of)) else {
        let add = flat::icon_button(effect_label(effect, tr("Add a loan")), flat::ADD)
            .description(tr("Adds a loan that starts with the purchase."))
            .show(ui);
        if add.clicks > 0 {
            state.loans.insert(key.to_owned(), LoanDraft::new(trf("Loan for {property}", &[("property", property)])));
        }
        return None;
    };
    let next = loan_fields(ui, effect, key, &draft, currency, state).unwrap_or(draft);
    let mut out = None;
    let taken: Vec<&str> = anchors.taken_debts.iter().map(String::as_str).collect();
    match next.build(|| new_id(&next.name, &taken)) {
        Some(loan) if current != Some(&loan) => {
            state.loans.remove(key);
            out = Some(Some(loan));
        }
        Some(_) => {
            state.loans.remove(key);
        }
        None => {
            Text::new(tr("The loan changes once its name, amount, interest rate and repayment are given."))
                .shade(Shade::Muted)
                .show(ui);
            state.loans.insert(key.to_owned(), next);
        }
    }
    let remove = flat::icon_button(effect_label(effect, tr("Remove the loan")), flat::REMOVE)
        .description(tr("The purchase then starts no loan. Undo puts it back."))
        .show(ui);
    if remove.clicks > 0 {
        state.loans.remove(key);
        if current.is_some() {
            out = Some(None);
        }
    }
    out
}

/// The pack facts of a property a purchase buys, from the pack's fields over `values`: the facts as they are to be,
/// when one changes.
fn pack_fields(
    ui: &mut Ui,
    (effect, key): (Option<&str>, &str),
    values: &Value,
    (anchors, currency): (&Anchors, &str),
    state: &mut EditorState,
) -> Option<Map<String, Value>> {
    let labelled = |label: String| effect_label(effect, &label);
    let fields = &anchors.property_fields;
    let edits = pack_form_labelled(ui, key, fields, values, &mut state.buffers, currency, &labelled);
    if edits.is_empty() {
        return None;
    }
    let mut pack = values.as_object().cloned().unwrap_or_default();
    for (name, value) in edits {
        if value.is_null() {
            pack.remove(&name);
        } else {
            pack.insert(name, value);
        }
    }
    Some(pack)
}

/// Whether a one-off amount is in today's money, which is advanced (#429 row 68, #432): in a fold keyed under `key`,
/// open when it is not the "yes" an amount starts with. The new setting when it changes.
fn real_field(ui: &mut Ui, effect: Option<&str>, key: &str, current: bool, buffers: &mut Buffers) -> Option<bool> {
    let mut changed = None;
    let mut body = |ui: &mut Ui, _: &mut Buffers| {
        let mut real = current;
        let out = Checkbox::new(Bind::bound(&mut real))
            .label(effect_label(effect, tr("In today's money")))
            .description(tr("Raised with prices to its date. Cleared: the amount is in the money of its date."))
            .show(ui);
        changed = out.events.committed().copied().filter(|on| *on != current);
        changed.map(|on| !on)
    };
    let questions = Questions { valued: !current, alerts: Vec::new(), body: &mut body };
    let title = effect_label(effect, tr("Advanced"));
    questions_fold(ui, &field_key(key, 12), &title, questions, buffers);
    changed
}

/// Whether `account` is one money in can go to: a cash or taxable account of the household.
fn takes_money_in(account: Option<&str>, anchors: &Anchors) -> bool {
    anchors
        .accounts
        .iter()
        .any(|(id, _, role)| Some(id.as_str()) == account && matches!(role, Role::Cash | Role::Taxable))
}

/// Sets `character` to what a one-off amount in is unless another is picked.
fn money_in_character(character: &mut String) {
    if let Some(first) = offered(false).first() {
        *character = first.code();
    }
}

/// The characters an effect in or out offers: those of yearly income for a yearly amount, those of an amount in for a
/// one-off amount.
fn offered(yearly: bool) -> &'static [IncomeCharacter] {
    if yearly { NewEffect::Income.characters() } else { NewEffect::MoneyIn.characters() }
}

/// The fields of the effect `effect` of an event, labelled after `effect_name` when the event has more than one: the
/// effect as it is to be when a field commits a change. An effect of a kind this screen can't change yet is shown in
/// words only, and says so.
fn effect_fields(
    ui: &mut Ui,
    effect: &EffectData,
    effect_name: Option<&str>,
    key: &str,
    anchors: &Anchors,
    currency: &str,
    state: &mut EditorState,
) -> Option<EffectData> {
    let mut next = effect.clone();
    let named = effect_name;
    match &mut next {
        EffectData::Flow { direction, annual_amount, growth, class, character, counterparty } => {
            let ways = vec![
                Entry::new(StreamDirection::Expense, tr("Spending each year")),
                Entry::new(StreamDirection::Income, tr("Income each year")),
            ];
            if let Some(way) = choice(ui, &effect_label(named, tr("Money in or out")), *direction, &ways) {
                *direction = way;
            }
            let amount_key = field_key(key, 1);
            let label = effect_label(named, tr("Amount each year"));
            let input = NumberInput::new(&label, &amount_key, Some(*annual_amount), Number::Money(currency))
                .range(Some(0.0), None)
                .help(tr("In plan-start money."))
                .required();
            if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input) {
                *annual_amount = amount;
            }
            if let Some(rise) = rise_field(ui, named, &field_key(key, 2), growth, state) {
                *growth = rise;
            }
            match direction {
                StreamDirection::Expense => {
                    if let Some(picked) = class_field(ui, named, *class) {
                        *class = picked;
                    }
                }
                StreamDirection::Income => {
                    if let Some(picked) = character_field(ui, named, character, offered(true)) {
                        *character = picked;
                    }
                }
            }
            if let Some(who) = counterparty_field(ui, named, counterparty.as_ref(), anchors) {
                *counterparty = who;
            }
        }
        EffectData::LumpSum { direction, amount, real, character, account, counterparty } => {
            let ways = vec![
                Entry::new(StreamDirection::Expense, tr("One payment out at its start")),
                Entry::new(StreamDirection::Income, tr("One amount in at its start")),
            ];
            // Money in needs a cash or taxable account to go to, which a payment out need not have: the switch is held
            // until one is chosen, and the money-in character starts at its default, not what the payment carried.
            let held = *direction == StreamDirection::Expense && state.incoming.contains(key);
            let shown = if held { StreamDirection::Income } else { *direction };
            if let Some(way) = choice(ui, &effect_label(named, tr("Money in or out")), shown, &ways)
                && way != shown
            {
                state.incoming.remove(key);
                if way == StreamDirection::Income && !takes_money_in(account.as_deref(), anchors) {
                    state.incoming.insert(key.to_owned());
                } else {
                    if way == StreamDirection::Income {
                        money_in_character(character);
                    }
                    *direction = way;
                }
            }
            let held = *direction == StreamDirection::Expense && state.incoming.contains(key);
            let amount_key = field_key(key, 1);
            let label = effect_label(named, tr("Amount"));
            let input = NumberInput::new(&label, &amount_key, Some(*amount), Number::Money(currency))
                .range(Some(0.0), None)
                .required();
            if let Some(Some(value)) = number_field(ui, &mut state.buffers, input) {
                *amount = value;
            }
            if let Some(on) = real_field(ui, named, key, *real, &mut state.buffers) {
                *real = on;
            }
            if held {
                Text::new(tr("Choose the account the money goes to: it becomes money in once one is chosen."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let incoming = *direction == StreamDirection::Income;
            if incoming && let Some(picked) = character_field(ui, named, character, offered(false)) {
                *character = picked;
            }
            if let Some(picked) = account_field(ui, named, incoming || held, account.as_deref(), anchors) {
                if held {
                    if takes_money_in(picked.as_deref(), anchors) {
                        state.incoming.remove(key);
                        *direction = StreamDirection::Income;
                        money_in_character(character);
                        *account = picked;
                    }
                } else {
                    *account = picked;
                }
            }
            if let Some(who) = counterparty_field(ui, named, counterparty.as_ref(), anchors) {
                *counterparty = who;
            }
        }
        EffectData::ScaleStream { stream, factor } => {
            let label = effect_label(named, tr("Stream"));
            if let Some(Some(picked)) = id_choice(ui, &label, tr("Choose a stream"), Some(stream), &anchors.streams) {
                *stream = picked;
            }
            shared_streams_note(ui, anchors);
            if let Some(value) = factor_field(ui, named, &field_key(key, 1), Some(*factor), state) {
                *factor = value;
            }
        }
        EffectData::ScaleContribution { account, factor } => {
            let label = effect_label(named, tr("Contributions to"));
            if let Some(Some(picked)) =
                account_choice(ui, &label, tr("Choose an account"), false, Some(account), anchors)
            {
                *account = picked;
            }
            if let Some(value) = factor_field(ui, named, &field_key(key, 1), Some(*factor), state) {
                *factor = value;
            }
        }
        EffectData::Overpay { liability, amount, from } => {
            let label = effect_label(named, tr("Debt"));
            if let Some(Some(picked)) = id_choice(ui, &label, tr("Choose a debt"), Some(liability), &anchors.debts) {
                *liability = picked;
            }
            if let Some(how) = overpayment_field(ui, named, &field_key(key, 1), *amount, currency, state) {
                *amount = how;
            }
            if let Some(picked) = account_field(ui, named, false, from.as_deref(), anchors) {
                *from = picked;
            }
        }
        EffectData::SellProperty { property, share, costs, proceeds_to } => {
            let label = effect_label(named, tr("Property"));
            if let Some(Some(picked)) =
                id_choice(ui, &label, tr("Choose a property"), Some(property), &anchors.properties)
            {
                *property = picked;
            }
            let share_key = field_key(key, 7);
            let share_label = effect_label(named, tr("Share sold"));
            let input = NumberInput::new(&share_label, &share_key, Some(*share), Number::Percent)
                .range(Some(0.0), Some(1.0))
                .required();
            if let Some(Some(value)) = number_field(ui, &mut state.buffers, input) {
                *share = value;
            }
            let costs_key = field_key(key, 8);
            if let Some(Some(value)) =
                money_field(ui, (named, tr("Selling costs")), &costs_key, Some(*costs), currency, state)
            {
                *costs = value;
            }
            let label = effect_label(named, tr("Proceeds go to"));
            let none = tr("Choose a cash or taxable account");
            if let Some(Some(picked)) = account_choice(ui, &label, none, true, Some(proceeds_to), anchors) {
                *proceeds_to = picked;
            }
        }
        EffectData::BuyProperty { property, price, costs, from, loan } => {
            let name_label = effect_label(named, tr("Property name"));
            if let Some(name) =
                required_text_field(ui, &name_label, &mut state.buffers, &field_key(key, 9), &property.name)
            {
                property.name = name;
            }
            if let Some(usage) = choice(ui, &effect_label(named, tr("Used as")), property.usage, &usage_entries()) {
                property.usage = usage;
            }
            let owners = owners_entries(&property.owners, anchors);
            if let Some(picked) = choice(ui, &effect_label(named, tr("Owned by")), property.owners.clone(), &owners) {
                property.owners = picked;
            }
            if let Some(rise) = rise_field(ui, named, &field_key(key, 2), &property.growth, state) {
                property.growth = rise;
            }
            if let Some(Some(value)) =
                money_field(ui, (named, tr("Price")), &field_key(key, 1), Some(*price), currency, state)
            {
                *price = value;
            }
            if let Some(Some(value)) =
                money_field(ui, (named, tr("Buying costs")), &field_key(key, 8), Some(*costs), currency, state)
            {
                *costs = value;
            }
            if let Some(picked) = account_field(ui, named, false, from.as_deref(), anchors) {
                *from = picked;
            }
            if let Some(pack) =
                pack_fields(ui, (named, &field_key(key, 10)), &property.pack, (anchors, currency), state)
            {
                property.pack = Value::Object(pack);
            }
            let name = property.name.clone();
            let loan_key = field_key(key, 11);
            if let Some(changed) =
                planned_loan(ui, named, &loan_key, (&name, loan.as_ref()), (anchors, currency), state)
            {
                *loan = changed;
            }
        }
    }
    (next != *effect).then_some(next)
}

/// The fields of an effect's draft, offering `kinds`, labelled after its name when it has one and keyed under its key:
/// the draft as it is to be, when one changes, and the id of its first field, what it does, for the focus to go to when
/// the form opens.
fn effect_draft_fields(
    ui: &mut Ui,
    draft: &EffectDraft,
    kinds: &[NewEffect],
    (named, key): (Option<&str>, &str),
    anchors: &Anchors,
    currency: &str,
    state: &mut EditorState,
) -> (Option<EffectDraft>, Option<Id>) {
    let entries: Vec<Entry<NewEffect>> = kinds.iter().map(|e| Entry::new(*e, new_effect_name(*e))).collect();
    let (picked, first) = choice_at(ui, &effect_label(named, tr("What it does")), draft.kind, &entries);
    let mut next = match picked {
        Some(kind) => draft.with_kind(kind),
        None => draft.clone(),
    };
    match next.kind {
        NewEffect::Nothing => return ((next != *draft).then_some(next), first),
        NewEffect::Spending | NewEffect::Income | NewEffect::PaymentOut | NewEffect::MoneyIn => {}
        NewEffect::ScaleStream
        | NewEffect::ScaleContribution
        | NewEffect::Overpay
        | NewEffect::SellProperty
        | NewEffect::BuyProperty => {
            other_draft_fields(ui, &mut next, (named, key), (anchors, currency), state);
            return ((next != *draft).then_some(next), first);
        }
    }
    let amount_key = field_key(key, 1);
    let label = effect_label(named, if next.kind.yearly() { tr("Amount each year") } else { tr("Amount") });
    let mut input = NumberInput::new(&label, &amount_key, next.amount, Number::Money(currency)).range(Some(0.0), None);
    if next.kind.yearly() {
        input = input.help(tr("In plan-start money."));
    }
    if let Some(amount) = number_field(ui, &mut state.buffers, input) {
        next.amount = amount;
    }
    if next.kind.yearly() {
        // The draft holds a fixed rate picked but not typed, so that it is refused until the rate is typed.
        let rise_key = field_key(key, 2);
        if next.rate_pending {
            state.fixed.insert(rise_key.clone());
        }
        if let Some(rise) = rise_field(ui, named, &rise_key, &next.growth, state) {
            next.growth = rise;
        }
        next.rate_pending = state.fixed.contains(&rise_key);
    }
    if next.kind == NewEffect::Spending
        && let Some(class) = class_field(ui, named, next.class)
    {
        next.class = class;
    }
    if matches!(next.kind, NewEffect::PaymentOut | NewEffect::MoneyIn)
        && let Some(on) = real_field(ui, named, key, next.real, &mut state.buffers)
    {
        next.real = on;
    }
    if !next.kind.characters().is_empty()
        && let Some(code) = character_field(ui, named, &next.character.code(), next.kind.characters())
        && let Some(character) = IncomeCharacter::KNOWN.into_iter().find(|c| c.code() == code)
    {
        next.character = character;
    }
    if matches!(next.kind, NewEffect::PaymentOut | NewEffect::MoneyIn)
        && let Some(account) =
            account_field(ui, named, next.kind == NewEffect::MoneyIn, next.account.as_deref(), anchors)
    {
        next.account = account;
    }
    if let Some(who) = counterparty_field(ui, named, next.counterparty.as_ref(), anchors) {
        next.counterparty = who;
    }
    ((next != *draft).then_some(next), first)
}

/// The fields of a draft of a scaling, an overpayment, a sale or a purchase, changing `next` as they commit.
fn other_draft_fields(
    ui: &mut Ui,
    next: &mut EffectDraft,
    (named, key): (Option<&str>, &str),
    (anchors, currency): (&Anchors, &str),
    state: &mut EditorState,
) {
    match next.kind {
        NewEffect::ScaleStream => {
            let label = effect_label(named, tr("Stream"));
            if let Some(picked) = id_choice(ui, &label, tr("Choose a stream"), next.stream.as_deref(), &anchors.streams)
            {
                next.stream = picked;
            }
            shared_streams_note(ui, anchors);
            if let Some(value) = factor_field(ui, named, &field_key(key, 6), next.factor, state) {
                next.factor = Some(value);
            }
        }
        NewEffect::ScaleContribution => {
            let label = effect_label(named, tr("Contributions to"));
            if let Some(picked) =
                account_choice(ui, &label, tr("Choose an account"), false, next.account.as_deref(), anchors)
            {
                next.account = picked;
            }
            if let Some(value) = factor_field(ui, named, &field_key(key, 6), next.factor, state) {
                next.factor = Some(value);
            }
        }
        NewEffect::Overpay => {
            let label = effect_label(named, tr("Debt"));
            if let Some(picked) = id_choice(ui, &label, tr("Choose a debt"), next.liability.as_deref(), &anchors.debts)
            {
                next.liability = picked;
            }
            let entries =
                vec![Entry::new(true, tr("All of it: clears the debt")), Entry::new(false, tr("A fixed amount"))];
            if let Some(all) = choice(ui, &effect_label(named, tr("How much")), next.clear_in_full, &entries) {
                next.clear_in_full = all;
            }
            if !next.clear_in_full
                && let Some(amount) =
                    money_field(ui, (named, tr("Amount paid off")), &field_key(key, 1), next.amount, currency, state)
            {
                next.amount = amount;
            }
            if let Some(picked) = account_field(ui, named, false, next.account.as_deref(), anchors) {
                next.account = picked;
            }
        }
        NewEffect::SellProperty => {
            let label = effect_label(named, tr("Property"));
            if let Some(picked) =
                id_choice(ui, &label, tr("Choose a property"), next.property.as_deref(), &anchors.properties)
            {
                next.property = picked;
            }
            let share_key = field_key(key, 7);
            let share_label = effect_label(named, tr("Share sold"));
            let input =
                NumberInput::new(&share_label, &share_key, next.share, Number::Percent).range(Some(0.0), Some(1.0));
            if let Some(share) = number_field(ui, &mut state.buffers, input) {
                next.share = share;
            }
            if let Some(costs) =
                money_field(ui, (named, tr("Selling costs")), &field_key(key, 8), next.costs, currency, state)
            {
                next.costs = costs;
            }
            let label = effect_label(named, tr("Proceeds go to"));
            let none = tr("Choose a cash or taxable account");
            if let Some(picked) = account_choice(ui, &label, none, true, next.account.as_deref(), anchors) {
                next.account = picked;
            }
        }
        NewEffect::BuyProperty => {
            let name_label = effect_label(named, tr("Property name"));
            let (name, _) = text_field_at(ui, &name_label, &mut state.buffers, &field_key(key, 9), &next.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(usage) = choice(ui, &effect_label(named, tr("Used as")), next.usage, &usage_entries()) {
                next.usage = usage;
            }
            // `None` is every person in equal shares: with one person, that person, so the choice shows them.
            let owners: Vec<Entry<Option<String>>> = match anchors.people.as_slice() {
                [(_, name)] => vec![Entry::new(None, name.clone())],
                people => {
                    let mut owners: Vec<Entry<Option<String>>> =
                        people.iter().map(|(id, name)| Entry::new(Some(id.clone()), name.clone())).collect();
                    owners.push(Entry::new(None, tr("Everyone, in equal shares")));
                    owners
                }
            };
            if let Some(owner) = choice(ui, &effect_label(named, tr("Owned by")), next.owner.clone(), &owners) {
                next.owner = owner;
            }
            // As for a yearly amount: a fixed rate picked but not typed is held in the draft, refused until it is typed.
            let rise_key = field_key(key, 2);
            if next.rate_pending {
                state.fixed.insert(rise_key.clone());
            }
            if let Some(rise) = rise_field(ui, named, &rise_key, &next.growth, state) {
                next.growth = rise;
            }
            next.rate_pending = state.fixed.contains(&rise_key);
            if let Some(price) = money_field(ui, (named, tr("Price")), &field_key(key, 1), next.amount, currency, state)
            {
                next.amount = price;
            }
            if let Some(costs) =
                money_field(ui, (named, tr("Buying costs")), &field_key(key, 8), next.costs, currency, state)
            {
                next.costs = costs;
            }
            if let Some(picked) = account_field(ui, named, false, next.account.as_deref(), anchors) {
                next.account = picked;
            }
            let mut values = pack_defaults(&anchors.property_fields);
            values.extend(next.pack.clone());
            if let Some(pack) =
                pack_fields(ui, (named, &field_key(key, 10)), &Value::Object(values), (anchors, currency), state)
            {
                next.pack = pack;
            }
            let mut with_loan = next.loan.is_some();
            let out = Checkbox::new(Bind::bound(&mut with_loan))
                .label(effect_label(named, tr("With a loan")))
                .description(tr("A loan that starts with the purchase."))
                .show(ui);
            if let Some(on) = out.events.committed() {
                next.loan = on.then(|| {
                    let property = if next.name.trim().is_empty() { tr("the property") } else { next.name.trim() };
                    LoanDraft::new(trf("Loan for {property}", &[("property", property)]))
                });
            }
            if let Some(loan) = next.loan.clone()
                && let Some(changed) = loan_fields(ui, named, &field_key(key, 11), &loan, currency, state)
            {
                next.loan = Some(changed);
            }
        }
        NewEffect::Nothing | NewEffect::Spending | NewEffect::Income | NewEffect::PaymentOut | NewEffect::MoneyIn => {}
    }
}

/// What the fields of an event drew: what the user asked, and the controls the focus can go back to.
#[derive(Default)]
pub struct EventOut {
    /// What the user asked.
    pub intents: Vec<EventsIntent>,
    /// The "Add an effect" button.
    pub add_effect: Option<Id>,
    /// The first field of the new effect's form.
    pub effect_first: Option<Id>,
    /// Each effect's buttons, by its place: move earlier, move later, remove.
    pub effect_buttons: Vec<[Option<Id>; 3]>,
}

/// The fields of the event `event`, its own or shared: its name, group, whom it is about, its start and end, each of
/// its effects with every field this screen can change, buttons to move and remove each, the form for a new effect
/// (`new_effect`, when open) or the button that opens it, and its note. A field that commits a change asks for the
/// whole event as it is to be. A form other screens can show over their own [`EventsModel`].
/// The outline level of the shown event's form, the screen's section for it; its sub-headings sit below it.
const EVENT_FORM_LEVEL: usize = 2;

pub fn event_fields(
    ui: &mut Ui,
    event: &EventData,
    new_effect: Option<&EffectDraft>,
    prefix: &str,
    anchors: &Anchors,
    currency: &str,
    state: &mut EditorState,
) -> EventOut {
    let mut out = EventOut::default();
    let mut next = event.clone();
    let anchors = &Anchors { own: Some(event.id.clone()), ..anchors.clone() };
    if let Some(name) = required_text_field(ui, tr("Name"), &mut state.buffers, &field_key(prefix, 1), &event.name) {
        next.name = name;
    }
    if let Some(category) = choice(ui, tr("Group"), event.category, &category_entries()) {
        next.category = category;
    }
    if let Some(about) = choice(ui, tr("About"), event.about.clone(), &about_entries(anchors)) {
        next.about = about;
    }
    if let Some(start) = point_field(ui, tr("Starts"), &field_key(prefix, 2), Some(&event.start), anchors, state) {
        next.start = start;
    }
    if let Some(end) = end_field(ui, tr("Ends"), &field_key(prefix, 3), event.end.as_ref(), true, anchors, state) {
        next.end = end;
    }
    outline::subheading_at(ui, tr("What it does"), EVENT_FORM_LEVEL + 1);
    if event.effects.is_empty() {
        Text::new(tr("Nothing: it is a date that other things can be anchored to.")).show(ui);
    }
    let count = event.effects.len();
    let many = count > 1;
    if many {
        Text::new(tr(
            "Effects of the same month take place in this order: a sale before a purchase pays for it, for one.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    }
    for (i, effect) in event.effects.iter().enumerate() {
        let n = (i + 1).to_string();
        let name = trf("Effect {n}", &[("n", &n)]);
        let words = effect_words(effect, anchors, currency);
        let heading = if many { trf("{effect}: {words}", &[("effect", &name), ("words", &words)]) } else { words };
        outline::subheading_at(ui, heading, EVENT_FORM_LEVEL + 2);
        // Keyed apart from the event's own fields, below 10, and the override's, at 90.
        let key = field_key(prefix, 10 + u8::try_from(i).unwrap_or(u8::MAX).min(79));
        if let Some(changed) = effect_fields(ui, effect, many.then_some(name.as_str()), &key, anchors, currency, state)
            && let Some(slot) = next.effects.get_mut(i)
        {
            *slot = changed;
        }
        let mut ids = [None, None, None];
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            if i > 0 {
                let earlier = flat::icon_button(trf("Move effect {n} earlier", &[("n", &n)]), flat::EARLIER)
                    .description(tr("Puts it before the effect above it."))
                    .show(ui);
                ids[0] = Some(earlier.response.id);
                if earlier.clicks > 0 {
                    out.intents.push(EventsIntent::MoveEffect { index: i, earlier: true });
                }
            }
            if i + 1 < count {
                let later = flat::icon_button(trf("Move effect {n} later", &[("n", &n)]), flat::LATER)
                    .description(tr("Puts it after the effect below it."))
                    .show(ui);
                ids[1] = Some(later.response.id);
                if later.clicks > 0 {
                    out.intents.push(EventsIntent::MoveEffect { index: i, earlier: false });
                }
            }
            let remove = flat::icon_button(trf("Remove effect {n}…", &[("n", &n)]), flat::REMOVE)
                .description(tr("Says what removing it would change, and asks before anything is removed."))
                .show(ui);
            ids[2] = Some(remove.response.id);
            if remove.clicks > 0 {
                out.intents.push(EventsIntent::AskRemoveEffect(i));
            }
        });
        out.effect_buttons.push(ids);
    }
    match new_effect {
        Some(draft) => {
            let heading = tr("New effect");
            outline::subheading_at(ui, heading, EVENT_FORM_LEVEL + 2);
            let kinds: Vec<NewEffect> = NewEffect::ALL.into_iter().filter(|k| *k != NewEffect::Nothing).collect();
            let key = format!("{prefix}+");
            let (changed, first) =
                effect_draft_fields(ui, draft, &kinds, (Some(heading), &key), anchors, currency, state);
            out.effect_first = first;
            if let Some(changed) = changed {
                out.intents.push(EventsIntent::EditEffect(Box::new(changed)));
            }
            if draft.kind.yearly() && event.end.is_none() {
                Text::new(tr("An amount each year needs an end: choose when the event ends first."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the effect"), flat::CONFIRM).show(ui).clicks > 0 {
                    out.intents.push(EventsIntent::AddEffect);
                }
                if flat::icon_button(tr("Cancel the new effect"), flat::CLOSE).show(ui).clicks > 0 {
                    out.intents.push(EventsIntent::CloseAddEffect);
                }
            });
        }
        None => {
            let add = flat::icon_button(tr("Add an effect"), flat::ADD)
                .description(tr(
                    "Opens a form for another thing the event does: an amount each year or once, a scaling, an overpayment, a sale or a purchase.",
                ))
                .show(ui);
            out.add_effect = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(EventsIntent::OpenAddEffect);
            }
        }
    }
    if let Some(note) = text_field(ui, tr("Note"), &mut state.buffers, &field_key(prefix, 4), &event.note) {
        next.note = note;
    }
    if next != *event {
        out.intents.push(EventsIntent::Update(next));
    }
    out
}

/// The fields of a new event's draft: the draft as it is to be, when one changes, and the id of its first field, the
/// name, for the focus to go to when the form opens (C9).
pub fn draft_fields(
    ui: &mut Ui,
    draft: &EventDraft,
    prefix: &str,
    anchors: &Anchors,
    currency: &str,
    state: &mut EditorState,
) -> (Option<EventDraft>, Option<Id>) {
    let mut next = draft.clone();
    // Named apart from the fields of an event shown beside the form (rule 21).
    let new = tr("New event");
    let label = |field: &str| effect_label(Some(new), field);
    let (name, first) = text_field_at(ui, &label(tr("Name")), &mut state.buffers, &field_key(prefix, 1), &draft.name);
    if let Some(name) = name {
        next.name = name;
    }
    if let Some(category) = choice(ui, &label(tr("Group")), draft.category, &category_entries()) {
        next.category = category;
    }
    if let Some(about) = choice(ui, &label(tr("About")), draft.about.clone(), &about_entries(anchors)) {
        next.about = about;
    }
    if let Some(start) =
        point_field(ui, &label(tr("Starts")), &field_key(prefix, 2), Some(&draft.start), anchors, state)
    {
        next.start = start;
    }
    if let Some(end) =
        end_field(ui, &label(tr("Ends")), &field_key(prefix, 3), draft.end.as_ref(), true, anchors, state)
    {
        next.end = end;
    }
    let key = field_key(prefix, 5);
    let (effect, _) =
        effect_draft_fields(ui, &draft.effect_draft(), &NewEffect::ALL, (Some(new), &key), anchors, currency, state);
    if let Some(effect) = effect {
        next = next.with_effect(effect);
    }
    if next.effect != NewEffect::Nothing {
        Text::new(tr("More effects can be added once the event is.")).shade(Shade::Muted).show(ui);
    }
    if let Some(note) = text_field(ui, &label(tr("Note")), &mut state.buffers, &field_key(prefix, 6), &draft.note) {
        next.note = note;
    }
    ((next != *draft).then_some(next), first)
}

/// A shared event as the current scenario has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InScenario {
    /// Whether it happens there.
    pub enabled: bool,
    /// Whether the scenario has made it its own: it holds a copy with the same id, so the shared event can't be
    /// switched on there again.
    pub detached: bool,
}

/// Whether the scenario holds its own copy of the shared event `id`, made by "Make this scenario's own".
pub fn detached(rows: &[EventRow], id: &str) -> bool {
    rows.iter().any(|r| r.scope == EventScope::Scenario && r.event.id == id)
}

/// The scenario's override of a shared event (§5.9): whether it happens, its start, its end and its amounts in this
/// scenario. The whole override as it is to be, when a field commits a change.
pub fn override_fields(
    ui: &mut Ui,
    shared: &EventData,
    over: &EventOverrideData,
    there: InScenario,
    prefix: &str,
    anchors: &Anchors,
    state: &mut EditorState,
) -> Option<EventOverrideData> {
    let mut next = over.clone();
    let anchors = &Anchors { own: Some(shared.id.clone()), ..anchors.clone() };
    let mut on = there.enabled;
    let out = Checkbox::new(Bind::bound(&mut on))
        .label(tr("Happens in this scenario"))
        .enabled(!there.detached)
        .description(if there.detached {
            tr("This scenario has its own copy of the event, so the shared one stays off here.")
        } else {
            tr("Clear it to switch the shared event off in this scenario.")
        })
        .show(ui);
    if let Some(on) = out.events.committed() {
        next.enabled = if *on { None } else { Some(false) };
    }
    let start = over.start.as_ref().unwrap_or(&shared.start);
    if let Some(start) =
        point_field(ui, tr("Starts in this scenario"), &field_key(prefix, 1), Some(start), anchors, state)
    {
        next.start = Some(start);
    }
    let end = over.end.as_ref().or(shared.end.as_ref());
    if let Some(Some(end)) =
        end_field(ui, tr("Ends in this scenario"), &field_key(prefix, 2), end, false, anchors, state)
    {
        next.end = Some(end);
    }
    let scale_key = field_key(prefix, 3);
    let input = NumberInput::new(tr("Amounts in this scenario"), &scale_key, over.scale, Number::Percent)
        .range(Some(0.0), Some(1.0))
        .help(tr("A share of the shared amounts. Empty: the shared amounts."));
    if let Some(scale) = number_field(ui, &mut state.buffers, input) {
        next.scale = scale;
    }
    (next != *over).then_some(next)
}

/// The event editor: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct EventsScreen {
    /// The view model.
    pub model: EventsModel,
    state: EditorState,
    /// The add form open now, whose add button the focus goes back to when it closes.
    adding: Option<EventScope>,
    /// Where the focus goes back to once the next pass has drawn.
    focus_back: Option<Back>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
}

/// The control the focus goes back to when a question or a form closes (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the event shown, or the first add button when no event is left to show.
    Remove,
    /// The add button of a form.
    Add(EventScope),
    /// The first field of the new event form, just opened: the add button that opened it is no longer drawn.
    Form,
    /// The "Add an effect" button of the event shown.
    AddEffect,
    /// The first field of the new effect form, just opened.
    EffectForm,
    /// The remove button of an effect, by its place, or "Add an effect" when it is gone.
    RemoveEffect(usize),
    /// The move button of an effect just moved, by its new place: the same way when it can go further, else the other.
    Moved(usize, bool),
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<EventsIntent>,
    add_shared: Option<Id>,
    add_own: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the new event form.
    first_field: Option<Id>,
    /// The first control of the screen: the first event of the list.
    first: Option<Id>,
    /// What the event's fields drew.
    event: EventOut,
}

/// The key prefix of the new event form's fields.
const NEW: &str = "+";

/// The key prefix of the fields of the event `key` names; its new effect's fields are under it and "+".
fn event_prefix(key: &EventKey) -> String {
    match key.scope {
        EventScope::Household => format!("#{}", key.id),
        EventScope::Scenario => format!("&{}", key.id),
    }
}

/// What a row of the list says of an event: shared or the scenario's own, and changed or switched off there.
fn status(row: &EventRow) -> &'static str {
    match (row.scope, row.enabled, row.overridden) {
        (EventScope::Scenario, _, _) => tr("this scenario's own"),
        (EventScope::Household, false, _) => tr("shared, switched off in this scenario"),
        (EventScope::Household, true, true) => tr("shared, changed in this scenario"),
        (EventScope::Household, true, false) => tr("shared"),
    }
}

impl EventsScreen {
    /// Shows the event editor over the shell's household and carries out what the user asked in it.
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: it opens as this screen's own button opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Event) {
            drawn.intents.push(EventsIntent::OpenAdd(EventScope::Household));
        }
        // With no event listed, the first control is an add button, or the new event form's first field.
        self.first = drawn.first.or(drawn.add_shared).or(drawn.first_field);
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to an add button when the event it was on is gone. A form opened last pass: the focus goes to its
        // first field, since the add buttons are no longer drawn (C9). A measuring run leaves it for the real run, which
        // makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_shared),
            Back::Add(EventScope::Household) => drawn.add_shared,
            Back::Add(EventScope::Scenario) => drawn.add_own,
            Back::Form => drawn.first_field,
            Back::AddEffect => drawn.event.add_effect,
            Back::EffectForm => drawn.event.effect_first,
            Back::RemoveEffect(i) => drawn.event.effect_buttons.get(i).and_then(|b| b[2]).or(drawn.event.add_effect),
            Back::Moved(i, earlier) => drawn.event.effect_buttons.get(i).and_then(|b| {
                let (same, other) = if earlier { (b[0], b[1]) } else { (b[1], b[0]) };
                same.or(other).or(b[2])
            }),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let mut opens_form = false;
        for intent in &drawn.intents {
            if let EventsIntent::OpenAdd(scope) = intent {
                self.adding = Some(*scope);
                opens_form = true;
            }
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, EventsIntent::CancelRemove | EventsIntent::ConfirmRemove));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, EventsIntent::CloseAdd | EventsIntent::Add));
        let opens_effect = drawn.intents.iter().any(|i| matches!(i, EventsIntent::OpenAddEffect));
        let closes_effect =
            drawn.intents.iter().any(|i| matches!(i, EventsIntent::CloseAddEffect | EventsIntent::AddEffect));
        let mut effect_back = None;
        for intent in &drawn.intents {
            match intent {
                EventsIntent::CancelRemoveEffect => {
                    effect_back = self.model.effect_removal().map(|r| Back::RemoveEffect(r.index));
                }
                EventsIntent::ConfirmRemoveEffect => effect_back = Some(Back::AddEffect),
                EventsIntent::MoveEffect { index, earlier } => {
                    let to = if *earlier { index.saturating_sub(1) } else { index + 1 };
                    effect_back = Some(Back::Moved(to, *earlier));
                }
                _ => {}
            }
        }
        // A form that opens or closes drops what was typed into it before, which its new draft doesn't hold.
        let shown_prefix = self.model.selected_row().map(|row| event_prefix(&EventKey::of(row)));
        for intent in &drawn.intents {
            match intent {
                EventsIntent::OpenAdd(_) | EventsIntent::CloseAdd => self.state.forget(NEW),
                EventsIntent::OpenAddEffect | EventsIntent::CloseAddEffect => {
                    if let Some(prefix) = &shown_prefix {
                        self.state.forget(&format!("{prefix}+"));
                    }
                }
                _ => {}
            }
        }
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if effect_back.is_some() {
            self.focus_back = effect_back;
        }
        if opens_effect && self.model.new_effect().is_some() {
            self.focus_back = Some(Back::EffectForm);
        }
        if closes_effect && self.model.new_effect().is_none() {
            self.focus_back = Some(Back::AddEffect);
        }
        if closes_dialog {
            self.focus_back = Some(Back::Remove);
        }
        if opens_form && self.model.new_event().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form
            && self.model.new_event().is_none()
            && let Some(adding) = self.adding.take()
        {
            self.focus_back = Some(Back::Add(adding));
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(reading) = self.model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let anchors = Anchors::of(&self.model);
        self.list(ui, &anchors, out);
        if let Some(draft) = self.model.new_event().cloned() {
            self.add_form(ui, &draft, &anchors, out);
        }
        self.detail(ui, &anchors, out);
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the event")) {
                Some(true) => out.intents.push(EventsIntent::ConfirmRemove),
                Some(false) => out.intents.push(EventsIntent::CancelRemove),
                None => {}
            }
        }
        if let Some(removal) = self.model.effect_removal().cloned() {
            let words = effect_words(&removal.effect, &anchors, self.model.currency());
            let n = (removal.index + 1).to_string();
            let question = PendingRemoval {
                op: retirecraft_ops::events::UPDATE_EVENT,
                id: removal.key.id.clone(),
                name: trf(
                    "effect {n} of {event} ({effect})",
                    &[("n", &n), ("event", &removal.event), ("effect", &words)],
                ),
                changes: removal.changes.clone(),
                warnings: Vec::new(),
                serial: removal.serial,
            };
            match removal_question(ui, &question, tr("Remove the effect")) {
                Some(true) => out.intents.push(EventsIntent::ConfirmRemoveEffect),
                Some(false) => out.intents.push(EventsIntent::CancelRemoveEffect),
                None => {}
            }
        }
    }

    fn list(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let model = &self.model;
        let scenario = model.scenario_name();
        outline::heading(ui, trf("Events in {scenario}", &[("scenario", &scenario)]));
        Text::new(tr(
            "A shared event is a fact every scenario holds: a change to it reaches them all. A scenario can switch it off, move it or scale its amounts in its own override, or make it its own copy. A scenario's own event is in that scenario alone.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if model.rows().is_empty() {
            Text::new(tr("No events yet.")).shade(Shade::Muted).show(ui);
        }
        for row in model.rows() {
            let label = trf(
                "{name}: {status}, from {start}",
                &[
                    ("name", &row.event.name),
                    ("status", status(row)),
                    ("start", &boundary_words(&row.event.start, &anchors.names)),
                ],
            );
            let key = EventKey::of(row);
            let on = model.selected() == Some(&key);
            let shown = flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this event's dates and effects, and lets you change them."))
                    .show(ui)
            });
            out.first = out.first.or(Some(shown.edit.response.id));
            if shown.clicks > 0 {
                out.intents.push(EventsIntent::Select(key));
            }
        }
        if model.new_event().is_none() {
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                let add = flat::icon_button(tr("Add a shared event"), flat::ADD)
                    .description(tr("Adds an event every scenario shares."))
                    .show(ui);
                out.add_shared = Some(add.response.id);
                if add.clicks > 0 {
                    out.intents.push(EventsIntent::OpenAdd(EventScope::Household));
                }
                if model.scenario().is_some() {
                    let own = flat::icon_button(
                        trf("Add an event to {scenario} only", &[("scenario", &scenario)]),
                        flat::ADD,
                    )
                    .description(tr("Adds an event that only this scenario has."))
                    .show(ui);
                    out.add_own = Some(own.response.id);
                    if own.clicks > 0 {
                        out.intents.push(EventsIntent::OpenAdd(EventScope::Scenario));
                    }
                }
            });
        }
    }

    fn add_form(&mut self, ui: &mut Ui, draft: &EventDraft, anchors: &Anchors, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let shared = self.model.reading().filter(|_| draft.scope == EventScope::Household);
        let anchors = &match shared {
            Some(reading) => anchors.for_shared(&reading.household, None),
            None => anchors.clone(),
        };
        let heading = match draft.scope {
            EventScope::Household => tr("New shared event").to_owned(),
            EventScope::Scenario => trf("New event for {scenario} only", &[("scenario", &self.model.scenario_name())]),
        };
        let state = &mut self.state;
        let (intents, first) = form(ui, 3, &heading, |ui| {
            let mut intents = Vec::new();
            let (next, first) = draft_fields(ui, draft, NEW, anchors, &currency, state);
            if let Some(next) = next {
                intents.push(EventsIntent::EditNew(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the event"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(EventsIntent::Add);
                }
                if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(EventsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn detail(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let (Some(row), Some(event)) = (self.model.selected_row().cloned(), self.model.editable().cloned()) else {
            return;
        };
        let currency = self.model.currency().to_owned();
        let scenario = self.model.scenario_name();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        let shared = row.scope == EventScope::Household;
        // A shared event follows shared events only; its change in this scenario, like a scenario's own event, follows
        // the events on in the scenario (#337).
        let in_scenario = anchors;
        let anchors = &match self.model.reading().filter(|_| shared) {
            Some(reading) => anchors.for_shared(&reading.household, Some(&event.id)),
            None => anchors.clone(),
        };
        // Keyed apart from a scenario's own copy of the same id, so the two never share what is typed.
        let prefix = event_prefix(&EventKey::of(&row));
        let heading = if shared {
            trf("{name}, shared by every scenario", &[("name", &event.name)])
        } else {
            trf("{name}, {scenario}'s own", &[("name", &event.name), ("scenario", &scenario)])
        };
        if shared {
            Text::new(tr(
                "Changes here reach every scenario. To change it in this scenario only, use the section below.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        if shared && row.enabled {
            // Dated, in this scenario, from an event it switches off, the event can't be dated here (#357).
            let over = row.over.as_ref();
            let start = over.and_then(|o| o.start.as_ref()).unwrap_or(&event.start);
            let until = match over.and_then(|o| o.end.as_ref()).or(event.end.as_ref()) {
                Some(EventEndData::Until(point)) => Some(point),
                _ => None,
            };
            let off = [Some(start), until].into_iter().flatten().find_map(|point| match point {
                Boundary::Event { id, .. } if !in_scenario.events.iter().any(|(on, _)| on == id) => Some(id),
                _ => None,
            });
            if let Some(id) = off {
                let name = named(&in_scenario.shared_events, id);
                let says = trf(
                    "{event} is switched off in {scenario}, so this event can't be dated there.",
                    &[("event", &name), ("scenario", &scenario)],
                );
                Notice::new(Tone::Warn, says).announce(Politeness::Polite).show(ui);
            }
        }
        let state = &mut self.state;
        let new_effect = self.model.new_effect().cloned();
        let mut drawn = form(ui, EVENT_FORM_LEVEL, &heading, |ui| {
            event_fields(ui, &event, new_effect.as_ref(), &prefix, anchors, &currency, state)
        });
        out.intents.append(&mut drawn.intents);
        out.event = drawn;
        if let Some(EffectData::BuyProperty { property, .. }) =
            event.effects.iter().find(|e| matches!(e, EffectData::BuyProperty { .. }))
        {
            Text::new(trf(
                "{property} is owned by {owners}.",
                &[("property", &property.name), ("owners", &owners_text(&property.owners, &people))],
            ))
            .show(ui);
        }
        if shared {
            self.override_section(ui, &row, &event, in_scenario, &prefix, out);
        }
        let remove = flat::icon_button(tr("Remove the event…"), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(EventsIntent::AskRemove);
        }
    }

    fn override_section(
        &mut self,
        ui: &mut Ui,
        row: &EventRow,
        shared: &EventData,
        anchors: &Anchors,
        prefix: &str,
        out: &mut Drawn,
    ) {
        if self.model.scenario().is_none() {
            Text::new(tr("The household has no scenario, so the event can't be changed in one.")).show(ui);
            return;
        }
        let over = row.over.clone().unwrap_or_default();
        let scenario = self.model.scenario_name();
        let heading = trf("{name} in {scenario} only", &[("name", &shared.name), ("scenario", &scenario)]);
        let state = &mut self.state;
        // Keyed apart from the event's own fields, which use numbers below 90.
        let key = field_key(prefix, 90);
        let there = InScenario { enabled: row.enabled, detached: detached(self.model.rows(), &shared.id) };
        let changed = form(ui, 3, &heading, |ui| override_fields(ui, shared, &over, there, &key, anchors, state));
        if let Some(next) = changed {
            out.intents.push(EventsIntent::SetOverride(next));
        }
        let state_text = match (row.enabled, row.overridden) {
            (false, _) => tr("It is switched off in this scenario."),
            (true, true) => tr("This scenario changes it."),
            (true, false) => tr("This scenario has it as shared."),
        };
        Text::new(state_text).show(ui);
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            let reset = flat::icon_button(tr("Reset"), flat::RESET)
                .description(if there.detached {
                    tr("This scenario has its own copy of the event: remove that copy to have the shared event again.")
                } else {
                    tr("Drops this scenario's changes, so it has the shared event again.")
                })
                .enabled(row.overridden && !there.detached)
                .show(ui);
            if reset.clicks > 0 {
                out.intents.push(EventsIntent::ClearOverride);
            }
            let detach = flat::icon_button(tr("Make this scenario's own"), flat::COPY)
                .description(tr(
                    "Copies the event, with this scenario's changes, into this scenario alone. Later changes to the shared event don't reach the copy.",
                ))
                .enabled(row.enabled)
                .show(ui);
            if detach.clicks > 0 {
                out.intents.push(EventsIntent::Detach);
            }
        });
        if !row.enabled {
            Text::new(tr("A shared event switched off here can't be made this scenario's own: switch it on first."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
}
