//! The Income screen's view model (docs/07 §11.2 "Income", §11.7 C1): the household's people with their retirement and
//! life expectancy in the current scenario, their entitlements with the pack's facts and the scenario's decisions, the
//! scenario's income streams and annuity purchases, and a timeline of when each starts and stops. Plain Rust: no egui.
//! The view turns what the user does into an [`IncomeIntent`], and [`IncomeModel::apply`] carries it out through the
//! shell's one command path (C4, C5).
//!
//! The screen is a hub (docs/ui-style-guide.md, #455): an income is added or changed in its task, which holds an
//! [`IncomeTask`] draft, and an annuity purchase in its own, which holds an [`AnnuityTask`] draft (#456). Neither
//! changes anything until it is confirmed, through the same commands the CLI and MCP use.
//!
//! Every label and field of an entitlement comes from the pack's `EntitlementSpec`, and every pack fact of a person
//! from the pack's person `FieldSet`, through `list_kinds`; the screen names no country's benefit or allowance.

use super::common::{
    Dated, DatedRow, Names, Outcome, PendingRemoval, Reading, Stamp, boundary_words, commit, new_id, people_names,
    read_household, scenario_names, stamp, warning_text,
};
use super::data::{
    AccountItem, AnnuityAmount, AnnuityItem, Birth, Boundary, EntitlementItem, EntitlementPolicyItem, EntitlementSpec,
    Escalation, EventEdge, EventEndData, EventsResult, FieldSet, Growth, IncomeCharacter, Kinds, ListEvents,
    MilestoneData, MilestonesResult, OfHousehold, OfScenario, PersonPolicyItem, PersonRow, PolicyKind, PutEntitlement,
    PutPerson, PutStream, RemovalPreview, Remove, RemoveStream, Role, ScenarioItem, SetAnnuities, SetPolicy,
    SpendingClass, StreamDirection, StreamItem, StreamKind, TimelineItem, TimelineResult, Who, args, empty_object,
};
use super::fields::{missing_required, pack_defaults};
use super::income_run::{PurchaseRow, PurchasesRun};
use crate::format::{label_text, money, month_text, rate as rate_text};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::overview::month_of;
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::edit::{
    ADD_ENTITLEMENT, ADD_PERSON, LIST_KINDS, REMOVE_ENTITLEMENT, REMOVE_PERSON, UPDATE_ENTITLEMENT, UPDATE_PERSON,
};
use retirecraft_ops::events::LIST_EVENTS;
use retirecraft_ops::queries::{LIST_MILESTONES, LIST_TIMELINE};
use retirecraft_ops::scenarios::{ADD_STREAM, REMOVE_STREAM, SET_ANNUITY_PURCHASES, SET_POLICY, UPDATE_STREAM};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What the screen shows in detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A person, by id.
    Person(String),
    /// An entitlement, by id.
    Entitlement(String),
    /// An income stream of the current scenario, by id.
    Stream(String),
    /// An annuity purchase of the current scenario, by its place in the scenario's list.
    Annuity(usize),
}

/// A new person, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonDraft {
    /// Their name.
    pub name: String,
    /// Their date of birth, once typed.
    pub birth: Option<Birth>,
    /// The month they retire, given to every scenario.
    pub retirement: Option<Month>,
    /// The age the plan assumes they live to, given to every scenario.
    pub life_expectancy: Option<u8>,
    /// The pack's facts about them.
    pub pack: Map<String, Value>,
}

/// A new entitlement, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct EntitlementDraft {
    /// Its name.
    pub name: String,
    /// The person entitled.
    pub owner: String,
    /// The pack's kind.
    pub kind: String,
    /// The kind's facts.
    pub pack: Map<String, Value>,
    /// The kind's decisions, given to every scenario: its policy's `pack`.
    pub policy: Map<String, Value>,
}

/// An income stream, as its form or its task holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamDraft {
    /// Its name.
    pub name: String,
    /// The person it belongs to, or `None` for the household.
    pub owner: Option<String>,
    /// The yearly amount, in plan-start money.
    pub amount: Option<f64>,
    /// When it starts.
    pub start: Boundary,
    /// When it ends.
    pub end: Boundary,
    /// How it grows.
    pub growth: Growth,
    /// What it is, as the core writes it.
    pub character: String,
    /// What its amount stands for.
    pub kind: StreamKind,
    /// The share that continues after the owner's death, if any.
    pub survivor: Option<f64>,
}

/// How an annuity's income rises, as a choice: [`Escalation`] without its rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscalationKind {
    /// Flat.
    Level,
    /// With prices.
    Inflation,
    /// A fixed yearly rate.
    Fixed,
}

impl EscalationKind {
    /// The kind of `escalation`.
    pub fn of(escalation: Escalation) -> Self {
        match escalation {
            Escalation::Level => EscalationKind::Level,
            Escalation::Inflation => EscalationKind::Inflation,
            Escalation::Fixed(_) => EscalationKind::Fixed,
        }
    }
}

/// An annuity purchase, as its task holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnuityDraft {
    /// The person whose pot it is bought from: the pots offered are theirs.
    pub owner: Option<String>,
    /// The account the money comes from.
    pub from: Option<String>,
    /// When it is bought.
    pub when: Boundary,
    /// A share of the pot, rather than a fixed amount.
    pub share: bool,
    /// The share, as a fraction, or the amount.
    pub amount: Option<f64>,
    /// Whether any tax-free share is taken first.
    pub tax_free_first: bool,
    /// Yearly income per unit of premium, as a fraction.
    pub rate: Option<f64>,
    /// How the income rises.
    pub escalation: EscalationKind,
    /// The yearly rate, for a fixed escalation.
    pub escalation_rate: Option<f64>,
    /// The person the income continues to after the owner's death, if anyone.
    pub survivor: Option<String>,
    /// The share that continues to them.
    pub survivor_share: Option<f64>,
    /// The years the income is paid even if the owner dies first.
    pub guarantee_years: Option<u8>,
}

/// The form open for a new item.
#[derive(Clone, Debug, PartialEq)]
pub enum NewItem {
    /// A person.
    Person(PersonDraft),
    /// An entitlement.
    Entitlement(EntitlementDraft),
}

/// Which field of the income task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskField {
    /// The name.
    Name,
    /// The yearly amount.
    Amount,
    /// The task as a whole: the income chosen, or the scenario.
    Whole,
}

/// The "Add or change an income" task (docs/ui-style-guide.md §4, #455): which income it changes, or a new one, and
/// the draft of its fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct IncomeTask {
    /// The income of the current scenario it changes, by id; `None` for a new one.
    pub which: Option<String>,
    /// The fields as the task holds them.
    pub draft: StreamDraft,
    /// The fields as they were when the income was chosen: what the draft is compared with to know whether anything
    /// was changed.
    start: StreamDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(TaskField, String)>,
    /// The household and the plan it was opened in, which it belongs to (docs/ui-style-guide.md §4).
    place: Place,
}

/// Which field of the annuity purchase task a problem is about, so it is said beside that field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnuityField {
    /// How much of the pot is used.
    Amount,
    /// The annuity rate.
    Rate,
    /// The yearly rate the income rises by.
    Rise,
    /// The share that continues after the owner's death.
    Share,
    /// The task as a whole: the pot, the purchase chosen, or the scenario.
    Whole,
}

/// The "Add or change an annuity purchase" task (docs/ui-style-guide.md §4, #456): which of the current plan's
/// purchases it changes, by its place in the plan's list, or a new one, and the draft of its fields. Nothing reaches
/// the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnuityTask {
    /// The purchase of the current scenario it changes, by its place in the list; `None` for a new one.
    pub which: Option<usize>,
    /// The fields as the task holds them.
    pub draft: AnnuityDraft,
    /// The fields as they were when the purchase was chosen.
    start: AnnuityDraft,
    /// The purchase as it was when it was chosen: a purchase has no id, so confirm checks that its place still holds it.
    stored: Option<AnnuityItem>,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(AnnuityField, String)>,
    /// The household and the plan it was opened in, which it belongs to.
    place: Place,
}

impl AnnuityTask {
    /// Whether the draft differs from the purchase chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the purchase chosen, or from where a new one starts.
    pub fn differs(&self, draft: &AnnuityDraft) -> bool {
        *draft != self.start
    }
}

/// A household's id and the id of its plan shown, or of none.
type Place = (String, Option<String>);

/// The household and the plan `stamp` is of.
fn place_of(stamp: Option<&Stamp>) -> Place {
    stamp.map(|(household, _, scenario)| (household.clone(), scenario.clone())).unwrap_or_default()
}

impl IncomeTask {
    /// Whether the draft differs from the income chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the income chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &StreamDraft) -> bool {
        *draft != self.start
    }
}

