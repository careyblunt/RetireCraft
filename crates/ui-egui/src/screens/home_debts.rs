//! The Home and debts screen's view model (docs/07 §11.2 "Home and debts", §11.7 C1): each property's value over
//! time, each debt's schedule with its payments, interest and cleared month, drafts to record a value or a balance,
//! net worth as accounts plus property minus debts, the drafts that add, change and remove property and debts, and a
//! debt's rate steps: added, changed and removed.
//! Plain Rust: no egui. The view turns what the user does into a [`HomeDebtsIntent`], and [`HomeDebtsModel::apply`]
//! carries it out through the shell's one command path (C4, C5).
//!
//! The screen is becoming a hub (docs/ui-style-guide.md, #471): a property is added or changed in the "Add or change a
//! property" task, whose draft and confirm are in [`super::home_debts_tasks`] and change nothing until it is confirmed,
//! through the commands the CLI and MCP use (#477); a debt in the "Add or change a debt" task, in [`super::debt_task`]
//! (#478). "Record a value or balance" is in [`super::value_task`] (#479). The inline lists, forms and details stay
//! until #481 removes them.

use super::common::{
    Outcome, PendingRemoval, Reading, Recorded, Stamp, commit, new_id, owners_of, read_household, scenario_names,
    stamp, warning_text,
};
use super::data::{
    DebtItem, DebtKind, DebtObservation, DebtSchedule, FieldSet, Growth, Kinds, OfDebt, OfHousehold, PropertyItem,
    PropertyUse, PutDebt, PutProperty, RateStep, RecordDebt, RecordValue, RemovalPreview, Remove, Repayment,
    ValueObservation, args, empty_object,
};
use super::debt_task::{DebtTask, DebtTaskDraft};
use super::fields::pack_defaults;
use super::home_debts_tasks::{PropertyTask, PropertyTaskDraft};
use super::task::TaskPlace;
use super::value_task::{ValueIntent, ValueTask};
use crate::format::{money, month_text, rate_trimmed};
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::edit::LIST_KINDS;
use retirecraft_ops::facts::{
    ADD_LIABILITY, ADD_PROPERTY, RECORD_DEBT_BALANCE, RECORD_PROPERTY_VALUE, REMOVE_LIABILITY, REMOVE_PROPERTY,
    UPDATE_LIABILITY, UPDATE_PROPERTY,
};
use retirecraft_ops::queries::DEBT_SCHEDULE;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Net worth from the latest amount recorded for each item: accounts plus property minus debts (docs/07 §5.7).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NetWorth {
    /// Every account's latest balance.
    pub accounts: f64,
    /// Every property's latest value.
    pub property: f64,
    /// Every debt's latest balance.
    pub debts: f64,
    /// Accounts plus property minus debts.
    pub net: f64,
    /// Whether any account, property or debt has an amount recorded: with none, there is no net worth to show.
    pub recorded: bool,
}

/// How a new debt is repaid, as its form offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepaymentKind {
    /// A fixed monthly payment.
    Payment,
    /// Cleared by a month.
    Term,
    /// Interest only, the balance due at a month.
    InterestOnly,
}

/// A new debt, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct DebtDraft {
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: DebtKind,
    /// Its owner, or `None` for every person in equal shares.
    pub owner: Option<String>,
    /// What is owed.
    pub balance: Option<f64>,
    /// The month of that balance.
    pub as_of: Month,
    /// The yearly interest rate, as a fraction.
    pub rate: f64,
    /// How it is repaid.
    pub repayment: RepaymentKind,
    /// The monthly payment, for a fixed payment.
    pub monthly: Option<f64>,
    /// The month it ends, for a term or interest only.
    pub ends: Month,
    /// The property it is secured on.
    pub secured_on: Option<String>,
}

/// A new property, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyDraft {
    /// Its name.
    pub name: String,
    /// What it is used as.
    pub usage: PropertyUse,
    /// Its owner, or `None` for every person in equal shares.
    pub owner: Option<String>,
    /// Its value.
    pub value: Option<f64>,
    /// The month of that value.
    pub as_of: Month,
    /// The pack's property facts.
    pub pack: Map<String, Value>,
    /// How its value grows.
    pub growth: Growth,
    /// What it cost, for the tax on a sale.
    pub cost_basis: Option<f64>,
}

/// A rate step to add to the debt shown, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct RateDraft {
    /// The month it applies from.
    pub from: Month,
    /// The yearly rate, as a fraction, once typed.
    pub rate: Option<f64>,
}

/// An amount to record for a month: a property's value or a debt's balance.
#[derive(Clone, Debug, PartialEq)]
pub struct AmountDraft {
    /// The month.
    pub as_of: Month,
    /// The amount.
    pub amount: Option<f64>,
}

