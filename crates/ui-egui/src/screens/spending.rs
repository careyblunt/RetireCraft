//! The Spending screen's view model (docs/07 §11.2 "Spending", §7.9, §11.7 C1): the current scenario's expenses,
//! grouped as essential or discretionary, and its spending rule. Plain Rust: no egui. The view turns what the user does
//! into a [`SpendingIntent`], and [`SpendingModel::apply`] carries it out through the shell's one command path (C4,
//! C5). The run that shows the rule's cuts and the sustainable spending is the shell's ([`super::spending_run`]). An
//! expense is added, changed or removed in the "Add or change an expense" task ([`super::expense_task`], #501): the
//! screen keeps no selection of its own. The run's settings are changed in the "Change the sustainable spending search"
//! task ([`super::search_task`], #503).
//!
//! **The rule's editor.** A guardrail needs its trigger, release and cut, and a stepped restore its step. A change that
//! leaves one of them without a value, such as turning the rule on or switching what it measures (whose values mean
//! something else under the other measure), is held on the screen until each is typed, and only then committed: no
//! value is made up (rule 15). The rule is one the user sets; the screen never suggests one (R17, §7.9).

use super::common::{Names, boundary_words, scenario_names, warning_text};
use super::common::{Outcome, PendingRemoval, Reading, Stamp, commit, people_names, read_household, stamp};
use super::data::{
    Boundary, GuardrailMeasureItem, PersonRow, RemovalPreview, RemoveStream, RestoreItem, ScenarioItem,
    SetSpendingRule, SpendingClass, SpendingRuleItem, StreamDirection, StreamItem, args,
};
use super::expense_task::{ExpenseDraft, ExpenseTask};
use super::search_task::{SearchIntent, SearchTask};
use super::task::TaskPlace;
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::scenarios::{REMOVE_STREAM, SET_SPENDING_RULE};
use std::collections::BTreeMap;

/// Whether the scenario has a spending rule, as the editor's first choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// No rule: nothing is ever cut.
    None,
    /// A guardrail.
    Guardrail,
}

/// What a guardrail measures, as a choice: [`GuardrailMeasureItem`] without its `until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureKind {
    /// The portfolio against the scenario's single path.
    PlannedPath,
    /// The withdrawal rate against its rate at the reference point.
    WithdrawalRate,
}

/// How cut spending returns, as a choice: [`RestoreItem`] without its step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreKind {
    /// At once.
    AtOnce,
    /// In steps.
    InSteps,
}

/// The rule as its editor holds it: each value that has one, and `None` for each that waits to be typed.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleDraft {
    /// Whether there is a rule.
    pub kind: RuleKind,
    /// What it measures.
    pub measure: MeasureKind,
    /// The withdrawal-rate measure's end, as set; the editor keeps it.
    pub until: Option<Boundary>,
    /// The value past which spending is cut.
    pub trigger: Option<f64>,
    /// The value past which it is restored.
    pub release: Option<f64>,
    /// The cut, as a share of discretionary spending.
    pub cut: Option<f64>,
    /// How it is restored.
    pub restore: RestoreKind,
    /// The share of the cut given back each tax year, for a stepped restore.
    pub step: Option<f64>,
}

impl RuleDraft {
    /// The draft of `rule` as it is set.
    pub fn of(rule: &SpendingRuleItem) -> RuleDraft {
        match rule {
            SpendingRuleItem::None => RuleDraft {
                kind: RuleKind::None,
                measure: MeasureKind::PlannedPath,
                until: None,
                trigger: None,
                release: None,
                cut: None,
                restore: RestoreKind::AtOnce,
                step: None,
            },
            SpendingRuleItem::Guardrail { measure, trigger, release, cut, restore } => {
                let (measure, until) = match measure {
                    GuardrailMeasureItem::PlannedPath => (MeasureKind::PlannedPath, None),
                    GuardrailMeasureItem::WithdrawalRate { until } => (MeasureKind::WithdrawalRate, until.clone()),
                };
                let (restore, step) = match restore {
                    RestoreItem::AtOnce => (RestoreKind::AtOnce, None),
                    RestoreItem::InSteps(step) => (RestoreKind::InSteps, Some(*step)),
                };
                RuleDraft {
                    kind: RuleKind::Guardrail,
                    measure,
                    until,
                    trigger: Some(*trigger),
                    release: Some(*release),
                    cut: Some(*cut),
                    restore,
                    step,
                }
            }
        }
    }

