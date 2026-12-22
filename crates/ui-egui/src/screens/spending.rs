//! The Spending screen's view model (docs/07 §11.2 "Spending", §7.9, §11.7 C1): the current scenario's expenses,
//! grouped as essential or discretionary, and its spending rule. Plain Rust: no egui. The view turns what the user does
//! into a [`SpendingIntent`], and [`SpendingModel::apply`] carries it out through the shell's one command path (C4,
//! C5). The run that shows the rule's cuts and the sustainable spending is the shell's ([`super::spending_run`]). An
//! expense is added, changed or removed in the "Add or change an expense" task ([`super::expense_task`], #501): the
//! screen keeps no selection of its own. The run's settings are changed in the "Change the sustainable spending search"
//! task ([`super::search_task`], #503).
//!
//! The rule is set in the "Set the spending rule" task ([`super::rule_task`], #502). The rule is one the user sets; the
//! screen never suggests one (R17, §7.9).

use super::common::{Outcome, PendingRemoval, Reading, Stamp, commit, people_names, read_household, stamp};
use super::common::{scenario_names, warning_text};
use super::data::{
    EventsResult, ListEvents, PersonRow, RemovalPreview, RemoveStream, ScenarioItem, SpendingClass, SpendingRuleItem,
    StreamDirection, StreamItem, args,
};
use super::expense_task::{ExpenseDraft, ExpenseTask};
use super::expenses_hub::{EventSpending, Grouping, event_spending};
use super::rule_task::{RuleDraft, RuleTask};
use super::search_task::{SearchIntent, SearchTask};
use super::task::TaskPlace;
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::events::LIST_EVENTS;
use retirecraft_ops::scenarios::REMOVE_STREAM;
use std::collections::BTreeMap;

/// Something the user asked of the Spending screen.
#[derive(Clone, Debug, PartialEq)]
pub enum SpendingIntent {
    /// Open the "Add or change an expense" task, on a new one.
    OpenExpenseTask,
    /// Choose in the task the expense to change, by id, or `None` for a new one: its fields show its values.
    ChooseExpense(Option<String>),
    /// The task's draft changed.
    EditExpense(ExpenseDraft),
    /// Confirm the task: add the new expense, or save the changes to the one chosen.
    ConfirmExpense,
    /// Close the task, dropping its draft.
    CloseExpenseTask,
    /// Ask to remove an expense: its preview first.
    AskRemove(String),
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
    /// Open the "Set the spending rule" task, on the plan's rule.
    OpenRuleTask,
    /// The rule task's draft changed.
    EditRule(RuleDraft),
    /// Confirm the rule task: set the rule as its draft holds it.
    ConfirmRule,
    /// Close the rule task, dropping its draft.
    CloseRuleTask,
    /// Something asked of the "Change the sustainable spending search" task (#503).
    Search(SearchIntent),
    /// Group the Expenses hub's chart another way (#540): a way of viewing it, in the output's panel.
    GroupSpending(Grouping),
}

/// A task of the Spending screen, for one to make way for another: one shows at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskKind {
    /// "Add or change an expense".
    Expense,
    /// "Set the spending rule".
    Rule,
    /// "Change the sustainable spending search".
    Search,
}

/// The Spending screen's state.
#[derive(Default)]
pub struct SpendingModel {
    stamp: Option<Stamp>,
    /// Where the shell was when it was last read: what a task opened now belongs to.
    pub(super) place: TaskPlace,
    pub(super) reading: Option<Reading>,
    error: Option<String>,
    /// The class of the spending each event on in the current plan adds, and each event's name: what the Expenses hub's
    /// chart sorts and names an event's spending by (#508).
    pub(super) event_spending: EventSpending,
    /// Why the events could not be listed, if they could not.
    pub(super) events_error: Option<String>,
    /// The "Add or change an expense" task, while it is open ([`super::expense_task`]).
    pub(super) task: Option<ExpenseTask>,
    /// The "Change the sustainable spending search" task, while it is open ([`super::search_task`]).
    pub(super) search: Option<SearchTask>,
    /// How many times the search task has opened.
    pub(super) search_serial: u64,
    removal: Option<PendingRemoval>,
    /// The "Set the spending rule" task, while it is open ([`super::rule_task`]).
    pub(super) rule_task: Option<RuleTask>,
    pub(super) problem: Option<String>,
    warnings: Vec<Said>,
    pub(super) said: Vec<String>,
    pub(super) revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
    /// How the Expenses hub's chart groups the plan's spending (#540): the view's own, never in the household. Kept
    /// when another plan is shown, as the chart's layer switches are.
    grouping: Grouping,
}