/// What the screen shows in detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A property, by id.
    Property(String),
    /// A debt, by id.
    Debt(String),
}

/// Something the user asked of the Home and debts screen.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeDebtsIntent {
    /// Show a property or a debt.
    Select(Item),
    /// Open the form for a new property.
    OpenAddProperty,
    /// Open the form for a new debt.
    OpenAddDebt,
    /// Close the open form, dropping its draft.
    CloseAdd,
    /// The new property's draft changed.
    EditNewProperty(PropertyDraft),
    /// The new debt's draft changed.
    EditNewDebt(DebtDraft),
    /// Add the new property.
    AddProperty,
    /// Add the new debt.
    AddDebt,
    /// A setting of the property shown was committed: the whole property as it is to be.
    UpdateProperty(PropertyItem),
    /// A setting of the debt shown was committed: the whole debt as it is to be.
    UpdateDebt(DebtItem),
    /// The draft of an amount to record changed.
    EditAmount(AmountDraft),
    /// Record the drafted amount on the item shown.
    Record,
    /// The draft of a rate step to add to the debt shown changed.
    EditRateDraft(RateDraft),
    /// Add the drafted rate step to the debt shown: its first, when it has none.
    AddRateStep,
    /// Change a rate step of the debt shown: the step as it is, and as it is to be.
    ChangeRateStep(RateStep, RateStep),
    /// Ask to remove a rate step of the debt shown: what it changes first.
    AskRemoveRateStep(RateStep),
    /// Ask to remove an item: its preview first. The item shown, or the property chosen in its task.
    AskRemove(Item),
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
    /// Open the "Add or change a property" task, on a new one.
    OpenPropertyTask,
    /// Choose in the task the property to change, by its id, or `None` for a new one: its fields show its values.
    ChooseProperty(Option<String>),
    /// The task's draft changed.
    EditPropertyTask(PropertyTaskDraft),
    /// Confirm the task: add the new property, or save the changes to the one chosen.
    ConfirmPropertyTask,
    /// Close the task, dropping its draft.
    ClosePropertyTask,
    /// Whether the task's growth is switched to a fixed yearly rate whose rate is not yet typed.
    HoldPropertyRate(bool),
    /// Open the "Add or change a debt" task, on a new one.
    OpenDebtTask,
    /// Choose in the debt task the debt to change, by its id, or `None` for a new one: its fields show its values.
    ChooseDebt(Option<String>),
    /// The debt task's draft changed.
    EditDebtTask(DebtTaskDraft),
    /// Add a later rate to the debt task's draft, with no month or rate.
    AddDebtStep,
    /// Take the later rate of the debt task's draft with this key off it.
    RemoveDebtStep(u64),
    /// Confirm the debt task: add the new debt, or save the changes to the one chosen.
    ConfirmDebtTask,
    /// Close the debt task, dropping its draft.
    CloseDebtTask,
    /// Something asked of the "Record a value or balance" task (#479).
    Value(ValueIntent),
}

/// One calendar year of a debt's schedule.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleYear {
    /// The year.
    pub year: i32,
    /// The payments made in it, a balance paid in full at the end included.
    pub payments: f64,
    /// The interest charged in it.
    pub interest: f64,
    /// What is owed at its end.
    pub balance: f64,
}

/// A debt's schedule as the screen shows it, or why there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum Schedule {
    /// The schedule by its own terms.
    Ready(DebtSchedule),
    /// Why it could not be worked out, in words.
    Failed(String),
}

/// The form open for a new item.
#[derive(Clone, Debug, PartialEq)]
pub enum NewItem {
    /// A property.
    Property(PropertyDraft),
    /// A debt.
    Debt(DebtDraft),
}

/// The Home and debts screen's state.
#[derive(Default)]
pub struct HomeDebtsModel {
    stamp: Option<Stamp>,
    pub(super) reading: Option<Reading>,
    property_fields: FieldSet,
    schedules: BTreeMap<String, Schedule>,
    error: Option<String>,
    pub(super) selected: Option<Item>,
    new: Option<NewItem>,
    pub(super) amount: Option<AmountDraft>,
    pub(super) removal: Option<PendingRemoval>,
    /// The rate step the removal waiting for its confirmation takes off the debt shown, when it is one.
    step_removal: Option<RateStep>,
    rate: Option<RateDraft>,
    pub(super) problem: Option<String>,
    warnings: Vec<Said>,
    pub(super) said: Vec<String>,
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
    /// Where the shell was when it was last read: what a task opened now belongs to.
    pub(super) shell_at: TaskPlace,
    /// The "Add or change a property" task, while it is open.
    pub(super) property_task: Option<PropertyTask>,
    /// The "Add or change a debt" task, while it is open.
    pub(super) debt_task: Option<DebtTask>,
    /// How many times a task's draft has started afresh.
    pub(super) task_serial: u64,
    /// The "Record a value or balance" task, while it is open (#479).
    pub(super) value_task: Option<ValueTask>,
    /// How many times its fields have started afresh.
    pub(super) value_serial: u64,
}

