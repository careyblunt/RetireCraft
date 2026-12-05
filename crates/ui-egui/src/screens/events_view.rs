//! The event editor's view (docs/07 §5.9, §11.2 "Timeline", §11.7 C1, C5, C7, C9): the events of the current scenario,
//! the form for a new one, the editor of the event shown with its dates, anchors and effects, and for a shared event the
//! scenario's override, "Reset" and "Make this scenario's own". It reads the [`EventsModel`] and turns what the user
//! does into [`EventsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! **Points held until complete.** A point in the plan (a start, an end) is chosen in two steps: what it follows, then
//! what that needs (a person, a month, an age). A choice that needs a value is held, beside a line that says so, until
//! the value is given: no person, month or age is made up ([`PointDraft`]).

use super::common::{Names, boundary_words, owners_text, people_names};
use super::data::{
    Boundary, EffectData, EventCategory, EventData, EventEdge, EventEndData, EventOverrideData, EventRow, EventScope,
    HouseholdData, IncomeCharacter, MilestoneData, OverpaymentData, Role, Who,
};
use super::events::{EventDraft, EventKey, EventsIntent, EventsModel, NewEffect, category_name, new_effect_name};
use super::fields::{
    Buffers, Number, NumberInput, choice, field_key, form, month_field, number_field, reading_notices,
    removal_question, required_text_field, text_field, text_field_at,
};
use super::income::character_words;
use crate::format::{label_text, money, rate_trimmed};
use crate::i18n::{tr, trf};
use crate::pass;
use crate::shell::ShellModel;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, ToggleButton};
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;
use std::collections::BTreeMap;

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
    /// The events.
    pub events: Vec<(String, String)>,
    /// The events known to have no end, so that nothing can be dated from their end.
    pub open_events: Vec<String>,
    /// The accounts, with their roles.
    pub accounts: Vec<(String, String, Role)>,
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
        }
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
        let mut events: BTreeMap<String, String> = BTreeMap::new();
        for event in model.shared() {
            events.insert(event.id.clone(), event.name.clone());
        }
        for row in model.rows() {
            events.insert(row.event.id.clone(), row.event.name.clone());
        }
        anchors.events = events.into_iter().collect();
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
            open_events: Vec::new(),
            accounts: h.accounts.iter().map(|a| (a.id.clone(), a.name.clone(), a.role())).collect(),
            names,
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
    seen: u64,
}

