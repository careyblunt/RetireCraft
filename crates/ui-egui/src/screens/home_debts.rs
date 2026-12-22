//! The Home and debts screen's view model (docs/07 §11.2 "Home and debts", §11.7 C1): net worth as accounts plus
//! property minus debts, and each debt's schedule in the current plan, which the hub's chart shows by year. Plain Rust:
//! no egui. The view turns what the user does into a [`HomeDebtsIntent`], and [`HomeDebtsModel::apply`] carries it out
//! through the shell's one command path (C4, C5).
//!
//! The screen is a hub (docs/ui-style-guide.md, #471, #481): its output, then its task tiles. A property is added or
//! changed in the "Add or change a property" task, whose draft and confirm are in [`super::home_debts_tasks`] (#477); a
//! debt in the "Add or change a debt" task, in [`super::debt_task`] (#478); and a value or a balance is recorded in
//! "Record a value or balance", in [`super::value_task`] (#479). Each changes nothing until it is confirmed, through the
//! commands the CLI and MCP use.

use super::common::{
    Outcome, PendingRemoval, Reading, Stamp, commit, read_household, scenario_names, stamp, warning_text,
};
use super::data::{
    DebtItem, DebtKind, DebtSchedule, FieldSet, Growth, Kinds, OfDebt, OfHousehold, PropertyItem, PropertyUse,
    RemovalPreview, Remove, args,
};
use super::debt_task::{DebtTask, DebtTaskDraft};
use super::home_debts_tasks::{PropertyTask, PropertyTaskDraft};
use super::task::TaskPlace;
use super::value_task::{ValueIntent, ValueTask};
use crate::format::month_text;
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_ops::edit::LIST_KINDS;
use retirecraft_ops::facts::{REMOVE_LIABILITY, REMOVE_PROPERTY};
use retirecraft_ops::queries::DEBT_SCHEDULE;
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

/// A property or a debt, by id.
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
    /// Ask to remove an item: its preview first. The property or the debt chosen in its task.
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

/// The hub's chart of what is owed on each debt at each year's end, from each debt's schedule in the current plan, and
/// what "About this chart" says of it (docs/07 §11.2, #481).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwedByYear {
    /// The calendar years charted, oldest first.
    pub years: Vec<i32>,
    /// Each debt with a schedule: its name, "(2)" and so on telling two of one name apart, and what is owed at the end
    /// of each year, none once it is cleared.
    pub series: Vec<(String, Vec<f64>)>,
    /// What the fold says of each debt: when it is cleared, or that it is not within the plan.
    pub notes: Vec<String>,
    /// Each debt left off the chart for having no schedule, and why: counted outside the fold (rule 15).
    pub failed: Vec<String>,
    /// Whether a schedule leaves out the overpayments that events make.
    pub own_terms: bool,
    /// The month the last debt on the chart is cleared in, when every debt on it is cleared within the plan.
    pub all_cleared: Option<Month>,
    /// How many debts are not cleared within the plan.
    pub uncleared: usize,
    /// Whether there is no plan to work the schedules out in.
    pub no_plan: bool,
}

/// The Home and debts screen's state.
#[derive(Default)]
pub struct HomeDebtsModel {
    stamp: Option<Stamp>,
    pub(super) reading: Option<Reading>,
    property_fields: FieldSet,
    schedules: BTreeMap<String, Schedule>,
    /// Whether the household was read with a plan to work the schedules out in.
    planned: bool,
    error: Option<String>,
    pub(super) removal: Option<PendingRemoval>,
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
    /// Whether a task open here holds something typed that is not confirmed, and still belongs where the shell is
    /// now: a task left on a screen not shown since the household or the mode changed counts for nothing (#417).
    pub fn typed_at(&self, shell: &ShellModel) -> bool {
        self.shell_at == TaskPlace::of(shell)
            && (self.property_task.as_ref().is_some_and(PropertyTask::changed)
                || self.debt_task.as_ref().is_some_and(DebtTask::changed)
                || self.value_task.as_ref().is_some_and(ValueTask::changed))
    }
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
        }
        if let Some(said) = self.debt_task.as_ref().and_then(|task| task.closes(&here)) {
            self.said.push(said.to_owned());
            self.debt_task = None;
            self.removal = None;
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
                self.planned = shell.scenario().is_some();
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

    /// The schedule of debt `id` in the current scenario.
    pub fn schedule(&self, id: &str) -> Option<&Schedule> {
        self.schedules.get(id)
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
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
            HomeDebtsIntent::AskRemove(item) => self.ask_remove(&item),
            HomeDebtsIntent::ConfirmRemove => self.confirm_remove(shell),
            HomeDebtsIntent::CancelRemove => {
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
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), removal.op, args(&request), &done);
        if self.took(outcome) {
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

    /// What is owed on each debt at each year's end, from each debt's schedule in the current plan, for the hub's chart,
    /// with what its fold says of each debt (#481).
    pub fn owed_by_year(&self) -> OwedByYear {
        let mut owed = OwedByYear { no_plan: !self.planned && !self.debts().is_empty(), ..OwedByYear::default() };
        let mut charted: Vec<(String, Vec<ScheduleYear>)> = Vec::new();
        let mut last_cleared: Option<Month> = None;
        for debt in self.debts() {
            let name = self.debt_item_name(&debt.id);
            match self.schedule(&debt.id) {
                Some(Schedule::Ready(schedule)) => {
                    match schedule.cleared {
                        Some(month) => {
                            owed.notes.push(trf(
                                "{name} is cleared in {month}.",
                                &[("name", &name), ("month", &month_text(month))],
                            ));
                            last_cleared = last_cleared.max(Some(month));
                        }
                        None => {
                            owed.uncleared += 1;
                            owed.notes.push(trf("{name} is not cleared within the plan.", &[("name", &name)]));
                        }
                    }
                    owed.own_terms |= !schedule.overpayments_included;
                    charted.push((name, self.schedule_years(&debt.id)));
                }
                Some(Schedule::Failed(why)) => owed.failed.push(trf(
                    "{name} has no schedule, so it is not on the chart. {why}",
                    &[("name", &name), ("why", why)],
                )),
                None => {}
            }
        }
        let mut years: Vec<i32> = charted.iter().flat_map(|(_, ys)| ys.iter().map(|y| y.year)).collect();
        years.sort_unstable();
        years.dedup();
        owed.series = charted
            .into_iter()
            .map(|(name, ys)| {
                let values = years.iter().map(|year| ys.iter().find(|y| y.year == *year).map_or(0.0, |y| y.balance));
                (name, values.collect())
            })
            .collect();
        owed.years = years;
        owed.all_cleared = if !owed.series.is_empty() && owed.uncleared == 0 { last_cleared } else { None };
        owed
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