/// Something the user asked of the Income screen.
#[derive(Clone, Debug, PartialEq)]
pub enum IncomeIntent {
    /// Show an item.
    Select(Item),
    /// Open the form for a new person.
    OpenAddPerson,
    /// Open the form for a new entitlement.
    OpenAddEntitlement,
    /// Open the "Add or change an income" task, on a new one.
    OpenIncomeTask,
    /// Choose in the task the income to change, by id, or `None` for a new one: its fields show its values.
    ChooseIncome(Option<String>),
    /// The task's draft changed.
    EditIncome(StreamDraft),
    /// Confirm the task: add the new income, or save the changes to the one chosen.
    ConfirmIncome,
    /// Close the task, dropping its draft.
    CloseIncomeTask,
    /// Open the "Add or change an annuity purchase" task, on a new one.
    OpenAnnuityTask,
    /// Choose in the task the purchase to change, by its place in the plan's list, or `None` for a new one.
    ChooseAnnuity(Option<usize>),
    /// The annuity task's draft changed.
    EditAnnuity(AnnuityDraft),
    /// Confirm the annuity task: add the new purchase, or save the changes to the one chosen.
    ConfirmAnnuity,
    /// Close the annuity task, dropping its draft.
    CloseAnnuityTask,
    /// Close the open form, dropping its draft.
    CloseAdd,
    /// The open form's draft changed.
    EditNew(NewItem),
    /// Add the item the open form describes.
    Add,
    /// A fact of the person shown was committed: the whole person as they are to be.
    UpdatePerson(PersonRow),
    /// The person's retirement or life expectancy in the current scenario was committed.
    SetPersonPolicy(String, PersonPolicyItem),
    /// A fact of the entitlement shown was committed: the whole entitlement as it is to be.
    UpdateEntitlement(EntitlementItem),
    /// A decision about the entitlement in the current scenario was committed: the whole of the pack's decisions.
    SetEntitlementPolicy(String, Value),
    /// A setting of the stream shown was committed: the whole stream as it is to be.
    UpdateStream(StreamItem),
    /// Ask to remove an item: its preview first.
    AskRemove(Item),
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
}

/// What the projection says an annuity purchase did, as the screen shows it (§11.2, #203).
#[derive(Clone, Debug, PartialEq)]
pub enum PurchaseOutcome {
    /// No run has landed yet for the household as it is now.
    Waiting,
    /// The run failed, in words.
    Failed(String),
    /// The run made no purchase: the pack refused it, or its amount came to nothing.
    NotMade,
    /// What it did.
    Made(PurchaseRow),
}

/// What becomes of a stream's survivor share at its owner's death, as the timeline places the dates. The projection
/// continues a share only when the stream is being paid in the month the owner dies and someone outlives them.
#[derive(Clone, Debug, PartialEq)]
pub enum SurvivorShare {
    /// The stream has no share.
    None,
    /// The stream belongs to the household, not to one person, so no share continues.
    NoOwner(f64),
    /// The share continues to the person named.
    Continues {
        /// The share.
        share: f64,
        /// Who it continues to.
        to: String,
    },
    /// The stream is not being paid in the month its owner dies, so no share continues.
    NotInPayment(f64),
    /// No one in the plan outlives the owner, so no share continues.
    NoOneOutlives(f64),
    /// The timeline doesn't place the dates, so whether it continues can't be said.
    Unknown(f64),
}

/// The Income screen's state.
#[derive(Default)]
pub struct IncomeModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    kinds: Vec<EntitlementSpec>,
    person_fields: FieldSet,
    milestones: Vec<MilestoneData>,
    /// The events on in the current scenario, by id and name: those a date can follow.
    events: Vec<(String, String)>,
    /// The shared events the current scenario switches off, by id and name: a date already set to one is still named.
    off_events: Vec<(String, String)>,
    /// Each event's start and end as stored, by id, to undo the timeline's cut of its span to the plan.
    event_dates: BTreeMap<String, (Boundary, Option<EventEndData>)>,
    timeline: Option<Result<TimelineResult, String>>,
    error: Option<String>,
    selected: Option<Item>,
    new: Option<NewItem>,
    /// The "Add or change an income" task, while it is open.
    task: Option<IncomeTask>,
    /// The "Add or change an annuity purchase" task, while it is open. At most one task is open.
    annuity: Option<AnnuityTask>,
    removal: Option<PendingRemoval>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
}

/// The position of `month` on the timeline's axis, in years.
fn time(month: Month) -> f64 {
    f64::from(month.year) + (f64::from(month.month) - 1.0) / 12.0
}

/// One month, as a share of a year on the timeline's axis.
const MONTH: f64 = 1.0 / 12.0;

/// `month` as a whole number of months, to compare months as the projection does: exactly, not on the drawn axis.
fn month_index(month: Month) -> i32 {
    month.year.saturating_mul(12).saturating_add(i32::try_from(month.month).unwrap_or(1)).saturating_sub(1)
}

/// The position on the timeline's axis, in years, of a month given by [`month_index`].
fn index_time(index: i32) -> f64 {
    f64::from(index.div_euclid(12)) + f64::from(index.rem_euclid(12)) / 12.0
}

/// Where a boundary falls: its month, its place on the axis, and its month in words when the timeline gives one.
struct Anchor {
    /// The month, as [`month_index`] gives it, for comparisons.
    month: i32,
    /// Its place on the axis, for drawing only.
    time: f64,
    words: String,
}

impl Anchor {
    fn new(month: i32, words: String) -> Self {
        Self { month, time: index_time(month), words }
    }
}

