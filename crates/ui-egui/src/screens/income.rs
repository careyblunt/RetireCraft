//! The Income screen's view model (docs/07 §11.2 "Income", §11.7 C1): the scenario's income streams and annuity
//! purchases, and a timeline of when each starts and stops, the household's entitlements' income among them. Plain
//! Rust: no egui. The view turns what the user does into an [`IncomeIntent`], and [`IncomeModel::apply`] carries it out
//! through the shell's one command path (C4, C5).
//!
//! The screen is a hub (docs/ui-style-guide.md, #455, #459), with nothing chosen on it: an income is added or changed
//! in its task, which holds an [`IncomeTask`] draft, an annuity purchase in its own, which holds an [`AnnuityTask`]
//! draft (#456), and a pension income, the household's entitlements and the plan's pensions paying a fixed yearly
//! amount, in "Add or change a pension income" ([`super::pension_task`], #572). None changes anything until it is
//! confirmed, through the same commands the CLI and MCP use. Whatever pays a yearly amount is entered here, and
//! whatever has a balance on Assets and debts (the lead's ruling on #570).
//!
//! People are changed on Households and their dates in a plan on Plans (#457); the screen names no country's benefit
//! or allowance.

use super::common::{
    Dated, DatedRow, Names, Outcome, PendingRemoval, Reading, Stamp, boundary_words, commit, new_id, people_names,
    read_household, scenario_names, stamp, warning_text,
};
use super::data::{
    AccountItem, AnnuityAmount, AnnuityItem, Boundary, EntitlementItem, EntitlementSpec, Escalation, EventEdge,
    EventEndData, EventsResult, Growth, IncomeCharacter, Kinds, ListEvents, MilestoneData, MilestonesResult,
    OfHousehold, OfScenario, PersonRow, PutStream, RemovalPreview, Remove, RemoveStream, Role, ScenarioItem,
    SetAnnuities, SpendingClass, StreamDirection, StreamItem, StreamKind, TimelineItem, TimelineResult, Who, args,
};
use super::income_run::{PurchaseRow, PurchasesRun};
use super::pension_income;
use super::pension_task::{PensionIntent, PensionItem, PensionTask, is_fixed_pension};
use super::task::TaskPlace;
use crate::format::{label_text, money, month_text, rate as rate_text};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::overview::month_of;
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::edit::{LIST_KINDS, REMOVE_ENTITLEMENT};
use retirecraft_ops::events::LIST_EVENTS;
use retirecraft_ops::queries::{LIST_MILESTONES, LIST_TIMELINE};
use retirecraft_ops::scenarios::{ADD_STREAM, REMOVE_STREAM, SET_ANNUITY_PURCHASES, UPDATE_STREAM};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// An item a removal is asked for: an income, an annuity purchase or a pension income of the pack's kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// An income stream of the current scenario, by id: a pension paying a fixed yearly amount among them.
    Stream(String),
    /// An annuity purchase of the current scenario, by its place in the scenario's list.
    Annuity(usize),
    /// A pension income of the pack's kind: one of the household's entitlements, by id (#572).
    Entitlement(String),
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
    /// Why a link to the pension task found this one holding something typed and kept it, said at its top (#573).
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to (docs/ui-style-guide.md §4).
    place: TaskPlace,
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
    /// Why a link to the pension task found this one holding something typed and kept it, said at its top (#573).
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
}