    /// The rule the draft describes, once every value it needs is typed.
    pub fn rule(&self) -> Option<SpendingRuleItem> {
        if self.kind == RuleKind::None {
            return Some(SpendingRuleItem::None);
        }
        let restore = match self.restore {
            RestoreKind::AtOnce => RestoreItem::AtOnce,
            RestoreKind::InSteps => RestoreItem::InSteps(self.step?),
        };
        let measure = match self.measure {
            MeasureKind::PlannedPath => GuardrailMeasureItem::PlannedPath,
            MeasureKind::WithdrawalRate => GuardrailMeasureItem::WithdrawalRate { until: self.until.clone() },
        };
        Some(SpendingRuleItem::Guardrail {
            measure,
            trigger: self.trigger?,
            release: self.release?,
            cut: self.cut?,
            restore,
        })
    }

    /// The values the rule still needs, in words.
    pub fn missing(&self) -> Vec<&'static str> {
        if self.kind == RuleKind::None {
            return Vec::new();
        }
        let mut missing = Vec::new();
        if self.trigger.is_none() {
            missing.push(trigger_label(self.measure));
        }
        if self.release.is_none() {
            missing.push(release_label(self.measure));
        }
        if self.cut.is_none() {
            missing.push(tr("Cut to discretionary spending"));
        }
        if self.restore == RestoreKind::InSteps && self.step.is_none() {
            missing.push(tr("Given back each tax year"));
        }
        missing
    }

    /// Why the core would set the rule aside, when its release is on the wrong side of its trigger for what it
    /// measures: the portfolio against the plan falls when things go badly, so it is released at or above the
    /// trigger; the withdrawal rate rises, so it is released at or below it.
    pub fn wrong_side(&self) -> Option<&'static str> {
        let (RuleKind::Guardrail, Some(trigger), Some(release)) = (self.kind, self.trigger, self.release) else {
            return None;
        };
        match self.measure {
            MeasureKind::PlannedPath if release < trigger => Some(tr(
                "The release has to be at or above the trigger when the rule measures the portfolio against the plan, or the rule would not act. Nothing was changed.",
            )),
            MeasureKind::WithdrawalRate if release > trigger => Some(tr(
                "The release has to be at or below the trigger when the rule measures the withdrawal rate, or the rule would not act. Nothing was changed.",
            )),
            _ => None,
        }
    }

    /// The end the rule would drop if committed as it stands: one set under the withdrawal rate, held through a switch
    /// to the portfolio against the plan, which has no end. An end at the plan's end drops nothing: the rule applies
    /// to the end of the plan either way.
    pub fn dropped_until(&self) -> Option<&Boundary> {
        match (self.kind, self.measure, &self.until) {
            (_, _, Some(Boundary::PlanEnd)) => None,
            (RuleKind::Guardrail, MeasureKind::PlannedPath, until) => until.as_ref(),
            _ => None,
        }
    }

    /// What the held notice says: the values still to type.
    pub fn held_text(&self) -> Option<String> {
        let missing = self.missing();
        (!missing.is_empty()).then(|| {
            trf(
                "Type {fields}: the rule changes once each is typed. Until then the rule in force stays as it was.",
                &[("fields", &missing.join(", "))],
            )
        })
    }
}

/// The trigger's label under `measure`: what passing it means.
pub fn trigger_label(measure: MeasureKind) -> &'static str {
    match measure {
        MeasureKind::PlannedPath => tr("Cut when the portfolio falls below this share of the plan"),
        MeasureKind::WithdrawalRate => {
            tr("Cut when the withdrawal rate rises above this share of its rate at the first retirement")
        }
    }
}

/// The release's label under `measure`.
pub fn release_label(measure: MeasureKind) -> &'static str {
    match measure {
        MeasureKind::PlannedPath => tr("Restore when the portfolio is back above this share of the plan"),
        MeasureKind::WithdrawalRate => {
            tr("Restore when the withdrawal rate is back below this share of its rate at the first retirement")
        }
    }
}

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
    /// The rule's editor changed: committed once complete, held until then.
    EditRule(RuleDraft),
    /// Something asked of the "Change the sustainable spending search" task (#503).
    Search(SearchIntent),
}

/// The Spending screen's state.
#[derive(Default)]
pub struct SpendingModel {
    stamp: Option<Stamp>,
    /// Where the shell was when it was last read: what a task opened now belongs to.
    pub(super) place: TaskPlace,
    pub(super) reading: Option<Reading>,
    error: Option<String>,
    /// The "Add or change an expense" task, while it is open ([`super::expense_task`]).
    pub(super) task: Option<ExpenseTask>,
    /// The "Change the sustainable spending search" task, while it is open ([`super::search_task`]).
    pub(super) search: Option<SearchTask>,
    /// How many times the search task has opened.
    pub(super) search_serial: u64,
    removal: Option<PendingRemoval>,
    /// The rule's editor, while a change waits for a value.
    rule: Option<RuleDraft>,
    pub(super) problem: Option<String>,
    warnings: Vec<Said>,
    pub(super) said: Vec<String>,
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
}