impl IncomeModel {
    /// Reads the household, the pack's entitlement kinds and person fields, and the current scenario's timeline again
    /// when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        // A question asked about another scenario's income or purchase is not this one's to answer.
        let scenario_of = |stamp: &Option<Stamp>| stamp.as_ref().and_then(|(_, _, s)| s.clone());
        if scenario_of(&now) != scenario_of(&self.stamp) {
            self.removal = None;
        }
        // A task belongs to the household and the plan it was opened in: once either is another, it closes, and what
        // was typed for it is not saved into the other (#465 review).
        let here = place_of(now.as_ref());
        let open = match (&self.task, &self.annuity) {
            (Some(task), _) => Some((&task.place, task.changed())),
            (None, Some(task)) => Some((&task.place, task.changed())),
            (None, None) => None,
        };
        if let Some((place, typed)) = open
            && *place != here
        {
            let household = place.0 != here.0;
            let said = match (household, typed) {
                (true, true) => tr("The household changed, so the task was closed, and what was typed was not saved."),
                (true, false) => tr("The household changed, so the task was closed."),
                (false, true) => tr("The plan changed, so the task was closed, and what was typed was not saved."),
                (false, false) => tr("The plan changed, so the task was closed."),
            };
            self.said.push(said.to_owned());
            self.task = None;
            self.annuity = None;
        }
        self.stamp = now;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                let id = reading.household.id.clone();
                let kinds = retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &id }))
                    .and_then(read::<Kinds>);
                // Without the pack's kinds no entitlement can be shown with its facts or added, and no person's pack
                // facts shown: said, not hidden.
                let kinds_error = match kinds {
                    Ok(kinds) => {
                        self.kinds = kinds.entitlement_kinds;
                        self.person_fields = kinds.person_fields;
                        None
                    }
                    Err(error) => {
                        self.kinds = Vec::new();
                        self.person_fields = FieldSet::default();
                        Some(trf(
                            "The pack's entitlement kinds could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ))
                    }
                };
                self.timeline = shell.scenario().map(str::to_owned).map(|scenario| {
                    let request = OfScenario { household: &id, scenario: &scenario };
                    let got = retirecraft_ops::call(&reading.session, LIST_TIMELINE, args(&request))
                        .and_then(read::<TimelineResult>);
                    match got {
                        Ok(timeline) => {
                            // Its warnings go into the shell's store, under their run (C8).
                            let found = timeline.warnings.iter().map(super::common::shell_warning).collect();
                            shell.put_warnings(&format!("{LIST_TIMELINE}/{id}/{scenario}"), found);
                            Ok(timeline)
                        }
                        Err(error) => Err(trf(
                            "The timeline could not be worked out: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        )),
                    }
                });
                // The pack's milestones and the events name the dates a start or an end can be anchored to; without them
                // those dates are still shown, by id, so a failure here is not the screen's error.
                let scenario = shell.scenario().map(str::to_owned);
                self.milestones = scenario
                    .as_deref()
                    .and_then(|scenario| {
                        let request = OfScenario { household: &id, scenario };
                        retirecraft_ops::call(&reading.session, LIST_MILESTONES, args(&request))
                            .and_then(read::<MilestonesResult>)
                            .ok()
                    })
                    .map(|m| m.milestones)
                    .unwrap_or_default();
                let listed = retirecraft_ops::call(
                    &reading.session,
                    LIST_EVENTS,
                    args(&ListEvents { household: &id, scenario: scenario.as_deref() }),
                )
                .and_then(read::<EventsResult>)
                .map(|listed| listed.events)
                .unwrap_or_default();
                // A shared event the scenario switches off is left out of its plan, so nothing can be dated from it
                // there (#313). A scenario's own event may take its id only then, as a detached copy, and the plan
                // holds that copy; were an id twice among those on, the first is kept, as the core keeps it.
                let (on, off): (Vec<_>, Vec<_>) = listed.into_iter().partition(|row| row.enabled);
                self.events.clear();
                self.event_dates.clear();
                for row in on {
                    if self.event_dates.contains_key(&row.event.id) {
                        continue;
                    }
                    self.events.push((row.event.id.clone(), row.event.name));
                    self.event_dates.insert(row.event.id, (row.event.start, row.event.end));
                }
                self.off_events = off
                    .into_iter()
                    .filter(|row| !self.event_dates.contains_key(&row.event.id))
                    .map(|row| (row.event.id, row.event.name))
                    .collect();
                self.reading = Some(reading);
                if !self.selected.as_ref().is_some_and(|item| self.exists(item)) {
                    self.selected = self.people().first().map(|p| Item::Person(p.id.clone()));
                }
                self.error = kinds_error;
            }
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    /// Whether `item` is in what was read.
    fn exists(&self, item: &Item) -> bool {
        match item {
            Item::Person(id) => self.people().iter().any(|p| &p.id == id),
            Item::Entitlement(id) => self.entitlements().iter().any(|e| &e.id == id),
            Item::Stream(id) => self.streams().iter().any(|s| &s.id == id),
            Item::Annuity(index) => *index < self.annuities().len(),
        }
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the household or the pack's kinds could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's people.
    pub fn people(&self) -> &[PersonRow] {
        self.reading.as_ref().map_or(&[], |r| r.household.people.as_slice())
    }

    /// The names of the household's people, by id.
    pub fn names(&self) -> BTreeMap<String, String> {
        self.reading.as_ref().map(|r| people_names(&r.household)).unwrap_or_default()
    }

    /// A person's name, or their id when they are not in the household.
    pub fn person_name(&self, id: &str) -> String {
        self.people().iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| p.name.clone())
    }

    /// The pack's milestones in the current scenario; none when they could not be read.
    pub fn milestones(&self) -> &[MilestoneData] {
        &self.milestones
    }

    /// The events on in the current scenario, shared and its own, by id and name: those a date can follow. A shared
    /// event the scenario switches off is not among them. None when they could not be read.
    pub fn events(&self) -> &[(String, String)] {
        &self.events
    }

    /// The events of the current scenario that have no end, by id: nothing can be dated from their end.
    pub fn open_events(&self) -> Vec<String> {
        self.event_dates.iter().filter(|(_, (_, end))| end.is_none()).map(|(id, _)| id.clone()).collect()
    }

    /// The month event `id`'s `edge` falls in, as the projection takes it, as [`month_index`] gives it. The timeline
    /// cuts an event's span to the plan, and leaves out one wholly before or after it, so a start at the plan's start,
    /// an end at its end, or an event left out may be cut: the month is then taken from the event's stored dates, and
    /// is unknown when they are not fixed dates.
    fn event_month(&self, timeline: &TimelineResult, id: &str, edge: EventEdge) -> Option<i32> {
        let span = timeline.events.get(id);
        let (start, end) = self.event_dates.get(id).map_or((None, None), |(start, end)| (Some(start), end.as_ref()));
        let stored_start = match start {
            Some(Boundary::Date(month)) => Some(month_index(*month)),
            _ => None,
        };
        let stored_end = || match end? {
            EventEndData::Until(Boundary::Date(month)) => Some(month_index(*month)),
            EventEndData::For { months } => stored_start?.checked_add(i32::try_from(*months).ok()?),
            EventEndData::Until(_) => None,
        };
        match edge {
            EventEdge::Start => match span.map(|s| month_index(s.start)) {
                Some(index) if index != month_index(timeline.start) => Some(index),
                _ => stored_start,
            },
            EventEdge::End => match span.and_then(|s| s.end).map(month_index) {
                Some(index) if index != month_index(timeline.end) => Some(index),
                _ => stored_end(),
            },
        }
    }

    /// The names a date in the plan is written with: people and dependants, debts, events and the pack's milestones.
    pub fn point_names(&self) -> Names {
        let mut names = Names::default();
        if let Some(reading) = &self.reading {
            let h = &reading.household;
            names.people.extend(h.people.iter().map(|p| (p.id.clone(), p.name.clone())));
            names.people.extend(h.dependants.iter().map(|d| (d.id.clone(), d.name.clone())));
            names.debts.extend(h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())));
        }
        // A date set to an event the scenario switches off is still named; one on in it is named as it is there.
        names.events.extend(self.off_events.iter().cloned());
        names.events.extend(self.events.iter().cloned());
        let currency = self.currency().to_owned();
        names
            .milestones
            .extend(self.milestones.iter().map(|m| ((m.who.clone(), m.code.clone()), label_text(&m.label, &currency))));
        names
    }

    /// The household's entitlements.
    pub fn entitlements(&self) -> &[EntitlementItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.entitlements.as_slice())
    }

    /// The pack's entitlement kinds.
    pub fn kinds(&self) -> &[EntitlementSpec] {
        &self.kinds
    }

    /// The pack's entitlement kind `id`.
    pub fn kind(&self, id: &str) -> Option<&EntitlementSpec> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// The pack's facts about a person, as fields in form order (§11.3); none when the pack keeps none.
    pub fn person_fields(&self) -> &FieldSet {
        &self.person_fields
    }

    /// The name of the pack's entitlement kind `id`, from its label; the id itself for a kind the pack doesn't list.
    pub fn kind_name(&self, id: &str) -> String {
        self.kind(id).map_or_else(|| id.to_owned(), |k| tr_text(&k.label_key))
    }

    /// The current scenario, as read.
    pub fn scenario(&self) -> Option<&ScenarioItem> {
        let id = self.stamp.as_ref().and_then(|(_, _, scenario)| scenario.as_deref())?;
        self.reading.as_ref()?.household.scenarios.iter().find(|s| s.id == id)
    }

    /// Whether the household has a scenario: a new entitlement's decisions are given to each.
    pub fn has_scenarios(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.household.scenarios.is_empty())
    }

    /// The current scenario's name.
    pub fn scenario_name(&self) -> String {
        self.scenario().map(|s| s.name.clone()).unwrap_or_default()
    }

    /// The current scenario's income streams; its spending is the Spending screen's.
    pub fn streams(&self) -> Vec<&StreamItem> {
        self.scenario()
            .map(|s| s.streams.iter().filter(|x| x.direction == StreamDirection::Income).collect())
            .unwrap_or_default()
    }

    /// The current scenario's annuity purchases.
    pub fn annuities(&self) -> &[AnnuityItem] {
        self.scenario().map_or(&[], |s| s.annuities.as_slice())
    }

    /// Person `id`'s retirement and life expectancy in the current scenario.
    pub fn person_policy(&self, id: &str) -> Option<PersonPolicyItem> {
        self.scenario()?.people.get(id).copied()
    }

    /// The current scenario's decisions about entitlement `id`: the pack's fields, an empty object when it has none.
    pub fn entitlement_policy(&self, id: &str) -> Value {
        self.scenario().and_then(|s| s.entitlements.get(id)).map_or_else(empty_object, |p| p.pack.clone())
    }

    /// The household's accounts.
    pub fn accounts(&self) -> &[AccountItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.accounts.as_slice())
    }

    /// The accounts an annuity can be offered from: the pensions funded before tax. The pack decides which of them it
    /// takes, and a projection warns of one it doesn't.
    pub fn pension_accounts(&self) -> Vec<&AccountItem> {
        self.accounts().iter().filter(|a| a.role() == Role::PreTaxPension).collect()
    }

    /// Account `id`'s name, or the id itself when the household has no such account.
    pub fn account_name(&self, id: &str) -> String {
        self.accounts().iter().find(|a| a.id == id).map_or_else(|| id.to_owned(), |a| a.name.clone())
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The timeline of the current scenario, or why it could not be worked out; `None` with no scenario.
    pub fn timeline(&self) -> Option<&Result<TimelineResult, String>> {
        self.timeline.as_ref()
    }

    /// The item shown.
    pub fn selected(&self) -> Option<&Item> {
        self.selected.as_ref()
    }

    /// The person shown.
    pub fn selected_person(&self) -> Option<&PersonRow> {
        let Some(Item::Person(id)) = &self.selected else { return None };
        self.people().iter().find(|p| &p.id == id)
    }

    /// The entitlement shown.
    pub fn selected_entitlement(&self) -> Option<&EntitlementItem> {
        let Some(Item::Entitlement(id)) = &self.selected else { return None };
        self.entitlements().iter().find(|e| &e.id == id)
    }

    /// The form open for a new item.
    pub fn new_item(&self) -> Option<&NewItem> {
        self.new.as_ref()
    }

    /// The "Add or change an income" task, while it is open.
    pub fn income_task(&self) -> Option<&IncomeTask> {
        self.task.as_ref()
    }

    /// The "Add or change an annuity purchase" task, while it is open.
    pub fn annuity_task(&self) -> Option<&AnnuityTask> {
        self.annuity.as_ref()
    }

    /// What needs attention among the current scenario's annuity purchases, in a few words, from the last result of
    /// `run`: a purchase the projection doesn't make, which the pack refused or whose amount came to nothing (rule 15).
    /// `None` when nothing does, or while no run has landed.
    pub fn annuity_attention(&self, run: Option<&PurchasesRun>) -> Option<String> {
        let outcomes: Vec<PurchaseOutcome> =
            (0..self.annuities().len()).map(|i| self.purchase_outcome(i, run)).collect();
        if outcomes.iter().any(|o| matches!(o, PurchaseOutcome::Failed(_))) {
            return Some(tr("what the purchases do could not be worked out").to_owned());
        }
        let not_made = outcomes.iter().filter(|o| **o == PurchaseOutcome::NotMade).count();
        (not_made > 0).then(|| {
            trn(u64::try_from(not_made).unwrap_or(u64::MAX), "{n} purchase is not made", "{n} purchases are not made")
        })
    }

    /// What needs attention among the current scenario's incomes, in a few words: an income that ends before it starts
    /// pays nothing (rule 15). `None` when nothing does.
    pub fn income_attention(&self) -> Option<String> {
        let backwards: Vec<&StreamItem> = self.streams().into_iter().filter(|s| self.ends_before_start(s)).collect();
        match backwards.as_slice() {
            [] => None,
            [one] => Some(trf("{name} ends before it starts", &[("name", &one.name)])),
            many => Some(trn(
                u64::try_from(many.len()).unwrap_or(u64::MAX),
                "{n} income ends before it starts",
                "{n} incomes end before they start",
            )),
        }
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// A problem with a draft or an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// What the projection says the purchase at `index` of the current scenario did, from the last result of `run`.
    pub fn purchase_outcome(&self, index: usize, run: Option<&PurchasesRun>) -> PurchaseOutcome {
        let Some(run) = run else { return PurchaseOutcome::Waiting };
        if let Some(failure) = run.failure() {
            return PurchaseOutcome::Failed(trf(
                "What each annuity purchase did could not be worked out: {message} ({code})",
                &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
            ));
        }
        let Some(landed) = run.landed() else { return PurchaseOutcome::Waiting };
        match landed.purchases.iter().find(|row| row.event == index) {
            Some(row) => PurchaseOutcome::Made(row.clone()),
            None => PurchaseOutcome::NotMade,
        }
    }

    /// What a purchase did, in words, one line each: when, the pot before, what it used, the pot after and the income
    /// it buys. Every amount is in the money of the month it is bought in (nominal, C6), and the first line says so.
    pub fn purchase_lines(&self, row: &PurchaseRow) -> Vec<String> {
        let amount = |value: f64| money(self.currency(), value, Style::NoMinor);
        // The month as the region writes it; one that can't be read is shown as the op gave it.
        let bought_in = month_of(&row.month).map_or_else(|| row.month.clone(), month_text);
        // With no tax-free cash taken, the whole of what it used buys the annuity, and no cash clause is said.
        let used = if row.tax_free_cash > 0.0 {
            trf(
                "Used: {amount}, of which {premium} buys the annuity and {cash} is taken as tax-free cash",
                &[
                    ("amount", &amount(row.used)),
                    ("premium", &amount(row.premium)),
                    ("cash", &amount(row.tax_free_cash)),
                ],
            )
        } else {
            trf("Used: {amount}, all of which buys the annuity", &[("amount", &amount(row.used))])
        };
        vec![
            trf("Bought in {month}. Amounts are in the money of that month (nominal).", &[("month", &bought_in)]),
            trf("Pot before the purchase: {amount}", &[("amount", &amount(row.pot_before))]),
            used,
            trf("Pot after the purchase: {amount}", &[("amount", &amount(row.pot_after))]),
            trf("Income it buys: {amount} a year, in its first year", &[("amount", &amount(row.income_per_year))]),
        ]
    }

    /// An annuity purchase in words: the account it is bought from.
    pub fn annuity_name(&self, annuity: &AnnuityItem) -> String {
        trf("Annuity from {account}", &[("account", &self.account_name(&annuity.from))])
    }

    /// How much of the pot an annuity purchase uses, in words.
    pub fn annuity_amount_text(&self, amount: AnnuityAmount) -> String {
        match amount {
            AnnuityAmount::Share(share) => trf("{share} of the pot", &[("share", &rate_text(share))]),
            AnnuityAmount::Fixed(fixed) => money(self.currency(), fixed, Style::Full),
        }
    }

    /// A stream's growth in words.
    pub fn growth_text(growth: &Growth) -> String {
        match growth {
            Growth::Inflation { floor: None, cap: None } => tr("rises with prices").to_owned(),
            Growth::Inflation { floor, cap } => {
                let bound = |rate: &Option<f64>| rate.map_or_else(|| tr("none").to_owned(), rate_text);
                trf(
                    "rises with prices, at least {floor} and at most {cap} a year",
                    &[("floor", &bound(floor)), ("cap", &bound(cap))],
                )
            }
            Growth::Fixed(rate) => trf("rises by {rate} a year", &[("rate", &rate_text(*rate))]),
            Growth::None => tr("stays the same in money").to_owned(),
        }
    }

    /// An annuity's escalation in words.
    pub fn escalation_text(escalation: Escalation) -> String {
        match escalation {
            Escalation::Level => tr("level").to_owned(),
            Escalation::Inflation => tr("rises with prices").to_owned(),
            Escalation::Fixed(rate) => trf("rises by {rate} a year", &[("rate", &rate_text(rate))]),
        }
    }

    /// What a stream's character means, in words. A pack's own character, which the core has no name for, is named
    /// as set elsewhere, with its code.
    pub fn character_name(character: &str) -> String {
        IncomeCharacter::KNOWN
            .into_iter()
            .find(|c| c.code() == character)
            .map_or_else(|| trf("Set elsewhere ({code})", &[("code", character)]), |c| character_words(c).to_owned())
    }

    /// When a boundary falls, on the timeline's axis and in words: the boundary in words, with its month when the
    /// timeline gives one.
    fn anchor(&self, boundary: &Boundary) -> Option<Anchor> {
        let Some(Ok(timeline)) = &self.timeline else { return None };
        let words = boundary_words(boundary, &self.point_names());
        let entry = |wanted: &TimelineItem| timeline.entries.iter().find(|e| &e.item == wanted).map(|e| e.when);
        let at = |month: Month| {
            Anchor::new(month_index(month), trf("{when} ({month})", &[("when", &words), ("month", &month_text(month))]))
        };
        let near = |index: i32| Anchor::new(index, words.clone());
        match boundary {
            Boundary::PlanStart => Some(at(timeline.start)),
            Boundary::PlanEnd => Some(at(timeline.end)),
            Boundary::Date(month) => Some(Anchor::new(month_index(*month), words)),
            Boundary::AtRetirement(who) => entry(&TimelineItem::Retirement(who.clone())).map(at),
            // The death is in the month the timeline gives; what ends at it ends the month after.
            Boundary::AtDeath(who) => entry(&TimelineItem::Death(who.clone())).map(|m| {
                Anchor::new(
                    month_index(m).saturating_add(1),
                    trf("{when} ({month})", &[("when", &words), ("month", &month_text(m))]),
                )
            }),
            Boundary::AtAge(Who::Person(who), age) => {
                let birth = self.people().iter().find(|p| &p.id == who)?.birth;
                let month = Month { year: birth.year + i32::from(*age), month: birth.month };
                Some(at(month))
            }
            Boundary::AtAge(Who::Dependant(_), _) => None,
            Boundary::BeforeDeath { who, months } => entry(&TimelineItem::Death(who.clone())).map(|m| {
                near(month_index(m).saturating_add(1).saturating_sub(i32::try_from(*months).unwrap_or(i32::MAX)))
            }),
            Boundary::Milestone { who, code } => {
                entry(&TimelineItem::Milestone { who: who.clone(), code: code.clone() }).map(at)
            }
            Boundary::DebtCleared(debt) => entry(&TimelineItem::DebtCleared(debt.clone())).map(at),
            // An event with no end gives no month for its end, as in the projection.
            Boundary::Event { id, edge, offset_months } => {
                self.event_month(timeline, id, *edge).map(|month| near(month.saturating_add(*offset_months)))
            }
        }
    }

    /// When each person retires and dies, each entitlement starts and stops paying, each income stream starts and
    /// stops, and each annuity is bought and pays, as rows of a timeline (§11.2). An item whose dates the timeline
    /// doesn't give is left off the chart and listed in words by [`IncomeModel::undated`].
    pub fn timeline_rows(&self) -> Vec<DatedRow> {
        let Some(Ok(timeline)) = &self.timeline else { return Vec::new() };
        let entry = |wanted: &TimelineItem| timeline.entries.iter().find(|e| &e.item == wanted).map(|e| e.when);
        let mut rows = Vec::new();
        for person in self.people() {
            let mut items = Vec::new();
            if let Some(month) = entry(&TimelineItem::Retirement(person.id.clone())) {
                items.push(Dated::point(tr("Retires"), time(month), month_text(month)));
            }
            if let Some(month) = entry(&TimelineItem::Death(person.id.clone())) {
                items.push(Dated::point(tr("Life expectancy reached"), time(month), month_text(month)));
            }
            rows.push(DatedRow { label: person.name.clone(), items });
        }
        // What is paid to a person stops at their death; a survivor's share is not on this chart.
        let death = |owner: &str| self.anchor(&Boundary::AtDeath(owner.to_owned()));
        for entitlement in self.entitlements() {
            let mut items = Vec::new();
            if let Some(month) = entry(&TimelineItem::EntitlementStart(entitlement.id.clone())) {
                let stop = death(&entitlement.owner);
                items.push(Dated {
                    label: tr("Paid").to_owned(),
                    start: time(month),
                    end: stop.as_ref().map(|s| s.time),
                    when: trf(
                        "from {start} until {stop}",
                        &[
                            ("start", &month_text(month)),
                            ("stop", &stop.map_or_else(|| tr("the end of the plan").to_owned(), |s| s.words)),
                        ],
                    ),
                });
            }
            rows.push(DatedRow { label: entitlement.name.clone(), items });
        }
        for stream in self.streams() {
            let mut items = Vec::new();
            // One that ends before it starts pays nothing: no bar is drawn, and it is listed in words instead.
            if self.ends_before_start(stream) {
                rows.push(DatedRow { label: stream.name.clone(), items });
                continue;
            }
            if let Some(start) = self.anchor(&stream.start) {
                let end = self.anchor(&stream.end);
                let when = match &end {
                    Some(end) => trf("from {start} until {stop}", &[("start", &start.words), ("stop", &end.words)]),
                    None => trf("from {start}", &[("start", &start.words)]),
                };
                items.push(Dated { label: tr("Paid").to_owned(), start: start.time, end: end.map(|e| e.time), when });
            }
            rows.push(DatedRow { label: stream.name.clone(), items });
        }
        for (index, annuity) in self.annuities().iter().enumerate() {
            let mut items = Vec::new();
            if let Some(month) = entry(&TimelineItem::Annuity(index)) {
                items.push(Dated::point(tr("Bought"), time(month), month_text(month)));
                // Its income starts the month after the purchase and stops at the owner's death.
                let owner = self.accounts().iter().find(|a| a.id == annuity.from).map(|a| a.owner.clone());
                let stop = owner.and_then(|o| death(&o));
                items.push(Dated {
                    label: tr("Income").to_owned(),
                    start: time(month) + MONTH,
                    end: stop.as_ref().map(|s| s.time),
                    when: trf(
                        "from the month after {month} until {stop}",
                        &[
                            ("month", &month_text(month)),
                            ("stop", &stop.map_or_else(|| tr("the end of the plan").to_owned(), |s| s.words)),
                        ],
                    ),
                });
            }
            rows.push(DatedRow { label: self.annuity_name(annuity), items });
        }
        rows
    }

    /// The items the timeline can't place, each in words with why.
    pub fn undated(&self) -> Vec<String> {
        let backwards: Vec<String> =
            self.streams().into_iter().filter(|s| self.ends_before_start(s)).map(|s| s.name.clone()).collect();
        let mut out: Vec<String> = self
            .timeline_rows()
            .into_iter()
            .filter(|row| row.items.is_empty() && !backwards.contains(&row.label))
            .map(|row| trf("{item}: no date within the plan", &[("item", &row.label)]))
            .collect();
        out.extend(
            backwards.iter().map(|name| trf("{item}: ends before it starts, so it pays nothing", &[("item", name)])),
        );
        out
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: IncomeIntent) {
        self.refresh(shell);
        match intent {
            IncomeIntent::Select(item) => {
                if self.selected.as_ref() != Some(&item) {
                    self.selected = Some(item);
                    self.problem = None;
                    // The fields show the new item's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            IncomeIntent::OpenAddPerson => {
                self.new = Some(NewItem::Person(PersonDraft {
                    name: String::new(),
                    birth: None,
                    retirement: None,
                    life_expectancy: None,
                    pack: pack_defaults(&self.person_fields),
                }));
                self.problem = None;
            }
            IncomeIntent::OpenAddEntitlement => {
                let kind = self.kinds.first().map(|k| k.id.clone()).unwrap_or_default();
                let pack = self.kind(&kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
                let owner = self.people().first().map(|p| p.id.clone()).unwrap_or_default();
                // The decisions start unmade: none is chosen for the person.
                let policy = Map::new();
                self.new =
                    Some(NewItem::Entitlement(EntitlementDraft { name: String::new(), owner, kind, pack, policy }));
                self.problem = None;
            }
            // A task with something typed is kept when it is asked for again, as another screen's link does: what was
            // typed is not dropped (#465 review).
            IncomeIntent::OpenIncomeTask
                if self.task.as_ref().is_some_and(IncomeTask::changed)
                    || self.annuity.as_ref().is_some_and(AnnuityTask::changed) => {}
            IncomeIntent::OpenIncomeTask => {
                let draft = self.new_stream();
                let place = place_of(self.stamp.as_ref());
                self.task = Some(IncomeTask { which: None, draft: draft.clone(), start: draft, problem: None, place });
                self.annuity = None;
                self.problem = None;
            }
            IncomeIntent::ChooseIncome(which) => self.choose_income(which),
            IncomeIntent::EditIncome(draft) => {
                if let Some(task) = self.task.as_mut() {
                    task.draft = draft;
                }
            }
            IncomeIntent::ConfirmIncome => self.confirm_income(shell),
            IncomeIntent::CloseIncomeTask => {
                self.task = None;
                self.problem = None;
            }
            // As with the income task, one with something typed is kept, and so is an income task.
            IncomeIntent::OpenAnnuityTask
                if self.task.as_ref().is_some_and(IncomeTask::changed)
                    || self.annuity.as_ref().is_some_and(AnnuityTask::changed) => {}
            IncomeIntent::OpenAnnuityTask => {
                let draft = self.new_annuity();
                let place = place_of(self.stamp.as_ref());
                self.annuity = Some(AnnuityTask {
                    which: None,
                    draft: draft.clone(),
                    start: draft,
                    stored: None,
                    problem: None,
                    place,
                });
                self.task = None;
                self.problem = None;
            }
            IncomeIntent::ChooseAnnuity(which) => self.choose_annuity(which),
            IncomeIntent::EditAnnuity(draft) => {
                if let Some(task) = self.annuity.as_mut() {
                    task.draft = draft;
                }
            }
            IncomeIntent::ConfirmAnnuity => self.confirm_annuity(shell),
            IncomeIntent::CloseAnnuityTask => {
                self.annuity = None;
                self.problem = None;
            }
            IncomeIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            IncomeIntent::EditNew(draft) => self.edit_new(draft),
            IncomeIntent::Add => self.add(shell),
            IncomeIntent::UpdatePerson(person) => {
                if !self.people().contains(&person) {
                    let done = trf("Changed {name}.", &[("name", &person.name)]);
                    let household = self.household();
                    let request = args(&PutPerson { household: &household, person: &person, policy: None });
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_PERSON, request, &done);
                    self.took(outcome);
                }
            }
            IncomeIntent::SetPersonPolicy(id, policy) => {
                if self.person_policy(&id) != Some(policy) {
                    let done = trf(
                        "Changed {name}'s retirement and life expectancy in {scenario}.",
                        &[("name", &self.person_name(&id)), ("scenario", &self.scenario_name())],
                    );
                    self.set_policy(shell, PolicyKind::Person, &id, json!(policy), &done);
                }
            }
            IncomeIntent::UpdateEntitlement(entitlement) => {
                if !self.entitlements().contains(&entitlement) {
                    let done = trf("Changed {name}.", &[("name", &entitlement.name)]);
                    let household = self.household();
                    let request =
                        args(&PutEntitlement { household: &household, entitlement: &entitlement, policy: None });
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_ENTITLEMENT, request, &done);
                    self.took(outcome);
                }
            }
            IncomeIntent::SetEntitlementPolicy(id, pack) => {
                if self.entitlement_policy(&id) != pack {
                    let name = self.entitlements().iter().find(|e| e.id == id).map(|e| e.name.clone());
                    let done = trf(
                        "Changed the decisions about {name} in {scenario}.",
                        &[("name", &name.unwrap_or_else(|| id.clone())), ("scenario", &self.scenario_name())],
                    );
                    let policy = json!(EntitlementPolicyItem { pack });
                    self.set_policy(shell, PolicyKind::Entitlement, &id, policy, &done);
                }
            }
            IncomeIntent::UpdateStream(stream) => {
                if !self.streams().contains(&&stream) {
                    let done = trf("Changed the income {name}.", &[("name", &stream.name)]);
                    let (household, scenario) = (self.household(), self.scenario_id());
                    let request = args(&PutStream { household: &household, scenario: &scenario, stream: &stream });
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_STREAM, request, &done);
                    if self.took(outcome) {
                        self.say_if_backwards(shell, &stream.id);
                    }
                }
            }
            IncomeIntent::AskRemove(item) => self.ask_remove(&item),
            IncomeIntent::ConfirmRemove => self.confirm_remove(shell),
            IncomeIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// Takes the open form's new draft. A new entitlement kind starts its facts and decisions afresh: the old kind's
    /// don't fit it.
    fn edit_new(&mut self, draft: NewItem) {
        let draft = match (draft, &self.new) {
            (NewItem::Entitlement(mut next), Some(NewItem::Entitlement(old))) if next.kind != old.kind => {
                next.pack = self.kind(&next.kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
                next.policy = Map::new();
                NewItem::Entitlement(next)
            }
            (draft, _) => draft,
        };
        self.new = Some(draft);
    }

    /// Where a new income starts: no name or amount, from the start of the plan to its end, rising with prices, as pay
    /// from work, owned by the household's one person or, with two, by the household.
    fn new_stream(&self) -> StreamDraft {
        StreamDraft {
            name: String::new(),
            owner: self.only_person(),
            amount: None,
            start: Boundary::PlanStart,
            end: Boundary::PlanEnd,
            growth: Growth::Inflation { floor: None, cap: None },
            character: IncomeCharacter::Earnings.code(),
            kind: StreamKind::General,
            survivor: None,
        }
    }

    /// The draft of the current scenario's income `id`: its values as they are.
    fn stream_draft(&self, id: &str) -> Option<StreamDraft> {
        let stream = self.streams().into_iter().find(|s| s.id == id)?;
        Some(StreamDraft {
            name: stream.name.clone(),
            owner: stream.owner.clone(),
            amount: Some(stream.annual_amount),
            start: stream.start.clone(),
            end: stream.end.clone(),
            growth: stream.growth.clone(),
            character: stream.character.clone(),
            kind: stream.kind,
            survivor: stream.survivor_percentage,
        })
    }

    /// Chooses in the task the income to change, or a new one: the fields show its values, and what was typed for the
    /// one before is dropped.
    fn choose_income(&mut self, which: Option<String>) {
        let draft = match &which {
            Some(id) => self.stream_draft(id),
            None => Some(self.new_stream()),
        };
        let (Some(task), Some(draft)) = (self.task.as_mut(), draft) else { return };
        let place = task.place.clone();
        *task = IncomeTask { which, draft: draft.clone(), start: draft, problem: None, place };
        self.problem = None;
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_task(&mut self, field: TaskField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new income through `add_stream`, or saves the changes to the one chosen through
    /// `update_stream`, the commands the CLI and MCP use (AGENTS.md rule 14). On success the task closes; on a refusal
    /// it stays open with its draft, and says why.
    fn confirm_income(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan is saved into another.
        if task.place != place_of(stamp(shell).as_ref()) {
            self.refuse_task(
                TaskField::Whole,
                tr("The plan changed since this task was opened, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        }
        if task.draft.name.trim().is_empty() {
            self.refuse_task(TaskField::Name, tr("Give the income a name.").to_owned());
            return;
        }
        // The yearly amount needs a value: none is made up (rule 15).
        let Some(amount) = task.draft.amount else {
            self.refuse_task(TaskField::Amount, tr("Type the yearly amount.").to_owned());
            return;
        };
        let Some(id) = task.which.clone() else {
            if self.add_stream(shell, task.draft) {
                self.task = None;
            }
            return;
        };
        let Some(stored) = self.streams().into_iter().find(|s| s.id == id).cloned() else {
            self.refuse_task(
                TaskField::Whole,
                trf(
                    "This income is no longer in {scenario}. Choose another, or a new one.",
                    &[("scenario", &self.scenario_name())],
                ),
            );
            return;
        };
        let draft = task.draft;
        // A share continues only after the death of the one person the income belongs to.
        let survivor_percentage = draft.survivor.filter(|_| draft.owner.is_some());
        let next = StreamItem {
            name: draft.name.trim().to_owned(),
            owner: draft.owner,
            annual_amount: amount,
            start: draft.start,
            end: draft.end,
            growth: draft.growth,
            survivor_percentage,
            kind: draft.kind,
            character: draft.character,
            ..stored.clone()
        };
        if next == stored {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf("Changed the income {name}.", &[("name", &next.name)]);
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = args(&PutStream { household: &household, scenario: &scenario, stream: &next });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_STREAM, request, &done);
        if self.took(outcome) {
            self.task = None;
            self.say_if_backwards(shell, &next.id);
        }
    }

    /// The household's one person, when it has one: a new stream's owner starts there. With more, it starts at the
    /// household.
    fn only_person(&self) -> Option<String> {
        match self.people() {
            [one] => Some(one.id.clone()),
            _ => None,
        }
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// The current scenario's id.
    fn scenario_id(&self) -> String {
        self.stamp.as_ref().and_then(|(_, _, s)| s.clone()).unwrap_or_default()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &outcome.context)).collect();
                self.said.extend(outcome.announcements());
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again, so it shows only
                // what is held.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Replaces the current scenario's policy for one person or entitlement.
    fn set_policy(&mut self, shell: &mut ShellModel, kind: PolicyKind, id: &str, policy: Value, done: &str) {
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = SetPolicy { household: &household, scenario: &scenario, kind, id, policy };
        let outcome = commit(shell, self.reading.as_ref(), SET_POLICY, args(&request), done);
        self.took(outcome);
    }

    /// Replaces the current scenario's annuity purchases.
    fn set_annuities(&mut self, shell: &mut ShellModel, annuities: &[AnnuityItem], done: &str) -> bool {
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = SetAnnuities { household: &household, scenario: &scenario, annuities };
        let outcome = commit(shell, self.reading.as_ref(), SET_ANNUITY_PURCHASES, args(&request), done);
        self.took(outcome)
    }

    fn add(&mut self, shell: &mut ShellModel) {
        match self.new.clone() {
            Some(NewItem::Person(draft)) => self.add_person(shell, draft),
            Some(NewItem::Entitlement(draft)) => self.add_entitlement(shell, draft),
            None => {}
        }
    }

    /// Shows a problem the screen found itself, such as why a draft or a removal was not sent, and announces it, since
    /// nothing else does: the shell toasts only a refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Whether another person can be added: a household has one or two people.
    pub fn can_add_person(&self) -> bool {
        self.people().len() < 2
    }

    /// Whether the person shown can be removed: a household keeps at least one person.
    pub fn can_remove_person(&self) -> bool {
        self.people().len() > 1
    }

    fn add_person(&mut self, shell: &mut ShellModel, draft: PersonDraft) {
        if self.reading.is_none() {
            return;
        }
        if !self.can_add_person() {
            self.refuse(tr("A household has one or two people, so no one else can be added.").to_owned());
            return;
        }
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the person a name.").to_owned());
            return;
        }
        let Some(birth) = draft.birth else {
            self.refuse(tr("Type the date of birth.").to_owned());
            return;
        };
        // Each scenario is given their retirement and life expectancy, and none is made up (rule 15).
        let policy = match (self.has_scenarios(), draft.retirement, draft.life_expectancy) {
            (false, _, _) => None,
            (true, Some(retirement), Some(life_expectancy_age)) => {
                Some(PersonPolicyItem { retirement, life_expectancy_age })
            }
            (true, _, _) => {
                self.refuse(
                    tr("Type the retirement month and the life expectancy: each scenario is given them.").to_owned(),
                );
                return;
            }
        };
        let pack = Value::Object(draft.pack);
        let missing = missing_required(&self.person_fields, &pack);
        if !missing.is_empty() {
            self.refuse(trf("Answer {fields} before adding the person.", &[("fields", &missing.join(", "))]));
            return;
        }
        let Some(reading) = self.reading.as_ref() else { return };
        let h = &reading.household;
        let taken: Vec<&str> =
            h.people.iter().map(|p| p.id.as_str()).chain(h.dependants.iter().map(|d| d.id.as_str())).collect();
        let id = new_id(&draft.name, &taken);
        let person = PersonRow { id: id.clone(), name: draft.name.trim().to_owned(), birth, pack };
        let household = h.id.clone();
        let done = trf("Added {name}.", &[("name", &person.name)]);
        let request = args(&PutPerson { household: &household, person: &person, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_PERSON, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(Item::Person(id));
        }
    }

    fn add_entitlement(&mut self, shell: &mut ShellModel, draft: EntitlementDraft) {
        if self.reading.is_none() {
            return;
        }
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the entitlement a name.").to_owned());
            return;
        }
        // Each scenario is given the kind's decisions, and none is made up: the add waits for every required one.
        let policy = self.has_scenarios().then(|| EntitlementPolicyItem { pack: Value::Object(draft.policy.clone()) });
        if let Some(policy) = &policy {
            let missing = self.kind(&draft.kind).map(|k| missing_required(&k.policy_fields, &policy.pack));
            if let Some(missing) = missing.filter(|m| !m.is_empty()) {
                self.refuse(trf(
                    "Answer {fields} before adding the entitlement: each scenario is given these decisions.",
                    &[("fields", &missing.join(", "))],
                ));
                return;
            }
        }
        let Some(reading) = self.reading.as_ref() else { return };
        let taken: Vec<&str> = reading.household.entitlements.iter().map(|e| e.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        let entitlement = EntitlementItem {
            id: id.clone(),
            owner: draft.owner,
            name: draft.name.trim().to_owned(),
            kind: draft.kind,
            pack: Value::Object(draft.pack),
        };
        let household = reading.household.id.clone();
        let done = trf("Added {name}.", &[("name", &entitlement.name)]);
        let request =
            args(&PutEntitlement { household: &household, entitlement: &entitlement, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_ENTITLEMENT, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(Item::Entitlement(id));
        }
    }

    /// Adds a new income to the current scenario, from the task's draft, whose name and amount are checked: whether it
    /// was added.
    fn add_stream(&mut self, shell: &mut ShellModel, draft: StreamDraft) -> bool {
        let Some(amount) = draft.amount else { return false };
        let Some(scenario) = self.scenario() else {
            self.refuse_task(TaskField::Whole, tr("The household has no scenario to add the income to.").to_owned());
            return false;
        };
        let taken: Vec<&str> = scenario.streams.iter().map(|s| s.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        // A share continues only after the death of the one person the income belongs to.
        let survivor_percentage = draft.survivor.filter(|_| draft.owner.is_some());
        let stream = StreamItem {
            id: id.clone(),
            name: draft.name.trim().to_owned(),
            owner: draft.owner,
            direction: StreamDirection::Income,
            annual_amount: amount,
            start: draft.start,
            end: draft.end,
            growth: draft.growth,
            survivor_percentage,
            kind: draft.kind,
            character: draft.character,
            class: SpendingClass::Essential,
            rest: Map::new(),
        };
        let (household, scenario) = (self.household(), self.scenario_id());
        let done = trf(
            "Added the income {name} to {scenario}.",
            &[("name", &stream.name), ("scenario", &self.scenario_name())],
        );
        let request = args(&PutStream { household: &household, scenario: &scenario, stream: &stream });
        let outcome = commit(shell, self.reading.as_ref(), ADD_STREAM, request, &done);
        let added = self.took(outcome);
        if added {
            self.say_if_backwards(shell, &id);
        }
        added
    }

    /// Whether `stream` ends before it starts, as the timeline places its dates: it then pays nothing.
    pub fn ends_before_start(&self, stream: &StreamItem) -> bool {
        match (self.anchor(&stream.start), self.anchor(&stream.end)) {
            (Some(start), Some(end)) => end.month < start.month,
            _ => false,
        }
    }

    /// What becomes of `stream`'s survivor share at its owner's death, as the projection pays it (#271): only a stream
    /// being paid in the month its owner dies continues, and only to someone who outlives them.
    pub fn survivor_share(&self, stream: &StreamItem) -> SurvivorShare {
        let Some(share) = stream.survivor_percentage else { return SurvivorShare::None };
        let Some(owner) = &stream.owner else { return SurvivorShare::NoOwner(share) };
        let Some(Ok(timeline)) = &self.timeline else { return SurvivorShare::Unknown(share) };
        let death_of = |who: &str| {
            timeline.entries.iter().find_map(|e| match &e.item {
                TimelineItem::Death(id) if id == who => Some(e.when),
                _ => None,
            })
        };
        let Some(death) = death_of(owner) else { return SurvivorShare::Unknown(share) };
        let (Some(start), Some(end)) = (self.anchor(&stream.start), self.anchor(&stream.end)) else {
            return SurvivorShare::Unknown(share);
        };
        // A stream pays in the months from its start up to, not including, its end.
        let died = month_index(death);
        if !(start.month <= died && died < end.month) {
            return SurvivorShare::NotInPayment(share);
        }
        let survivor = self.people().iter().find(|p| &p.id != owner && death_of(&p.id).is_some_and(|d| d > death));
        match survivor {
            Some(person) => SurvivorShare::Continues { share, to: person.id.clone() },
            None => SurvivorShare::NoOneOutlives(share),
        }
    }

    /// What becomes of `stream`'s survivor share, in words, for a sentence about the stream.
    pub fn survivor_words(&self, stream: &StreamItem) -> String {
        let owner = stream.owner.as_deref().map(|o| self.person_name(o)).unwrap_or_default();
        let set = |share: f64, why: &str| {
            trf(
                "{share} is set to continue after {owner}'s death, but nothing will: {why}",
                &[("share", &rate_text(share)), ("owner", &owner), ("why", why)],
            )
        };
        match self.survivor_share(stream) {
            SurvivorShare::None => tr("nothing continues after the owner's death").to_owned(),
            SurvivorShare::NoOwner(share) => trf(
                "{share} is set to continue after a death, but nothing will: the income belongs to the household, not to one person",
                &[("share", &rate_text(share))],
            ),
            SurvivorShare::Continues { share, to } => trf(
                "{share} continues to {survivor} after {owner}'s death",
                &[("share", &rate_text(share)), ("survivor", &self.person_name(&to)), ("owner", &owner)],
            ),
            SurvivorShare::NotInPayment(share) => set(share, tr("the income is not being paid in the month they die")),
            SurvivorShare::NoOneOutlives(share) => set(share, tr("no one in the plan outlives them")),
            SurvivorShare::Unknown(share) => trf(
                "{share} continues after {owner}'s death to whoever outlives them, if the income is being paid in the month they die",
                &[("share", &rate_text(share)), ("owner", &owner)],
            ),
        }
    }

    /// After a change to the stream `id` was made, says on the screen if the stream now ends before it starts: the
    /// change was taken, but the income pays nothing (rule 15).
    fn say_if_backwards(&mut self, shell: &mut ShellModel, id: &str) {
        self.refresh(shell);
        let backwards = self
            .streams()
            .into_iter()
            .find(|s| s.id == id)
            .filter(|s| self.ends_before_start(s))
            .map(|s| s.name.clone());
        if let Some(name) = backwards {
            self.refuse(trf(
                "{name} ends before it starts, so it pays nothing. Change when it starts or ends.",
                &[("name", &name)],
            ));
        }
    }

    /// The owner of account `id`, when the household has it.
    fn account_owner(&self, id: &str) -> Option<String> {
        self.accounts().iter().find(|a| a.id == id).map(|a| a.owner.clone())
    }

    /// Where a new annuity purchase starts: from the household's first pension, owned by its owner, bought at their
    /// retirement, with a share of the pot whose value and rate are still to be typed, its income level, and any
    /// tax-free share taken first.
    fn new_annuity(&self) -> AnnuityDraft {
        let from = self.pension_accounts().first().map(|a| a.id.clone());
        let owner = from
            .as_deref()
            .and_then(|id| self.account_owner(id))
            .or_else(|| self.people().first().map(|p| p.id.clone()));
        let when =
            from.as_deref().and_then(|id| self.account_owner(id)).map_or(Boundary::PlanStart, Boundary::AtRetirement);
        AnnuityDraft {
            owner,
            from,
            when,
            share: true,
            amount: None,
            tax_free_first: true,
            rate: None,
            escalation: EscalationKind::Level,
            escalation_rate: None,
            survivor: None,
            survivor_share: None,
            guarantee_years: None,
        }
    }

    /// The draft of `annuity`: its values as they are, owned by its pot's owner.
    fn annuity_draft(&self, annuity: &AnnuityItem) -> AnnuityDraft {
        let (share, amount) = match annuity.amount {
            AnnuityAmount::Share(v) => (true, v),
            AnnuityAmount::Fixed(v) => (false, v),
        };
        let escalation_rate = match annuity.escalation {
            Escalation::Fixed(rate) => Some(rate),
            Escalation::Level | Escalation::Inflation => None,
        };
        AnnuityDraft {
            owner: self.account_owner(&annuity.from),
            from: Some(annuity.from.clone()),
            when: annuity.when.clone(),
            share,
            amount: Some(amount),
            tax_free_first: annuity.tax_free_first,
            rate: Some(annuity.rate),
            escalation: EscalationKind::of(annuity.escalation),
            escalation_rate,
            survivor: annuity.survivor.as_ref().map(|(who, _)| who.clone()),
            survivor_share: annuity.survivor.as_ref().map(|(_, share)| *share),
            guarantee_years: annuity.guarantee_years,
        }
    }

    /// Chooses in the annuity task the purchase to change, or a new one: the fields show its values, and what was
    /// typed for the one before is dropped.
    fn choose_annuity(&mut self, which: Option<usize>) {
        let stored = which.and_then(|index| self.annuities().get(index).cloned());
        let draft = match (&which, &stored) {
            (Some(_), Some(annuity)) => self.annuity_draft(annuity),
            (Some(_), None) => return,
            (None, _) => self.new_annuity(),
        };
        let Some(task) = self.annuity.as_mut() else { return };
        let place = task.place.clone();
        *task = AnnuityTask { which, draft: draft.clone(), start: draft, stored, problem: None, place };
        self.problem = None;
    }

    /// Refuses the annuity task's confirm: says why beside `field`, and announces it (rule 21).
    fn refuse_annuity(&mut self, field: AnnuityField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.annuity.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// The purchase `draft` describes, or the field that still needs a value and why: no value is made up (rule 15).
    fn annuity_of(draft: &AnnuityDraft) -> Result<AnnuityItem, (AnnuityField, String)> {
        let Some(from) = draft.from.clone() else {
            return Err((AnnuityField::Whole, tr("Choose the pension the annuity is bought from.").to_owned()));
        };
        let Some(amount) = draft.amount else {
            return Err((AnnuityField::Amount, tr("Type how much of the pot is used.").to_owned()));
        };
        let Some(rate) = draft.rate else {
            return Err((AnnuityField::Rate, tr("Type the annuity rate.").to_owned()));
        };
        let escalation = match (draft.escalation, draft.escalation_rate) {
            (EscalationKind::Level, _) => Escalation::Level,
            (EscalationKind::Inflation, _) => Escalation::Inflation,
            (EscalationKind::Fixed, Some(rate)) => Escalation::Fixed(rate),
            (EscalationKind::Fixed, None) => {
                return Err((AnnuityField::Rise, tr("Type the yearly rate the income rises by.").to_owned()));
            }
        };
        let survivor = match (&draft.survivor, draft.survivor_share) {
            (None, _) => None,
            (Some(who), Some(share)) => Some((who.clone(), share)),
            (Some(_), None) => {
                return Err((
                    AnnuityField::Share,
                    tr("Type the share that continues after the owner's death.").to_owned(),
                ));
            }
        };
        Ok(AnnuityItem {
            from,
            when: draft.when.clone(),
            amount: if draft.share { AnnuityAmount::Share(amount) } else { AnnuityAmount::Fixed(amount) },
            tax_free_first: draft.tax_free_first,
            rate,
            escalation,
            survivor,
            guarantee_years: draft.guarantee_years,
        })
    }

    /// Confirms the annuity task: adds the new purchase to the current scenario, or puts the changed one in its place,
    /// through `set_annuity_purchases`, the command the CLI and MCP use (AGENTS.md rule 14). On success the task closes;
    /// on a refusal it stays open with its draft, and says why.
    fn confirm_annuity(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.annuity.clone() else { return };
        // A second guard: nothing typed in one plan is saved into another.
        if task.place != place_of(stamp(shell).as_ref()) {
            self.refuse_annuity(
                AnnuityField::Whole,
                tr("The plan changed since this task was opened, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        }
        let annuity = match Self::annuity_of(&task.draft) {
            Ok(annuity) => annuity,
            Err((field, why)) => {
                self.refuse_annuity(field, why);
                return;
            }
        };
        let mut all = self.annuities().to_vec();
        let done = match task.which {
            None => {
                let done = trf(
                    "Added the {name} to {scenario}.",
                    &[("name", &self.annuity_name(&annuity)), ("scenario", &self.scenario_name())],
                );
                all.push(annuity);
                done
            }
            Some(index) => {
                // A purchase is known by its place in the list: one that is no longer there as it was chosen is not
                // overwritten.
                if all.get(index) != task.stored.as_ref() {
                    self.refuse_annuity(
                        AnnuityField::Whole,
                        trf(
                            "This annuity purchase has changed or is no longer in {scenario}. Choose it again, or a new one.",
                            &[("scenario", &self.scenario_name())],
                        ),
                    );
                    return;
                }
                if all.get(index) == Some(&annuity) {
                    self.annuity = None;
                    self.said.push(tr("Nothing was changed.").to_owned());
                    return;
                }
                let done = trf("Changed the {name}.", &[("name", &self.annuity_name(&annuity))]);
                if let Some(slot) = all.get_mut(index) {
                    *slot = annuity;
                }
                done
            }
        };
        if self.set_annuities(shell, &all, &done) {
            self.annuity = None;
        }
    }

    /// Previews the removal of `item` in the session the screen reads (the copy, in the what-if mode), so nothing
    /// changes until it is confirmed (C5). An annuity purchase is referred to by nothing else, so its question says
    /// that nothing else changes.
    fn ask_remove(&mut self, item: &Item) {
        if let Item::Person(id) = item
            && !self.can_remove_person()
        {
            self.refuse(trf(
                "{name} is the household's only person, and a household has one or two people, so they can't be removed.",
                &[("name", &self.person_name(id))],
            ));
            return;
        }
        let Some(reading) = &self.reading else { return };
        let household = reading.household.id.clone();
        let scenario = self.scenario_id();
        let previewed = |op: &str, request: Value| {
            retirecraft_ops::call(&reading.session, op, request)
                .and_then(read::<RemovalPreview>)
                .map(|p| (p.changes, p.warnings))
        };
        let (op, id, name, preview) = match item {
            Item::Person(id) => {
                let name = self.person_name(id);
                let request = Remove { household: &household, id, confirm: false };
                (REMOVE_PERSON, id.clone(), name, previewed(REMOVE_PERSON, args(&request)))
            }
            Item::Entitlement(id) => {
                let name =
                    self.entitlements().iter().find(|e| &e.id == id).map_or_else(|| id.clone(), |e| e.name.clone());
                let request = Remove { household: &household, id, confirm: false };
                (REMOVE_ENTITLEMENT, id.clone(), name, previewed(REMOVE_ENTITLEMENT, args(&request)))
            }
            Item::Stream(id) => {
                let name =
                    self.streams().into_iter().find(|s| &s.id == id).map_or_else(|| id.clone(), |s| s.name.clone());
                let request = RemoveStream { household: &household, scenario: &scenario, id, confirm: false };
                (REMOVE_STREAM, id.clone(), name, previewed(REMOVE_STREAM, args(&request)))
            }
            Item::Annuity(index) => {
                // Nothing refers to an annuity purchase, so removing it changes nothing else.
                let Some(annuity) = self.annuities().get(*index) else { return };
                (SET_ANNUITY_PURCHASES, index.to_string(), self.annuity_name(annuity), Ok((Vec::new(), Vec::new())))
            }
        };
        match preview {
            Ok((changes, warnings)) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal = PendingRemoval::of(op, &id, &name, &changes, &warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some(removal);
                self.problem = None;
            }
            Err(error) => {
                self.refuse(trf(
                    "{name} can't be removed: {message} ({code})",
                    &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    fn confirm_remove(&mut self, shell: &mut ShellModel) {
        let Some(removal) = self.removal.take() else { return };
        let (household, scenario) = (self.household(), self.scenario_id());
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let removed = match removal.op {
            REMOVE_STREAM => {
                let request =
                    RemoveStream { household: &household, scenario: &scenario, id: &removal.id, confirm: true };
                let outcome = commit(shell, self.reading.as_ref(), REMOVE_STREAM, args(&request), &done);
                self.took(outcome)
            }
            SET_ANNUITY_PURCHASES => {
                let Ok(index) = removal.id.parse::<usize>() else { return };
                let mut all = self.annuities().to_vec();
                if index >= all.len() {
                    return;
                }
                all.remove(index);
                self.set_annuities(shell, &all, &done)
            }
            op => {
                let request = Remove { household: &household, id: &removal.id, confirm: true };
                let outcome = commit(shell, self.reading.as_ref(), op, args(&request), &done);
                self.took(outcome)
            }
        };
        if removed {
            // An income or a purchase removed from its task closes the task: there is nothing left to change.
            if removal.op == REMOVE_STREAM && self.task.as_ref().and_then(|t| t.which.as_deref()) == Some(&removal.id) {
                self.task = None;
            }
            let chosen = self.annuity.as_ref().and_then(|t| t.which).map(|index| index.to_string());
            if removal.op == SET_ANNUITY_PURCHASES && chosen.as_deref() == Some(removal.id.as_str()) {
                self.annuity = None;
            }
            self.selected = None;
        }
    }
}

/// What an income's character means, in words: what the pack taxes it as.
pub fn character_words(character: IncomeCharacter) -> &'static str {
    match character {
        IncomeCharacter::Earnings => tr("Pay from work"),
        IncomeCharacter::StatePension => tr("A state pension or similar public benefit"),
        IncomeCharacter::DefinedBenefit => tr("A defined-benefit pension"),
        IncomeCharacter::Annuity => tr("Annuity income"),
        IncomeCharacter::PensionTaxable => tr("The taxable part of a pension withdrawal"),
        IncomeCharacter::PensionTaxFree => tr("The tax-free part of a pension withdrawal"),
        IncomeCharacter::Interest => tr("Interest"),
        IncomeCharacter::Dividends => tr("Dividends"),
        IncomeCharacter::RealisedGain => tr("A gain on investments"),
        IncomeCharacter::PropertyGain => tr("A gain on a property sale"),
        IncomeCharacter::Rental => tr("Rent, net of costs"),
        IncomeCharacter::Windfall => tr("An inheritance or gift"),
        IncomeCharacter::TaxFree => tr("Income that is free of tax"),
    }
}