impl SpendingModel {
    /// Whether a task open here holds something typed that is not confirmed, and still belongs where the shell is
    /// now: a task left on a screen not shown since the household or the mode changed counts for nothing (#417).
    pub fn typed_at(&self, shell: &ShellModel) -> bool {
        self.place == TaskPlace::of(shell)
            && (self.task.as_ref().is_some_and(ExpenseTask::changed)
                || self.search.as_ref().is_some_and(SearchTask::changed)
                || self.rule_task.as_ref().is_some_and(RuleTask::changed))
    }
    /// Reads the household again when the shell has changed since it was last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        self.close_search_if_moved(shell);
        let now = stamp(shell);
        let here = TaskPlace::of(shell);
        if now.is_none() || (now == self.stamp && here == self.place) {
            return;
        }
        // A question asked of another scenario is not this one's.
        let scenario_of = |stamp: &Option<Stamp>| stamp.as_ref().and_then(|(_, _, s)| s.clone());
        if scenario_of(&now) != scenario_of(&self.stamp) {
            self.removal = None;
        }
        // The task belongs to the household, the plan and the what-if mode it was opened in: once any is another, it
        // closes, and what was typed for it is not saved into the other (docs/ui-style-guide.md §4).
        if let Some(said) = self.task.as_ref().and_then(|task| task.closes(&here)) {
            self.said.push(said.to_owned());
            self.task = None;
            self.removal = None;
        }
        if let Some(said) = self.rule_task.as_ref().and_then(|task| task.closes(&here)) {
            self.said.push(said.to_owned());
            self.rule_task = None;
        }
        self.stamp = now;
        self.place = here;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                self.read_events(&reading, shell.scenario());
                self.reading = Some(reading);
                // The expense chosen in the task, changed or removed elsewhere, as by Undo: the task closes rather than
                // undo that change. A change to another expense leaves it open.
                let chosen = self.task.as_ref().and_then(|t| t.which.clone());
                let now = chosen.and_then(|id| self.expenses().into_iter().find(|s| s.id == id).cloned());
                if let Some(said) = self.task.as_ref().and_then(|task| task.changed_elsewhere(now.as_ref())) {
                    self.said.push(said.to_owned());
                    self.task = None;
                    self.removal = None;
                }
                // The rule changed elsewhere closes its task; a change to an expense leaves it open.
                self.close_rule_task_if_changed();
                self.error = None;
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