impl EditorState {
    /// Clears what is typed and held when the model's revision moved on.
    pub fn sync(&mut self, revision: u64) {
        self.buffers.sync(revision);
        if revision != self.seen {
            self.points.clear();
            self.ends.clear();
            self.seen = revision;
        }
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
            let events = optional(tr("Choose an event"), anchors.events.iter().cloned());
            if let Some(event) = choice(ui, &sub(tr("event")), next.event.clone(), &events) {
                next.event = event;
            }
            let edges = vec![Entry::new(EventEdge::Start, tr("Its start")), Entry::new(EventEdge::End, tr("Its end"))];
            if let Some(edge) = choice(ui, &sub(tr("from")), next.edge, &edges) {
                next.edge = edge;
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
            point_field(ui, &point_label, &field_key(key, 6), until, anchors, state)
                .map(|point| Some(EventEndData::Until(point)))
        }
    }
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
        EffectData::ScaleStream { stream, factor } => {
            trf("Multiplies the stream {stream} by {factor}", &[("stream", stream), ("factor", &factor.to_string())])
        }
        EffectData::ScaleContribution { account: to, factor } => trf(
            "Multiplies the contributions to {account} by {factor}",
            &[("account", &account(to)), ("factor", &factor.to_string())],
        ),
        EffectData::Overpay { liability, amount: OverpaymentData::Fixed(value), .. } => {
            trf("Pays {amount} off {debt}", &[("amount", &amount(*value)), ("debt", &debt(liability))])
        }
        EffectData::Overpay { liability, amount: OverpaymentData::ClearInFull, .. } => {
            trf("Clears {debt} in full", &[("debt", &debt(liability))])
        }
        EffectData::SellProperty { property, share, .. } => trf(
            "Sells {share} of the property {property}",
            &[("share", &rate_trimmed(*share, 2)), ("property", property)],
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

/// The fields of the event `event`, its own or shared: its name, group, whom it is about, its start and end, the
/// amounts of its effects and its note. The whole event as it is to be, when a field commits a change. A form other
/// screens can show over their own [`EventsModel`].
pub fn event_fields(
    ui: &mut Ui,
    event: &EventData,
    prefix: &str,
    anchors: &Anchors,
    currency: &str,
    state: &mut EditorState,
) -> Option<EventData> {
    let mut next = event.clone();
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
    Text::new(tr("What it does")).role(TypeRole::BodyStrong).show(ui);
    if event.effects.is_empty() {
        Text::new(tr("Nothing: it is a date that other things can be anchored to.")).show(ui);
    }
    let many = event.effects.len() > 1;
    for (i, effect) in event.effects.iter().enumerate() {
        let n = (i + 1).to_string();
        Text::new(effect_words(effect, anchors, currency)).show(ui);
        let key = field_key(prefix, 10 + u8::try_from(i).unwrap_or(u8::MAX - 10).min(u8::MAX - 10));
        let (label, value) = match effect {
            EffectData::Flow { annual_amount, .. } => (
                if many {
                    trf("Effect {n}: amount each year", &[("n", &n)])
                } else {
                    tr("Amount each year").to_owned()
                },
                *annual_amount,
            ),
            EffectData::LumpSum { amount, .. } => {
                (if many { trf("Effect {n}: amount", &[("n", &n)]) } else { tr("Amount").to_owned() }, *amount)
            }
            _ => {
                Text::new(tr("This effect can't be changed on this screen yet.")).shade(Shade::Muted).show(ui);
                continue;
            }
        };
        let input =
            NumberInput::new(&label, &key, Some(value), Number::Money(currency)).range(Some(0.0), None).required();
        if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input)
            && let Some(slot) = next.effects.get_mut(i)
        {
            match slot {
                EffectData::Flow { annual_amount, .. } => *annual_amount = amount,
                EffectData::LumpSum { amount: value, .. } => *value = amount,
                _ => {}
            }
        }
    }
    Text::new(tr("Adding or removing an effect, and changing how an amount grows, on this screen is not built yet."))
        .shade(Shade::Muted)
        .show(ui);
    if let Some(note) = text_field(ui, tr("Note"), &mut state.buffers, &field_key(prefix, 4), &event.note) {
        next.note = note;
    }
    (next != *event).then_some(next)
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
    let (name, first) = text_field_at(ui, tr("Name"), &mut state.buffers, &field_key(prefix, 1), &draft.name);
    if let Some(name) = name {
        next.name = name;
    }
    if let Some(category) = choice(ui, tr("Group"), draft.category, &category_entries()) {
        next.category = category;
    }
    if let Some(about) = choice(ui, tr("About"), draft.about.clone(), &about_entries(anchors)) {
        next.about = about;
    }
    if let Some(start) = point_field(ui, tr("Starts"), &field_key(prefix, 2), Some(&draft.start), anchors, state) {
        next.start = start;
    }
    if let Some(end) = end_field(ui, tr("Ends"), &field_key(prefix, 3), draft.end.as_ref(), true, anchors, state) {
        next.end = end;
    }
    let effects: Vec<Entry<NewEffect>> = NewEffect::ALL.iter().map(|e| Entry::new(*e, new_effect_name(*e))).collect();
    if let Some(effect) = choice(ui, tr("What it does"), draft.effect, &effects)
        && effect != draft.effect
    {
        next.effect = effect;
        // What income is starts at the first kind this effect offers, which the form shows.
        if let Some(first) = effect.characters().first() {
            next.character = *first;
        }
        next.account = None;
    }
    if next.effect != NewEffect::Nothing {
        let amount_key = field_key(prefix, 5);
        let label = if next.effect.yearly() { tr("Amount each year") } else { tr("Amount") };
        let input = NumberInput::new(label, &amount_key, draft.amount, Number::Money(currency)).range(Some(0.0), None);
        if let Some(amount) = number_field(ui, &mut state.buffers, input) {
            next.amount = amount;
        }
    }
    let characters: Vec<Entry<IncomeCharacter>> =
        next.effect.characters().iter().map(|c| Entry::new(*c, character_words(*c))).collect();
    if !characters.is_empty()
        && let Some(character) = choice(ui, tr("What the income is"), next.character, &characters)
    {
        next.character = character;
    }
    match next.effect {
        NewEffect::PaymentOut | NewEffect::MoneyIn => {
            let mut real = next.real;
            let out = Checkbox::new(Bind::bound(&mut real)).label(tr("In today's money")).show(ui);
            if let Some(on) = out.events.committed() {
                next.real = *on;
            }
            let (label, none, accounts): (&str, &str, Vec<(String, String)>) = if next.effect == NewEffect::MoneyIn {
                (
                    tr("Goes to"),
                    tr("Choose a cash or taxable account"),
                    anchors
                        .accounts
                        .iter()
                        .filter(|(_, _, role)| matches!(role, Role::Cash | Role::Taxable))
                        .map(|(id, name, _)| (id.clone(), name.clone()))
                        .collect(),
                )
            } else {
                (
                    tr("Paid from"),
                    tr("The usual order of withdrawals"),
                    anchors.accounts.iter().map(|(id, name, _)| (id.clone(), name.clone())).collect(),
                )
            };
            if let Some(account) = choice(ui, label, next.account.clone(), &optional(none, accounts.into_iter())) {
                next.account = account;
            }
        }
        NewEffect::Spending | NewEffect::Income => {
            Text::new(tr(
                "An amount each year grows with inflation and counts as essential spending. Changing that on this screen is not built yet.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        NewEffect::Nothing => {}
    }
    if let Some(note) = text_field(ui, tr("Note"), &mut state.buffers, &field_key(prefix, 6), &draft.note) {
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
}

/// The key prefix of the new event form's fields.
const NEW: &str = "+";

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
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to an add button when the event it was on is gone. A form opened last pass: the focus goes to its
        // first field, since the add buttons are no longer drawn (C9). A measuring run leaves it for the real run, which
        // makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_shared),
            Back::Add(EventScope::Household) => drawn.add_shared,
            Back::Add(EventScope::Scenario) => drawn.add_own,
            Back::Form => drawn.first_field,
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
        for intent in drawn.intents {
            self.model.apply(shell, intent);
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
            Notice::new(Tone::Warn, warning.clone()).show(ui);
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
    }

    fn list(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let model = &self.model;
        let scenario = model.scenario_name();
        Text::new(trf("Events in {scenario}", &[("scenario", &scenario)])).role(TypeRole::Heading).show(ui);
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
            if ToggleButton::new(label, Bind::given(on))
                .description(tr("Shows this event's dates and effects, and lets you change them."))
                .show(ui)
                .clicks
                > 0
            {
                out.intents.push(EventsIntent::Select(key));
            }
        }
        if model.new_event().is_none() {
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                let add = Button::new(tr("Add a shared event"))
                    .description(tr("Adds an event every scenario shares."))
                    .show(ui);
                out.add_shared = Some(add.response.id);
                if add.clicks > 0 {
                    out.intents.push(EventsIntent::OpenAdd(EventScope::Household));
                }
                if model.scenario().is_some() {
                    let own = Button::new(trf("Add an event to {scenario} only", &[("scenario", &scenario)]))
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
        let heading = match draft.scope {
            EventScope::Household => tr("New shared event").to_owned(),
            EventScope::Scenario => trf("New event for {scenario} only", &[("scenario", &self.model.scenario_name())]),
        };
        let state = &mut self.state;
        let (intents, first) = form(ui, &heading, |ui| {
            let mut intents = Vec::new();
            let (next, first) = draft_fields(ui, draft, NEW, anchors, &currency, state);
            if let Some(next) = next {
                intents.push(EventsIntent::EditNew(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if Button::new(tr("Add the event")).show(ui).clicks > 0 {
                    intents.push(EventsIntent::Add);
                }
                if Button::new(tr("Cancel")).show(ui).clicks > 0 {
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
        // Keyed apart from a scenario's own copy of the same id, so the two never share what is typed.
        let prefix = if shared { format!("#{}", event.id) } else { format!("&{}", event.id) };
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
        let state = &mut self.state;
        let changed = form(ui, &heading, |ui| event_fields(ui, &event, &prefix, anchors, &currency, state));
        if let Some(next) = changed {
            out.intents.push(EventsIntent::Update(next));
        }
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
            self.override_section(ui, &row, &event, anchors, &prefix, out);
        }
        let remove = Button::new(tr("Remove the event…"))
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
        let changed = form(ui, &heading, |ui| override_fields(ui, shared, &over, there, &key, anchors, state));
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
            let reset = Button::new(tr("Reset"))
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
            let detach = Button::new(tr("Make this scenario's own"))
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