impl HomeDebtsModel {
    /// Reads the household, and each debt's schedule in the current scenario, again when the shell has changed since
    /// they were last read.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        let here = TaskPlace::of(shell);
        if now.is_none() || (now == self.stamp && here == self.shell_at) {
            return;
        }
        // A task belongs to the household, the plan and the what-if mode it was opened in: once any is another, it
        // closes, and what was typed for it is saved into neither (docs/ui-style-guide.md §4).
        if let Some(said) = self.property_task.as_ref().and_then(|task| task.closes(&here)) {
            self.said.push(said.to_owned());
            self.property_task = None;
            self.removal = None;
            self.step_removal = None;
        }
        if let Some(said) = self.debt_task.as_ref().and_then(|task| task.closes(&here)) {
            self.said.push(said.to_owned());
            self.debt_task = None;
            self.removal = None;
            self.step_removal = None;
        }
        self.close_value_task_moved(&here);
        self.shell_at = here;
        self.stamp = now;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                let id = reading.household.id.clone();
                let kinds = retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &id }))
                    .and_then(read::<Kinds>);
                // Without the pack's property fields no property can be added or shown with its facts: said, not
                // hidden.
                let kinds_error = match kinds {
                    Ok(kinds) => {
                        self.property_fields = FieldSet { fields: kinds.property_fields };
                        None
                    }
                    Err(error) => {
                        self.property_fields = FieldSet::default();
                        Some(trf(
                            "The pack's property fields could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ))
                    }
                };
                self.schedules = BTreeMap::new();
                let mut found = Vec::new();
                if let Some(scenario) = shell.scenario().map(str::to_owned) {
                    for debt in &reading.household.liabilities {
                        let request = OfDebt { household: &id, scenario: &scenario, liability: &debt.id };
                        let schedule = match retirecraft_ops::call(&reading.session, DEBT_SCHEDULE, args(&request))
                            .and_then(read::<DebtSchedule>)
                        {
                            Ok(schedule) => {
                                found.extend(schedule.warnings.iter().map(super::common::shell_warning));
                                Schedule::Ready(schedule)
                            }
                            Err(error) => Schedule::Failed(trf(
                                "The schedule could not be worked out: {message} ({code})",
                                &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                            )),
                        };
                        self.schedules.insert(debt.id.clone(), schedule);
                    }
                    // The schedules' warnings go into the shell's store, under their run (C8).
                    shell.put_warnings(&format!("{DEBT_SCHEDULE}/{id}/{scenario}"), found);
                }
                let exists = |item: &Item| match item {
                    Item::Property(p) => reading.household.properties.iter().any(|x| &x.id == p),
                    Item::Debt(d) => reading.household.liabilities.iter().any(|x| &x.id == d),
                };
                if !self.selected.as_ref().is_some_and(exists) {
                    self.selected = reading
                        .household
                        .properties
                        .first()
                        .map(|p| Item::Property(p.id.clone()))
                        .or_else(|| reading.household.liabilities.first().map(|d| Item::Debt(d.id.clone())));
                    self.amount = None;
                    self.rate = None;
                }
                self.reading = Some(reading);
                self.error = kinds_error;
                // The property chosen in the task changed or went elsewhere, as by Undo: the task closes, so its confirm
                // does not undo that change.
                let chosen = self.property_task.as_ref().and_then(|t| t.which.clone());
                let now = chosen.and_then(|id| self.properties().iter().find(|p| p.id == id).cloned());
                if let Some(said) = self.property_task.as_ref().and_then(|t| t.changed_elsewhere(now.as_ref())) {
                    self.said.push(said.to_owned());
                    self.property_task = None;
                    self.removal = None;
                }
                // So does the debt task, once the debt chosen in it is held otherwise in what the task changes: a
                // balance recorded elsewhere leaves it open (#478).
                let chosen = self.debt_task.as_ref().and_then(|t| t.which.clone());
                let now = chosen.and_then(|id| self.debts().iter().find(|d| d.id == id).cloned());
                if let Some(said) = self.debt_task.as_ref().and_then(|t| t.changed_elsewhere(now.as_ref())) {
                    self.said.push(said.to_owned());
                    self.debt_task = None;
                    self.removal = None;
                }
                self.close_value_task_if_gone();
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

    /// Why the household could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's property.
    pub fn properties(&self) -> &[PropertyItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.properties.as_slice())
    }

    /// The household's debts.
    pub fn debts(&self) -> &[DebtItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.liabilities.as_slice())
    }

    /// The pack's property facts.
    pub fn property_fields(&self) -> &FieldSet {
        &self.property_fields
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The item shown.
    pub fn selected(&self) -> Option<&Item> {
        self.selected.as_ref()
    }

    /// The property shown.
    pub fn selected_property(&self) -> Option<&PropertyItem> {
        let Some(Item::Property(id)) = &self.selected else { return None };
        self.properties().iter().find(|p| &p.id == id)
    }

    /// The debt shown.
    pub fn selected_debt(&self) -> Option<&DebtItem> {
        let Some(Item::Debt(id)) = &self.selected else { return None };
        self.debts().iter().find(|d| &d.id == id)
    }

    /// The schedule of debt `id` in the current scenario.
    pub fn schedule(&self, id: &str) -> Option<&Schedule> {
        self.schedules.get(id)
    }

    /// The form open for a new item.
    pub fn new_item(&self) -> Option<&NewItem> {
        self.new.as_ref()
    }

    /// The draft of an amount to record on the item shown.
    pub fn amount_draft(&self) -> AmountDraft {
        self.amount.clone().unwrap_or_else(|| AmountDraft { as_of: self.as_of(), amount: None })
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// The rate step the removal waiting for its confirmation takes off the debt shown, when it is one.
    pub fn step_removal(&self) -> Option<&RateStep> {
        self.step_removal.as_ref()
    }

    /// The draft of a rate step to add to the debt shown: from a year after its last step, or from its latest balance
    /// when it has none, with no rate until one is typed.
    pub fn rate_draft(&self) -> RateDraft {
        if let Some(draft) = &self.rate {
            return draft.clone();
        }
        let debt = self.selected_debt();
        let from = match debt.and_then(|d| d.rate.iter().map(|s| s.from).max()) {
            Some(last) => Month { year: last.year + 1, month: last.month },
            None => debt.and_then(|d| d.latest()).map_or_else(|| self.as_of(), |o| o.as_of),
        };
        RateDraft { from, rate: None }
    }

    /// The owners of an item two people share, the first person holding `first`: a share of none or all is one owner
    /// in full. With one person, that person in full.
    pub fn shares(&self, first: f64) -> Vec<(String, f64)> {
        let people: Vec<&str> = self
            .reading
            .as_ref()
            .map(|r| r.household.people.iter().map(|p| p.id.as_str()).collect())
            .unwrap_or_default();
        match people.as_slice() {
            [_, b, ..] if first <= 0.0 => vec![((*b).to_owned(), 1.0)],
            [a, _, ..] if first >= 1.0 => vec![((*a).to_owned(), 1.0)],
            [a, b, ..] => vec![((*a).to_owned(), first), ((*b).to_owned(), 1.0 - first)],
            [a] => vec![((*a).to_owned(), 1.0)],
            [] => Vec::new(),
        }
    }

    /// A problem with a draft, while it stands.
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

    /// The month the household's facts describe.
    pub(super) fn as_of(&self) -> Month {
        self.reading.as_ref().map_or(Month { year: 2000, month: 1 }, |r| r.household.as_of)
    }

    /// Net worth from the latest amount recorded for each account, property and debt.
    pub fn net_worth(&self) -> NetWorth {
        let Some(reading) = &self.reading else { return NetWorth::default() };
        let h = &reading.household;
        let accounts: f64 = h.accounts.iter().filter_map(|a| a.latest().map(|o| o.balance)).sum();
        let property: f64 = h.properties.iter().filter_map(|p| p.latest().map(|o| o.value)).sum();
        let debts: f64 = h.liabilities.iter().filter_map(|d| d.latest().map(|o| o.balance)).sum();
        let recorded = h.accounts.iter().any(|a| a.latest().is_some())
            || h.properties.iter().any(|p| p.latest().is_some())
            || h.liabilities.iter().any(|d| d.latest().is_some());
        NetWorth { accounts, property, debts, net: accounts + property - debts, recorded }
    }

    /// Each property's recorded values, as series over the months they were recorded in.
    pub fn values(&self) -> Recorded {
        Recorded::of(
            self.properties()
                .iter()
                .map(|p| (p.name.clone(), vec![p.observations.iter().map(|o| (o.as_of, o.value)).collect()]))
                .collect(),
        )
    }

    /// Debt `id`'s schedule by calendar year.
    pub fn schedule_years(&self, id: &str) -> Vec<ScheduleYear> {
        let Some(Schedule::Ready(schedule)) = self.schedules.get(id) else { return Vec::new() };
        let mut years: Vec<ScheduleYear> = Vec::new();
        for m in &schedule.months {
            match years.last_mut() {
                Some(year) if year.year == m.month.year => {
                    year.payments += m.payment + m.balloon;
                    year.interest += m.interest;
                    year.balance = m.balance;
                }
                _ => years.push(ScheduleYear {
                    year: m.month.year,
                    payments: m.payment + m.balloon,
                    interest: m.interest,
                    balance: m.balance,
                }),
            }
        }
        years
    }

    /// A debt's repayment terms in words.
    pub fn repayment_text(&self, debt: &DebtItem) -> String {
        match &debt.repayment {
            Repayment::Payment { monthly } => trf(
                "{amount} a month until it is cleared",
                &[("amount", &money(self.currency(), *monthly, Style::Full))],
            ),
            Repayment::Term { ends } => trf("repaid in full by {month}", &[("month", &month_text(*ends))]),
            Repayment::InterestOnly { ends } => {
                trf("interest only, the balance due in {month}", &[("month", &month_text(*ends))])
            }
        }
    }

    /// A debt's kind in words.
    pub fn debt_kind_name(kind: DebtKind) -> &'static str {
        match kind {
            DebtKind::Mortgage => tr("Mortgage"),
            DebtKind::Loan => tr("Loan"),
            DebtKind::Other => tr("Other debt"),
        }
    }

    /// A property's use in words.
    pub fn usage_name(usage: PropertyUse) -> &'static str {
        match usage {
            PropertyUse::MainHome => tr("Main home"),
            PropertyUse::Other => tr("Other property"),
        }
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: HomeDebtsIntent) {
        self.refresh(shell);
        match intent {
            HomeDebtsIntent::Select(item) => {
                if self.selected.as_ref() != Some(&item) {
                    self.selected = Some(item);
                    self.amount = None;
                    self.rate = None;
                    self.problem = None;
                    // The fields show the new item's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            HomeDebtsIntent::OpenAddProperty => {
                self.new = Some(NewItem::Property(PropertyDraft {
                    name: String::new(),
                    usage: PropertyUse::MainHome,
                    owner: self.only_person(),
                    value: None,
                    as_of: self.as_of(),
                    pack: pack_defaults(&self.property_fields),
                    growth: Growth::Inflation { floor: None, cap: None },
                    cost_basis: None,
                }));
                self.problem = None;
            }
            HomeDebtsIntent::OpenAddDebt => {
                let as_of = self.as_of();
                self.new = Some(NewItem::Debt(DebtDraft {
                    name: String::new(),
                    kind: DebtKind::Mortgage,
                    owner: self.only_person(),
                    balance: None,
                    as_of,
                    rate: 0.0,
                    repayment: RepaymentKind::Term,
                    monthly: None,
                    ends: Month { year: as_of.year + 20, month: as_of.month },
                    secured_on: self.properties().first().map(|p| p.id.clone()),
                }));
                self.problem = None;
            }
            HomeDebtsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            HomeDebtsIntent::EditNewProperty(draft) => self.new = Some(NewItem::Property(draft)),
            HomeDebtsIntent::EditNewDebt(draft) => self.new = Some(NewItem::Debt(draft)),
            HomeDebtsIntent::AddProperty => self.add_property(shell),
            HomeDebtsIntent::AddDebt => self.add_debt(shell),
            HomeDebtsIntent::UpdateProperty(property) => {
                if let Some(why) = growth_refusal(&property.growth) {
                    // The fields show the growth in force again, beside the words for why the typed one was not sent.
                    self.revision += 1;
                    self.refuse(why);
                } else if !self.properties().contains(&property) {
                    let done = trf("Changed the property {name}.", &[("name", &property.name)]);
                    let household = self.household();
                    let request = PutProperty { household: &household, property: &property };
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_PROPERTY, args(&request), &done);
                    self.took(outcome);
                }
            }
            HomeDebtsIntent::UpdateDebt(debt) => {
                if !self.debts().contains(&debt) {
                    let done = trf("Changed the debt {name}.", &[("name", &debt.name)]);
                    let household = self.household();
                    let request = args(&PutDebt { household: &household, liability: &debt });
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_LIABILITY, request, &done);
                    self.took(outcome);
                }
            }
            HomeDebtsIntent::EditAmount(draft) => self.amount = Some(draft),
            HomeDebtsIntent::Record => self.record(shell),
            HomeDebtsIntent::EditRateDraft(draft) => self.rate = Some(draft),
            HomeDebtsIntent::AddRateStep => self.add_rate_step(shell),
            HomeDebtsIntent::ChangeRateStep(at, to) => self.change_rate_step(shell, &at, to),
            HomeDebtsIntent::AskRemoveRateStep(step) => self.ask_remove_rate_step(&step),
            HomeDebtsIntent::AskRemove(item) => self.ask_remove(&item),
            HomeDebtsIntent::ConfirmRemove => self.confirm_remove(shell),
            HomeDebtsIntent::CancelRemove => {
                self.step_removal = None;
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
            HomeDebtsIntent::OpenPropertyTask => self.open_property_task(),
            HomeDebtsIntent::ChooseProperty(which) => self.choose_property(which),
            HomeDebtsIntent::EditPropertyTask(draft) => self.edit_property_task(draft),
            HomeDebtsIntent::ConfirmPropertyTask => self.confirm_property_task(shell),
            HomeDebtsIntent::HoldPropertyRate(held) => self.hold_rate(held),
            HomeDebtsIntent::ClosePropertyTask => {
                self.property_task = None;
                self.problem = None;
            }
            HomeDebtsIntent::OpenDebtTask => self.open_debt_task(),
            HomeDebtsIntent::ChooseDebt(which) => self.choose_debt(which),
            HomeDebtsIntent::EditDebtTask(draft) => self.edit_debt_task(draft),
            HomeDebtsIntent::AddDebtStep => self.add_debt_step(),
            HomeDebtsIntent::RemoveDebtStep(key) => self.remove_debt_step(key),
            HomeDebtsIntent::ConfirmDebtTask => self.confirm_debt_task(shell),
            HomeDebtsIntent::CloseDebtTask => {
                self.debt_task = None;
                self.problem = None;
            }
            HomeDebtsIntent::Value(intent) => self.apply_value(shell, intent),
        }
    }

    /// The household's one person, when it has one: a new item's owner starts there. With more, it starts at every
    /// person in equal shares.
    pub(super) fn only_person(&self) -> Option<String> {
        match self.reading.as_ref().map(|r| r.household.people.as_slice()) {
            Some([one]) => Some(one.id.clone()),
            _ => None,
        }
    }

    /// The open household's id.
    pub(super) fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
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

    /// Shows why a draft or a removal was not sent, and announces it, since nothing else does: the shell toasts only a
    /// refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    fn add_property(&mut self, shell: &mut ShellModel) {
        let (Some(NewItem::Property(draft)), Some(reading)) = (self.new.clone(), self.reading.as_ref()) else {
            return;
        };
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the property a name.").to_owned());
            return;
        }
        if let Some(why) = growth_refusal(&draft.growth) {
            self.refuse(why);
            return;
        }
        let (planned, _) = reading.household.planned_ids();
        let mut taken: Vec<&str> = reading.household.properties.iter().map(|p| p.id.as_str()).collect();
        taken.extend(planned.iter().map(String::as_str));
        let id = new_id(&draft.name, &taken);
        let property = PropertyItem {
            id: id.clone(),
            name: draft.name.trim().to_owned(),
            usage: draft.usage,
            owners: owners_of(draft.owner.as_deref(), &reading.household),
            observations: draft.value.map(|value| ValueObservation { as_of: draft.as_of, value }).into_iter().collect(),
            cost_basis: draft.cost_basis,
            growth: draft.growth.clone(),
            pack: if draft.pack.is_empty() { empty_object() } else { Value::Object(draft.pack.clone()) },
            rest: Map::new(),
        };
        let household = reading.household.id.clone();
        let done = trf("Added the property {name}.", &[("name", &property.name)]);
        let request = args(&PutProperty { household: &household, property: &property });
        let outcome = commit(shell, Some(reading), ADD_PROPERTY, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(Item::Property(id));
            self.amount = None;
        }
    }

    fn add_debt(&mut self, shell: &mut ShellModel) {
        let (Some(NewItem::Debt(draft)), Some(reading)) = (self.new.clone(), self.reading.as_ref()) else { return };
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the debt a name.").to_owned());
            return;
        }
        let repayment = match draft.repayment {
            RepaymentKind::Payment => match draft.monthly {
                Some(monthly) => Repayment::Payment { monthly },
                None => {
                    self.refuse(tr("Type the monthly payment.").to_owned());
                    return;
                }
            },
            RepaymentKind::Term => Repayment::Term { ends: draft.ends },
            RepaymentKind::InterestOnly => Repayment::InterestOnly { ends: draft.ends },
        };
        let (_, planned) = reading.household.planned_ids();
        let mut taken: Vec<&str> = reading.household.liabilities.iter().map(|d| d.id.as_str()).collect();
        taken.extend(planned.iter().map(String::as_str));
        let id = new_id(&draft.name, &taken);
        let debt = DebtItem {
            id: id.clone(),
            name: draft.name.trim().to_owned(),
            kind: draft.kind,
            owners: owners_of(draft.owner.as_deref(), &reading.household),
            observations: draft
                .balance
                .map(|balance| DebtObservation { as_of: draft.as_of, balance })
                .into_iter()
                .collect(),
            rate: vec![RateStep { from: draft.as_of, annual_rate: draft.rate }],
            repayment,
            secured_on: draft.secured_on.clone(),
            rest: Map::new(),
        };
        let household = reading.household.id.clone();
        let done = trf("Added the debt {name}.", &[("name", &debt.name)]);
        let request = args(&PutDebt { household: &household, liability: &debt });
        let outcome = commit(shell, Some(reading), ADD_LIABILITY, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(Item::Debt(id));
            self.amount = None;
        }
    }

    fn record(&mut self, shell: &mut ShellModel) {
        let household = self.household();
        let draft = self.amount_draft();
        let Some(amount) = draft.amount else {
            self.refuse(tr("Type the amount to record.").to_owned());
            return;
        };
        let text = money(self.currency(), amount, Style::Full);
        let outcome = if let Some(property) = self.selected_property().cloned() {
            let done = trf(
                "Recorded a value of {amount} for {month} on {name}.",
                &[("amount", &text), ("month", &month_text(draft.as_of)), ("name", &property.name)],
            );
            let request =
                RecordValue { household: &household, property: &property.id, as_of: draft.as_of, value: amount };
            commit(shell, self.reading.as_ref(), RECORD_PROPERTY_VALUE, args(&request), &done)
        } else if let Some(debt) = self.selected_debt().cloned() {
            let done = trf(
                "Recorded a balance of {amount} for {month} on {name}.",
                &[("amount", &text), ("month", &month_text(draft.as_of)), ("name", &debt.name)],
            );
            let request =
                RecordDebt { household: &household, liability: &debt.id, as_of: draft.as_of, balance: amount };
            commit(shell, self.reading.as_ref(), RECORD_DEBT_BALANCE, args(&request), &done)
        } else {
            return;
        };
        if self.took(outcome) {
            self.amount = None;
        }
    }

    /// Previews the removal of `item` in the session the screen reads (the copy, in the what-if mode), so nothing
    /// changes until it is confirmed (C5).
    fn ask_remove(&mut self, item: &Item) {
        let Some(reading) = &self.reading else { return };
        let (op, id, name) = match item {
            // Named as the task's first question names it, "(2)" and so on telling two of one name apart.
            Item::Property(id) => {
                let found = reading.household.properties.iter().any(|p| &p.id == id);
                (REMOVE_PROPERTY, id, found.then(|| self.property_item_name(id)))
            }
            Item::Debt(id) => {
                let found = reading.household.liabilities.iter().any(|d| &d.id == id);
                (REMOVE_LIABILITY, id, found.then(|| self.debt_item_name(id)))
            }
        };
        let name = name.unwrap_or_else(|| id.clone());
        let request = Remove { household: &reading.household.id, id, confirm: false };
        let preview = retirecraft_ops::call(&reading.session, op, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal = PendingRemoval::of(op, id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some(removal);
                self.step_removal = None;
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
        if let Some(step) = self.step_removal.take() {
            self.remove_rate_step(shell, &removal, &step);
            return;
        }
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), removal.op, args(&request), &done);
        if self.took(outcome) {
            self.selected = None;
            // A property removed from its task closes the task: there is nothing left to change.
            if removal.op == REMOVE_PROPERTY
                && self.property_task.as_ref().and_then(|t| t.which.as_deref()) == Some(removal.id.as_str())
            {
                self.property_task = None;
            }
            // So does a debt removed from its task.
            if removal.op == REMOVE_LIABILITY
                && self.debt_task.as_ref().and_then(|t| t.which.as_deref()) == Some(removal.id.as_str())
            {
                self.debt_task = None;
            }
        }
    }

    /// A rate step in words: its rate and the month it applies from.
    fn step_text(step: &RateStep) -> String {
        trf("{rate} from {month}", &[("rate", &rate_trimmed(step.annual_rate, 2)), ("month", &month_text(step.from))])
    }

    /// Commits the debt shown with `steps` as its rate steps, in the order they apply, saying `done`.
    fn put_steps(&mut self, shell: &mut ShellModel, debt: &DebtItem, mut steps: Vec<RateStep>, done: &str) -> bool {
        steps.sort_by_key(|s| s.from);
        let next = DebtItem { rate: steps, ..debt.clone() };
        let household = self.household();
        let request = args(&PutDebt { household: &household, liability: &next });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_LIABILITY, request, done);
        self.took(outcome)
    }

    /// Refuses a step from a month another step of `debt` already applies from: two would leave which applies unsaid.
    fn month_taken(&mut self, debt: &DebtItem, from: Month, besides: Option<&RateStep>) -> bool {
        let Some(taken) = debt.rate.iter().find(|s| s.from == from && Some(*s) != besides) else { return false };
        // The first step's month is not shown, since its rate applies from the start: the words say so.
        let first = debt.rate.iter().map(|s| s.from).min() == Some(taken.from);
        let why = if first {
            trf(
                "No other rate of {name} can start in {month}: its first rate applies from that month. Change the first rate itself, or pick another month. Nothing was changed.",
                &[("name", &debt.name), ("month", &month_text(from))],
            )
        } else {
            trf(
                "{name} already has a rate from {month}: change that step's rate, or pick another month. Nothing was changed.",
                &[("name", &debt.name), ("month", &month_text(from))],
            )
        };
        self.refuse(why);
        true
    }

    fn add_rate_step(&mut self, shell: &mut ShellModel) {
        let Some(debt) = self.selected_debt().cloned() else { return };
        let draft = self.rate_draft();
        let Some(rate) = draft.rate else {
            self.refuse(tr("Type the yearly interest rate.").to_owned());
            return;
        };
        if self.month_taken(&debt, draft.from, None) {
            return;
        }
        let step = RateStep { from: draft.from, annual_rate: rate };
        let done = if debt.rate.is_empty() {
            trf("Set a rate of {rate} on {name}.", &[("rate", &rate_trimmed(rate, 2)), ("name", &debt.name)])
        } else {
            trf("Added a rate of {step} to {name}.", &[("step", &Self::step_text(&step)), ("name", &debt.name)])
        };
        let mut steps = debt.rate.clone();
        steps.push(step);
        if self.put_steps(shell, &debt, steps, &done) {
            self.rate = None;
        }
    }

    fn change_rate_step(&mut self, shell: &mut ShellModel, at: &RateStep, to: RateStep) {
        let Some(debt) = self.selected_debt().cloned() else { return };
        let Some(index) = debt.rate.iter().position(|s| s == at) else { return };
        if *at == to {
            return;
        }
        if self.month_taken(&debt, to.from, Some(at)) {
            // The step's fields show the month in force again, not the one refused.
            self.revision += 1;
            return;
        }
        let done = trf("Changed a rate of {name} to {step}.", &[("name", &debt.name), ("step", &Self::step_text(&to))]);
        let mut steps = debt.rate.clone();
        if let Some(slot) = steps.get_mut(index) {
            *slot = to;
        }
        self.put_steps(shell, &debt, steps, &done);
    }

    /// Asks to remove a rate step of the debt shown. No operation previews it, since it is a change to the debt: the
    /// question says which rate applies in its place, and nothing changes until it is confirmed (C5).
    fn ask_remove_rate_step(&mut self, step: &RateStep) {
        let Some(debt) = self.selected_debt().cloned() else { return };
        if !debt.rate.contains(step) {
            return;
        }
        let mut others: Vec<&RateStep> = debt.rate.iter().filter(|s| *s != step).collect();
        others.sort_by_key(|s| s.from);
        let before = others.iter().rev().find(|s| s.from < step.from);
        let change = match (before, others.first()) {
            (Some(before), _) => trf(
                "the rate of {rate} runs on from {month}",
                &[("rate", &rate_trimmed(before.annual_rate, 2)), ("month", &month_text(step.from))],
            ),
            (None, Some(next)) => {
                trf("the rate of {rate} applies from the start", &[("rate", &rate_trimmed(next.annual_rate, 2))])
            }
            (None, None) => tr("no interest is charged, as no rate is set").to_owned(),
        };
        self.asked += 1;
        self.removal = Some(PendingRemoval {
            op: UPDATE_LIABILITY,
            id: debt.id.clone(),
            name: trf("the rate of {step} on {name}", &[("step", &Self::step_text(step)), ("name", &debt.name)]),
            changes: vec![trf("{item}: {change}", &[("item", &debt.name), ("change", &change)])],
            warnings: Vec::new(),
            serial: self.asked,
        });
        self.step_removal = Some(step.clone());
        self.problem = None;
    }

    fn remove_rate_step(&mut self, shell: &mut ShellModel, removal: &PendingRemoval, step: &RateStep) {
        let Some(debt) = self.debts().iter().find(|d| d.id == removal.id).cloned() else { return };
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let steps = debt.rate.iter().filter(|s| *s != step).cloned().collect();
        self.put_steps(shell, &debt, steps, &done);
    }
}

/// Why a property's growth can't be sent, in the words of its fields: a rate of -100% or lower, or a lowest yearly
/// growth above the highest.
pub(super) fn growth_refusal(growth: &Growth) -> Option<String> {
    let too_low = |rate: f64| rate <= -1.0;
    match growth {
        Growth::Fixed(rate) if too_low(*rate) => {
            Some(tr("Yearly growth must be above -100%. Nothing was changed.").to_owned())
        }
        Growth::Inflation { floor: Some(floor), .. } if too_low(*floor) => {
            Some(tr("Lowest yearly growth must be above -100%. Nothing was changed.").to_owned())
        }
        Growth::Inflation { cap: Some(cap), .. } if too_low(*cap) => {
            Some(tr("Highest yearly growth must be above -100%. Nothing was changed.").to_owned())
        }
        Growth::Inflation { floor: Some(floor), cap: Some(cap) } if floor > cap => Some(
            tr("Lowest yearly growth is above highest yearly growth: lower it, or raise the highest. Nothing was changed.")
                .to_owned(),
        ),
        _ => None,
    }
}