impl SpendingModel {
    /// Reads the household again when the shell has changed since it was last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        self.close_search_if_moved(shell);
        let now = stamp(shell);
        let here = TaskPlace::of(shell);
        if now.is_none() || (now == self.stamp && here == self.place) {
            return;
        }
        // A question asked, or a rule held, of another scenario is not this one's.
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
        self.stamp = now;
        self.place = here;
        self.revision += 1;
        // The editor shows the rule in force again.
        self.rule = None;
        match read_household(shell) {
            Ok(reading) => {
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

    /// The current scenario's spending rule.
    pub fn rule(&self) -> SpendingRuleItem {
        self.scenario().map(|s| s.spending_rule.clone()).unwrap_or_default()
    }

    /// The rule's editor: a change waiting for a value, else the rule in force.
    pub fn rule_draft(&self) -> RuleDraft {
        self.rule.clone().unwrap_or_else(|| RuleDraft::of(&self.rule()))
    }

    /// Whether the editor holds a change that waits for a value.
    pub fn rule_held(&self) -> bool {
        self.rule.is_some()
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
            SpendingIntent::OpenExpenseTask => {
                if self.search_gives_way() {
                    self.open_expense_task();
                }
            }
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
            SpendingIntent::EditRule(draft) => self.edit_rule(shell, draft),
            SpendingIntent::Search(intent) => self.apply_search(shell, intent),
        }
    }

    /// Takes the editor's new draft: committed when it is complete and differs from the rule in force, held while it
    /// waits for a value. A switch of what the rule measures asks for its trigger and release again: the old values
    /// mean something else under the other measure. When the rule stops applying (`until`) is held through a switch,
    /// and a rule committed under the withdrawal rate carries it, so a switch away and back keeps an end set from the
    /// command line. The portfolio against the plan has no end, so a rule committed under it drops one: the screen
    /// says so while the switch is held, before anything is committed, and again in what the commit announces.
    fn edit_rule(&mut self, shell: &mut ShellModel, mut draft: RuleDraft) {
        let before = self.rule_draft();
        if draft.kind == RuleKind::Guardrail && draft.measure != before.measure {
            if draft.trigger == before.trigger {
                draft.trigger = None;
            }
            if draft.release == before.release {
                draft.release = None;
            }
        }
        if draft.kind != before.kind || draft.measure != before.measure {
            // The fields show the draft's values, not what was typed under the other rule or measure.
            self.revision += 1;
        }
        if draft.restore == RestoreKind::AtOnce {
            draft.step = None;
        }
        let Some(rule) = draft.rule() else {
            // Said when what is still to type changes, not at each keystroke.
            let said = self.rule.as_ref().and_then(RuleDraft::held_text);
            let now = draft.held_text();
            if now != said
                && let Some(text) = now
            {
                self.said.push(text);
            }
            let warned = self.rule.as_ref().is_some_and(|held| held.dropped_until().is_some());
            if !warned && let Some(text) = self.dropped_until_text(&draft) {
                self.said.push(text);
            }
            self.rule = Some(draft);
            self.problem = None;
            return;
        };
        if let Some(why) = draft.wrong_side() {
            // The core would set the rule aside and run without it: held, and said, rather than sent (rule 15).
            self.rule = Some(draft);
            self.refuse(why.to_owned());
            return;
        }
        if rule == self.rule() {
            // Back to the rule in force: nothing waits, and nothing changes.
            self.rule = None;
            self.problem = None;
            return;
        }
        let done = match &rule {
            SpendingRuleItem::None => {
                trf("The spending rule of {scenario} is off: nothing is cut.", &[("scenario", &self.scenario_name())])
            }
            SpendingRuleItem::Guardrail { .. } => match draft.dropped_until() {
                Some(until) => trf(
                    "Changed the spending rule of {scenario}. It no longer stops applying at {when}: measured against the plan, it applies to the end of the plan.",
                    &[("scenario", &self.scenario_name()), ("when", &self.boundary_text(until))],
                ),
                None => trf("Changed the spending rule of {scenario}.", &[("scenario", &self.scenario_name())]),
            },
        };
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = args(&SetSpendingRule { household: &household, scenario: &scenario, spending_rule: &rule });
        let outcome = commit(shell, self.reading.as_ref(), SET_SPENDING_RULE, request, &done);
        if self.took(outcome) {
            self.rule = None;
        }
    }

    /// What the screen says, before anything is committed, of the end that `draft` would drop.
    pub fn dropped_until_text(&self, draft: &RuleDraft) -> Option<String> {
        let until = draft.dropped_until()?;
        Some(trf(
            "Measured against the plan, the rule has no end: once it changes, it no longer stops applying at {when} and applies to the end of the plan.",
            &[("when", &self.boundary_text(until))],
        ))
    }

    /// `boundary` in words, with the household's people by name.
    fn boundary_text(&self, boundary: &Boundary) -> String {
        boundary_words(boundary, &Names::with_people(self.names()))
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