impl AnnuityTask {
    /// Whether the draft differs from the purchase chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.differs(&self.draft)
    }

    /// Whether `draft` differs from the purchase chosen, or from where a new one starts, in what would be saved: a
    /// share typed for a survivor then dropped, or a rate for a rise then made level, is not a change (#466 review).
    pub fn differs(&self, draft: &AnnuityDraft) -> bool {
        match (annuity_of(draft), annuity_of(&self.start)) {
            (Ok(now), Ok(was)) => now != was,
            _ => saved_part(draft) != saved_part(&self.start),
        }
    }

    /// The purchase as it was when it was chosen; `None` for a new one.
    pub fn stored(&self) -> Option<&AnnuityItem> {
        self.stored.as_ref()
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
            return Err((AnnuityField::Share, tr("Type the share that continues after the owner's death.").to_owned()));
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

/// `draft` without what no purchase would keep: a survivor's share with no survivor, a rise's rate for a rise that is
/// not fixed.
fn saved_part(draft: &AnnuityDraft) -> AnnuityDraft {
    let mut kept = draft.clone();
    if kept.survivor.is_none() {
        kept.survivor_share = None;
    }
    if kept.escalation != EscalationKind::Fixed {
        kept.escalation_rate = None;
    }
    kept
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
    /// Something asked of the "Add or change a pension income" task (#572).
    Pension(PensionIntent),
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
    /// Where the shell was when it was last read: what a task opened now belongs to.
    pub(super) place: TaskPlace,
    pub(super) reading: Option<Reading>,
    milestones: Vec<MilestoneData>,
    /// The events on in the current scenario, by id and name: those a date can follow.
    events: Vec<(String, String)>,
    /// The shared events the current scenario switches off, by id and name: a date already set to one is still named.
    off_events: Vec<(String, String)>,
    /// Each event's start and end as stored, by id, to undo the timeline's cut of its span to the plan.
    event_dates: BTreeMap<String, (Boundary, Option<EventEndData>)>,
    timeline: Option<Result<TimelineResult, String>>,
    error: Option<String>,
    /// The "Add or change an income" task, while it is open.
    pub(super) task: Option<IncomeTask>,
    /// The "Add or change an annuity purchase" task, while it is open. At most one task is open.
    pub(super) annuity: Option<AnnuityTask>,
    /// The "Add or change a pension income" task, while it is open (#572).
    pub(super) pension: Option<PensionTask>,
    /// How many times the pension task's draft has started afresh.
    pub(super) pension_serial: u64,
    /// The pack's pension-income kinds: its entitlement kinds.
    pub(super) pension_kinds: Vec<EntitlementSpec>,
    /// Why the pack's kinds could not be read, while it stands.
    pub(super) kinds_problem: Option<String>,
    pub(super) removal: Option<PendingRemoval>,
    pub(super) problem: Option<String>,
    warnings: Vec<Said>,
    pub(super) said: Vec<String>,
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
    /// Whether a task open here holds something typed that is not confirmed, and still belongs where the shell is
    /// now (#417).
    pub fn typed_at(&self, shell: &ShellModel) -> bool {
        self.place == TaskPlace::of(shell) && self.typed()
    }

    /// Reads the household, the pack's person fields, and the current scenario's timeline again
    /// when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        let here = TaskPlace::of(shell);
        if now.is_none() || (now == self.stamp && here == self.place) {
            return;
        }
        // A question asked about another scenario's income or purchase is not this one's to answer.
        let scenario_of = |stamp: &Option<Stamp>| stamp.as_ref().and_then(|(_, _, s)| s.clone());
        if scenario_of(&now) != scenario_of(&self.stamp) {
            self.removal = None;
        }
        // A task belongs to the household, the plan and the what-if mode it was opened in: once any is another, it
        // closes, and what was typed for it is not saved into the other (#465 review, #468).
        let open = match (&self.task, &self.annuity, &self.pension) {
            (Some(task), _, _) => Some((&task.place, task.changed())),
            (None, Some(task), _) => Some((&task.place, task.changed())),
            (None, None, Some(task)) => Some((task.place(), task.changed())),
            (None, None, None) => None,
        };
        if let Some(said) = open.and_then(|(place, typed)| place.closes(&here, typed)) {
            self.said.push(said.to_owned());
            self.task = None;
            self.annuity = None;
            self.pension = None;
        }
        self.stamp = now;
        self.place = here;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                let id = reading.household.id.clone();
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
                // The pack's pension-income kinds, for the pension task: without them it offers only a pension paying
                // a fixed yearly amount, and says why, so a failure here is not the screen's error.
                let kinds = retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &id }))
                    .and_then(read::<Kinds>);
                match kinds {
                    Ok(kinds) => {
                        self.pension_kinds = kinds.entitlement_kinds;
                        self.kinds_problem = None;
                    }
                    Err(error) => {
                        self.pension_kinds = Vec::new();
                        self.kinds_problem = Some(trf(
                            "The pack's pension-income kinds could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ));
                    }
                }
                self.reading = Some(reading);
                self.error = None;
                self.close_pension_if_changed_elsewhere();
                // A purchase has no id: the task knows it by its place in the list, so once that place holds another
                // purchase, or none, the task closes, and nothing is saved or removed in its place (#466 review).
                if let Some(task) = &self.annuity
                    && task.which.is_some()
                    && !self.chosen_purchase_holds(task)
                {
                    let said = if task.changed() {
                        tr(
                            "This annuity purchase was changed elsewhere, so its task was closed, and what was typed was not saved.",
                        )
                    } else {
                        tr("This annuity purchase was changed elsewhere, so its task was closed.")
                    };
                    self.said.push(said.to_owned());
                    self.annuity = None;
                    self.removal = None;
                }
                // A new purchase opened with no pension to buy from, untouched since: once a pension is added, as its
                // link offers, the task starts afresh from it (#466 re-review).
                if self.annuity.as_ref().is_some_and(|t| t.which.is_none() && t.draft.from.is_none() && !t.changed())
                    && !self.pension_accounts().is_empty()
                {
                    let draft = self.new_annuity();
                    if let Some(task) = self.annuity.as_mut() {
                        task.draft = draft.clone();
                        task.start = draft;
                    }
                }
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

    /// The household's entitlements, whose income the timeline shows: its pension incomes of the pack's kinds, entered
    /// in the pension task (#572).
    pub fn entitlements(&self) -> &[EntitlementItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.entitlements.as_slice())
    }

    /// The current scenario, as read.
    pub fn scenario(&self) -> Option<&ScenarioItem> {
        let id = self.stamp.as_ref().and_then(|(_, _, scenario)| scenario.as_deref())?;
        self.reading.as_ref()?.household.scenarios.iter().find(|s| s.id == id)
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

    /// The current scenario's incomes that "Add or change an income" holds: every income stream but the pensions paying
    /// a fixed yearly amount, which "Add or change a pension income" holds (#572).
    pub fn income_streams(&self) -> Vec<&StreamItem> {
        self.streams().into_iter().filter(|s| !is_fixed_pension(s)).collect()
    }

    /// The current scenario's annuity purchases.
    pub fn annuities(&self) -> &[AnnuityItem] {
        self.scenario().map_or(&[], |s| s.annuities.as_slice())
    }

    /// The household's accounts.
    pub fn accounts(&self) -> &[AccountItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.accounts.as_slice())
    }

    /// Whether the household's pack lets an annuity purchase take its tax-free share first (#626).
    pub fn annuity_tax_free_share(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.household.annuity_tax_free_share)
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
        let backwards: Vec<&StreamItem> =
            self.income_streams().into_iter().filter(|s| self.ends_before_start(s)).collect();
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

    /// An annuity purchase in words: the account it is bought from and when.
    pub fn annuity_name(&self, annuity: &AnnuityItem) -> String {
        trf(
            "Annuity from {account}, bought at {when}",
            &[
                ("account", &self.account_name(&annuity.from)),
                ("when", &boundary_words(&annuity.when, &self.point_names())),
            ],
        )
    }

    /// The name of the current plan's purchase at `index`, unique in the plan: its [`IncomeModel::annuity_name`], with
    /// its place among those of the same name when another has it too, so no two are named alike (#466 review).
    pub fn purchase_name(&self, index: usize) -> String {
        self.purchase_name_in(self.annuities(), index)
    }

    /// [`IncomeModel::purchase_name`] of the purchase at `index` of `list`: a list about to be saved, so what is said
    /// of a change names the purchase as the plan will.
    fn purchase_name_in(&self, list: &[AnnuityItem], index: usize) -> String {
        let Some(annuity) = list.get(index) else { return String::new() };
        let name = self.annuity_name(annuity);
        let same: Vec<usize> =
            (0..list.len()).filter(|i| list.get(*i).is_some_and(|a| self.annuity_name(a) == name)).collect();
        match same.iter().position(|i| *i == index) {
            Some(at) if same.len() > 1 => trf("{name} ({n})", &[("name", &name), ("n", &(at + 1).to_string())]),
            _ => name,
        }
    }

    /// Whether the purchase `task` changes is still in its place in the current plan's list as it was chosen.
    fn chosen_purchase_holds(&self, task: &AnnuityTask) -> bool {
        task.which.is_some_and(|index| self.annuities().get(index) == task.stored.as_ref())
    }

    /// Whether the purchase at `index` may be removed: the annuity task has it chosen, and it is still as it was
    /// chosen there.
    fn may_remove_purchase(&self, index: usize) -> bool {
        self.annuity.as_ref().is_some_and(|task| task.which == Some(index) && self.chosen_purchase_holds(task))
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
            rows.push(DatedRow { label: self.purchase_name(index), items });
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
            // The pension task with something typed is kept over a link to the income task, and says why (#572).
            IncomeIntent::OpenIncomeTask if self.pension.as_ref().is_some_and(PensionTask::changed) => {
                self.keep_pension();
            }
            // A task with something typed is kept when it is asked for again, as another screen's link does: what was
            // typed is not dropped (#465 review).
            IncomeIntent::OpenIncomeTask if self.typed() => {}
            IncomeIntent::OpenIncomeTask => {
                let draft = self.new_stream();
                let place = self.place.clone();
                self.close_other_tasks();
                self.task = Some(IncomeTask {
                    which: None,
                    draft: draft.clone(),
                    start: draft,
                    problem: None,
                    kept: None,
                    place,
                });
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
            // As with the income task, one with something typed is kept, and so is any other task.
            IncomeIntent::OpenAnnuityTask if self.typed() => {}
            IncomeIntent::OpenAnnuityTask => {
                let draft = self.new_annuity();
                let place = self.place.clone();
                self.close_other_tasks();
                self.annuity = Some(AnnuityTask {
                    which: None,
                    draft: draft.clone(),
                    start: draft,
                    stored: None,
                    problem: None,
                    kept: None,
                    place,
                });
                self.problem = None;
            }
            IncomeIntent::Pension(intent) => self.apply_pension(shell, intent),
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
            IncomeIntent::AskRemove(item) => self.ask_remove(&item),
            IncomeIntent::ConfirmRemove => self.confirm_remove(shell),
            IncomeIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// Whether a task open holds something typed: another task asked for then opens nothing over it.
    pub(super) fn typed(&self) -> bool {
        self.task.as_ref().is_some_and(IncomeTask::changed)
            || self.annuity.as_ref().is_some_and(AnnuityTask::changed)
            || self.pension.as_ref().is_some_and(PensionTask::changed)
    }

    /// Closes every task, with nothing typed in any: one task is open at a time, and another is opening.
    pub(super) fn close_other_tasks(&mut self) {
        self.task = None;
        self.annuity = None;
        self.pension = None;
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

    /// The draft of the current scenario's income `id`, one the income task holds: its values as they are.
    fn stream_draft(&self, id: &str) -> Option<StreamDraft> {
        self.income_streams().into_iter().find(|s| s.id == id).map(stream_draft_of)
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
        *task = IncomeTask { which, draft: draft.clone(), start: draft, problem: None, kept: None, place };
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
        // A second guard: nothing typed in one plan, or mode, is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_task(TaskField::Whole, why.to_owned());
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
        let Some(stored) = self.income_streams().into_iter().find(|s| s.id == id).cloned() else {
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
    pub(super) fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// The current scenario's id.
    pub(super) fn scenario_id(&self) -> String {
        self.stamp.as_ref().and_then(|(_, _, s)| s.clone()).unwrap_or_default()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    pub(super) fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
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

    /// Replaces the current scenario's annuity purchases.
    fn set_annuities(&mut self, shell: &mut ShellModel, annuities: &[AnnuityItem], done: &str) -> bool {
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = SetAnnuities { household: &household, scenario: &scenario, annuities };
        let outcome = commit(shell, self.reading.as_ref(), SET_ANNUITY_PURCHASES, args(&request), done);
        self.took(outcome)
    }

    /// Shows a problem the screen found itself, such as why a draft or a removal was not sent, and announces it, since
    /// nothing else does: the shell toasts only a refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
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
    pub(super) fn say_if_backwards(&mut self, shell: &mut ShellModel, id: &str) {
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
            tax_free_first: self.annuity_tax_free_share(),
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
            // Where the pack has no share the form cannot show the flag, so the draft drops it; the rest still saves.
            tax_free_first: annuity.tax_free_first && self.annuity_tax_free_share(),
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
        *task = AnnuityTask { which, draft: draft.clone(), start: draft, stored, problem: None, kept: None, place };
        self.problem = None;
    }

    /// Refuses the annuity task's confirm: says why beside `field`, and announces it (rule 21).
    fn refuse_annuity(&mut self, field: AnnuityField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.annuity.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the annuity task: adds the new purchase to the current scenario, or puts the changed one in its place,
    /// through `set_annuity_purchases`, the command the CLI and MCP use (AGENTS.md rule 14). On success the task closes;
    /// on a refusal it stays open with its draft, and says why.
    fn confirm_annuity(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.annuity.clone() else { return };
        // A second guard: nothing typed in one plan, or mode, is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_annuity(AnnuityField::Whole, why.to_owned());
            return;
        }
        let annuity = match annuity_of(&task.draft) {
            Ok(annuity) => annuity,
            Err((field, why)) => {
                self.refuse_annuity(field, why);
                return;
            }
        };
        let mut all = self.annuities().to_vec();
        let done = match task.which {
            None => {
                all.push(annuity);
                let name = self.purchase_name_in(&all, all.len().saturating_sub(1));
                trf("Added the {name} to {scenario}.", &[("name", &name), ("scenario", &self.scenario_name())])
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
                if let Some(slot) = all.get_mut(index) {
                    *slot = annuity;
                }
                trf("Changed the {name}.", &[("name", &self.purchase_name_in(&all, index))])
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
        if let Item::Annuity(index) = item
            && !self.may_remove_purchase(*index)
        {
            self.refuse(tr("This annuity purchase was changed elsewhere, so nothing was removed.").to_owned());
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
            Item::Stream(id) => {
                // A pension paying a fixed yearly amount is named as its task names it.
                let fixed = PensionItem::Fixed(id.clone());
                let name = match self.streams().into_iter().find(|s| &s.id == id) {
                    Some(stream) if is_fixed_pension(stream) => self.pension_name(&fixed),
                    Some(stream) => stream.name.clone(),
                    None => id.clone(),
                };
                let request = RemoveStream { household: &household, scenario: &scenario, id, confirm: false };
                (REMOVE_STREAM, id.clone(), name, previewed(REMOVE_STREAM, args(&request)))
            }
            Item::Entitlement(id) => {
                let name = self.pension_name(&PensionItem::Pack(id.clone()));
                match pension_income::preview_removal(reading, id, &name) {
                    Ok(mut removal) => {
                        self.asked += 1;
                        removal.serial = self.asked;
                        self.removal = Some(removal);
                        self.problem = None;
                    }
                    Err(error) => self.refuse(trf(
                        "{name} can't be removed: {message} ({code})",
                        &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
                    )),
                }
                return;
            }
            Item::Annuity(index) => {
                // Nothing refers to an annuity purchase, so removing it changes nothing else.
                if *index >= self.annuities().len() {
                    return;
                }
                (SET_ANNUITY_PURCHASES, index.to_string(), self.purchase_name(*index), Ok((Vec::new(), Vec::new())))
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
            REMOVE_ENTITLEMENT => {
                let outcome = pension_income::remove(shell, self.reading.as_ref(), &household, &removal);
                self.took(outcome)
            }
            REMOVE_STREAM => {
                let request =
                    RemoveStream { household: &household, scenario: &scenario, id: &removal.id, confirm: true };
                let outcome = commit(shell, self.reading.as_ref(), REMOVE_STREAM, args(&request), &done);
                self.took(outcome)
            }
            SET_ANNUITY_PURCHASES => {
                let Ok(index) = removal.id.parse::<usize>() else { return };
                // A second guard: the place asked about still holds the purchase chosen.
                if !self.may_remove_purchase(index) {
                    self.refuse(tr("This annuity purchase was changed elsewhere, so nothing was removed.").to_owned());
                    return;
                }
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
            // A pension income removed from its task closes the task: there is nothing left to change (#572).
            match removal.op {
                REMOVE_ENTITLEMENT => self.pension_removed(&PensionItem::Pack(removal.id.clone())),
                REMOVE_STREAM => self.pension_removed(&PensionItem::Fixed(removal.id.clone())),
                _ => {}
            }
            // An income or a purchase removed from its task closes the task: there is nothing left to change.
            if removal.op == REMOVE_STREAM && self.task.as_ref().and_then(|t| t.which.as_deref()) == Some(&removal.id) {
                self.task = None;
            }
            let chosen = self.annuity.as_ref().and_then(|t| t.which).map(|index| index.to_string());
            if removal.op == SET_ANNUITY_PURCHASES && chosen.as_deref() == Some(removal.id.as_str()) {
                self.annuity = None;
            }
        }
    }
}

/// The draft of income stream `stream`: its values as they are.
pub(super) fn stream_draft_of(stream: &StreamItem) -> StreamDraft {
    StreamDraft {
        name: stream.name.clone(),
        owner: stream.owner.clone(),
        amount: Some(stream.annual_amount),
        start: stream.start.clone(),
        end: stream.end.clone(),
        growth: stream.growth.clone(),
        character: stream.character.clone(),
        kind: stream.kind,
        survivor: stream.survivor_percentage,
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