    /// Lists the events on in the current plan, for the class of the spending each adds, which the Expenses hub's chart
    /// sorts it by (#508).
    fn read_events(&mut self, reading: &Reading, scenario: Option<&str>) {
        let household = reading.household.id.as_str();
        let listed = retirecraft_ops::call(&reading.session, LIST_EVENTS, args(&ListEvents { household, scenario }))
            .and_then(read::<EventsResult>);
        (self.event_spending, self.events_error) = match listed {
            Ok(listed) => (event_spending(&listed.events), None),
            Err(error) => (
                EventSpending::default(),
                Some(trf(
                    "The plan's events could not be listed, so the spending they add is not sorted by kind: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                )),
            ),
        };
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the household could not be read.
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

    /// A person's name, or the household's when `owner` is `None`.
    pub fn owner_name(&self, owner: Option<&str>) -> String {
        match owner {
            Some(id) => self.people().iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| p.name.clone()),
            None => tr("the household").to_owned(),
        }
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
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

    /// The current scenario's expenses; its income is the Income screen's.
    pub fn expenses(&self) -> Vec<&StreamItem> {
        self.scenario()
            .map(|s| s.streams.iter().filter(|x| x.direction == StreamDirection::Expense).collect())
            .unwrap_or_default()
    }

    /// The current scenario's expenses of `class`.
    pub fn expenses_of(&self, class: SpendingClass) -> Vec<&StreamItem> {
        self.expenses().into_iter().filter(|s| s.class == class).collect()
    }

    /// How the Expenses hub's chart groups the plan's spending (#540).
    pub fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// The current scenario's spending rule.
    pub fn rule(&self) -> SpendingRuleItem {
        self.scenario().map(|s| s.spending_rule.clone()).unwrap_or_default()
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

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: SpendingIntent) {
        self.refresh(shell);
        match intent {
            SpendingIntent::OpenExpenseTask => self.open_expense_task(),
            SpendingIntent::ChooseExpense(which) => self.choose_expense(which),
            SpendingIntent::EditExpense(draft) => self.edit_expense(draft),
            SpendingIntent::ConfirmExpense => self.confirm_expense(shell),
            SpendingIntent::CloseExpenseTask => {
                self.task = None;
                self.problem = None;
            }
            SpendingIntent::AskRemove(id) => self.ask_remove(&id),
            SpendingIntent::ConfirmRemove => self.confirm_remove(shell),
            SpendingIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
            SpendingIntent::OpenRuleTask => self.open_rule_task(),
            SpendingIntent::EditRule(draft) => self.edit_rule(draft),
            SpendingIntent::ConfirmRule => self.confirm_rule(shell),
            SpendingIntent::CloseRuleTask => self.close_rule_task(),
            SpendingIntent::Search(intent) => self.apply_search(shell, intent),
            SpendingIntent::GroupSpending(grouping) => {
                if grouping != self.grouping {
                    self.grouping = grouping;
                    self.said.push(
                        match grouping {
                            Grouping::Kind => tr("Spending grouped as essential and discretionary"),
                            Grouping::Expense => tr("Spending grouped by expense"),
                        }
                        .to_owned(),
                    );
                }
            }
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

    /// Shows why a draft or an edit was not sent, and announces it, since nothing else does: the shell toasts only a
    /// refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Makes way for the task `opening`, since one task shows at a time (docs/ui-style-guide.md §4): another open with
    /// something typed is kept, what was typed with it, and says why at its top and in the live region, and `false` is
    /// returned; one with nothing typed closes.
    pub(super) fn make_way(&mut self, opening: TaskKind) -> bool {
        let then = match opening {
            TaskKind::Expense => tr("add the expense"),
            TaskKind::Rule => tr("set the rule"),
            TaskKind::Search => tr("change the search"),
        };
        if opening != TaskKind::Expense
            && let Some(task) = self.task.as_mut()
        {
            if task.changed() {
                let why = trf(
                    "Add or change an expense is still open with what was typed: save it or cancel it, then {then}.",
                    &[("then", then)],
                );
                task.kept = Some(why.clone());
                self.said.push(why);
                return false;
            }
            self.task = None;
            self.removal = None;
        }
        if opening != TaskKind::Rule && self.keep_rule_task(then) {
            return false;
        }
        if opening != TaskKind::Search
            && let Some(task) = self.search.as_mut()
        {
            if task.changed() {
                let why = trf(
                    "Change the sustainable spending search is still open with what was typed: search again or cancel it, then {then}.",
                    &[("then", then)],
                );
                task.kept = Some(why.clone());
                self.said.push(why);
                return false;
            }
            self.search = None;
        }
        true
    }

    /// Previews the removal of expense `id` in the session the screen reads (the copy, in the what-if mode), so nothing
    /// changes until it is confirmed (C5).
    fn ask_remove(&mut self, id: &str) {
        let Some(reading) = &self.reading else { return };
        let household = reading.household.id.clone();
        let scenario = self.scenario_id();
        // Named as the task's first question names it, so two expenses of one name are told apart (#512 review).
        let name = self.expense_item_name(id);
        let request = RemoveStream { household: &household, scenario: &scenario, id, confirm: false };
        let preview =
            retirecraft_ops::call(&reading.session, REMOVE_STREAM, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal =
                    PendingRemoval::of(REMOVE_STREAM, id, &name, &preview.changes, &preview.warnings, &scenarios);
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
        let request = RemoveStream { household: &household, scenario: &scenario, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), REMOVE_STREAM, args(&request), &done);
        // The expense removed from its task closes the task: there is nothing left to change.
        if self.took(outcome) && self.task.as_ref().and_then(|t| t.which.as_deref()) == Some(removal.id.as_str()) {
            self.task = None;
        }
    }
}
