//! The Withdrawals screen's view model (docs/07 §11.2 "Withdrawals", §7.4, §7.8, §11.7 C1): the current scenario's
//! drawdown policy with its phases and targets, its conversions when the pack allows any, and what the Cash flow run says
//! was drawn from each account and converted each year. Plain Rust: no egui. The view turns what the user does into a
//! [`WithdrawalsIntent`], and [`WithdrawalsModel::apply`] carries it out through the shell's one command path (C4).
//!
//! **Whole policies.** `set_drawdown` and `set_conversions` replace the scenario's whole policy, so every change the
//! editor makes is the whole policy as it is to be, sent as one edit.
//!
//! **What is drawn.** The chart of which accounts are drawn each year, and the amounts converted and the extra tax they
//! cause, are read from the shell's Cash flow run ([`super::cash_flow::CashFlowRun`]): the single path's `explain_year`
//! of every tax year. A conversion the projection sets aside, with a warning, is said to be set aside, not shown as if
//! it ran (R15).

use super::cash_flow::{CashFlowRun, Landed};
use super::common::{Names, Outcome, Reading, Stamp, commit, new_id, read_household, stamp, warning_text};
use super::data::{
    Boundary, ConversionData, ConversionPairData, ConversionRuleData, DrawdownData, Growth, KindSpec, Kinds,
    MilestoneData, MilestonesResult, OfHousehold, OfScenario, PackListsOf, PairsResult, PhaseData, PhaseRuleData,
    PhaseStartData, ScenarioItem, SetConversions, SetDrawdown, TargetData, TargetsResult, args,
};
use crate::format::label_text;
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::edit::LIST_KINDS;
use retirecraft_ops::pack_lists::{LIST_CONVERSION_PAIRS, LIST_TARGETS};
use retirecraft_ops::queries::LIST_MILESTONES;
use retirecraft_ops::scenarios::{SET_CONVERSIONS, SET_DRAWDOWN};
use std::collections::BTreeSet;

mod task;

pub use task::{TaskDraft, WithdrawalsTask, WithdrawalsTaskKind};

/// The warning codes with which the projection sets a conversion aside: it does not run, in some years or at all.
pub const CONVERSION_SET_ASIDE: [&str; 5] = [
    "conversion_not_allowed",
    "conversion_refused",
    "conversion_unresolved",
    "conversion_outside_plan",
    "conversion_ends_before_start",
];

/// A new phase, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct PhaseDraft {
    /// Its name.
    pub name: String,
    /// When it starts; `None` until chosen. The first phase starts at the plan's start.
    pub start: Option<PhaseStartData>,
}

/// A new conversion, as its form holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConversionDraft {
    /// The account the money leaves.
    pub from: Option<String>,
    /// The account it enters.
    pub to: Option<String>,
    /// The yearly amount, in plan-start money.
    pub amount: Option<f64>,
}

/// Something the user asked of the Withdrawals screen.
#[derive(Clone, Debug, PartialEq)]
pub enum WithdrawalsIntent {
    /// The drawdown policy, whole, as it is to be.
    SetDrawdown(DrawdownData),
    /// Open the form for a new phase.
    OpenPhase,
    /// Close it, dropping its draft.
    ClosePhase,
    /// The new phase's draft changed.
    EditPhase(PhaseDraft),
    /// Add the new phase.
    AddPhase,
    /// The conversions, whole, as they are to be.
    SetConversions(Vec<ConversionData>),
    /// Open the form for a new conversion.
    OpenConversion,
    /// Close it, dropping its draft.
    CloseConversion,
    /// The new conversion's draft changed.
    EditConversion(ConversionDraft),
    /// Add the new conversion.
    AddConversion,
    /// Open a task of the hub, on the plan as it is now.
    OpenTask(WithdrawalsTaskKind),
    /// The open task's draft changed.
    EditTask(TaskDraft),
    /// Add the conversion the open task's form describes to its list.
    AddTaskConversion,
    /// Save the open task's draft with its command.
    ConfirmTask,
    /// Close the open task, dropping its draft.
    CloseTask,
    /// Close the open task, which has nothing typed in it to keep, and open another in its place.
    GoToTask(WithdrawalsTaskKind),
}

/// One tax year of what was drawn and converted, as the chart and table show it.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnYear {
    /// The pack's label for the tax year.
    pub label: String,
    /// What was taken out of each account, in the order of [`DrawnModel::accounts`].
    pub by_account: Vec<f64>,
    /// The amount converted.
    pub converted: f64,
    /// The extra tax the conversion caused.
    pub conversion_tax: f64,
}

/// What the Cash flow run says was drawn and converted (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnModel {
    /// The accounts drawn from in any year, by name, in the order they are first drawn.
    pub accounts: Vec<String>,
    /// Each tax year.
    pub years: Vec<DrawnYear>,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// The conversions the projection set aside: each one's number, counted from 1. A conversion the warning does
    /// not name is 0.
    pub set_aside: BTreeSet<usize>,
}

impl DrawnModel {
    /// What `landed` says was drawn and converted, and which conversions `run`'s warnings set aside.
    pub fn of(landed: &Landed, run: &CashFlowRun) -> DrawnModel {
        let account = |id: &str| landed.accounts.get(id).cloned().unwrap_or_else(|| id.to_owned());
        let mut ids: Vec<String> = Vec::new();
        for drawn in landed.years.iter().flat_map(|y| &y.withdrawals.by_account) {
            if drawn.amount != 0.0 && !ids.contains(&drawn.account) {
                ids.push(drawn.account.clone());
            }
        }
        let years = landed
            .years
            .iter()
            .map(|y| DrawnYear {
                label: y.tax_year.label.clone(),
                by_account: ids
                    .iter()
                    .map(|id| y.withdrawals.by_account.iter().filter(|w| w.account == *id).map(|w| w.amount).sum())
                    .collect(),
                converted: y.conversion.converted,
                conversion_tax: y.conversion.tax,
            })
            .collect();
        let mut set_aside: BTreeSet<usize> = BTreeSet::new();
        for warning in run.warnings().iter().filter(|w| CONVERSION_SET_ASIDE.contains(&w.code.as_str())) {
            let at = warning.data.as_ref().and_then(|d| d.get("conversion")).and_then(serde_json::Value::as_u64);
            let number = at.and_then(|i| usize::try_from(i).ok()).map_or(0, |i| i + 1);
            set_aside.insert(number);
        }
        DrawnModel {
            accounts: ids.iter().map(|id| account(id)).collect(),
            years,
            currency: landed.output.currency.clone(),
            real: landed.output.real,
            set_aside,
        }
    }

    /// The chart's layers: each account drawn, by name, with what was taken out of it in each tax year, in the order of
    /// [`DrawnModel::years`]. The layers add up to the year's withdrawals.
    pub fn series(&self) -> Vec<(String, Vec<f64>)> {
        self.accounts
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (name.clone(), self.years.iter().map(|y| y.by_account.get(i).copied().unwrap_or(0.0)).collect())
            })
            .collect()
    }

    /// Everything converted over the plan.
    pub fn converted_total(&self) -> f64 {
        self.years.iter().map(|y| y.converted).sum()
    }

    /// The extra tax every conversion caused over the plan.
    pub fn conversion_tax_total(&self) -> f64 {
        self.years.iter().map(|y| y.conversion_tax).sum()
    }

    /// Everything drawn from each account over the plan, in the order of [`DrawnModel::accounts`].
    pub fn account_totals(&self) -> Vec<f64> {
        (0..self.accounts.len()).map(|i| self.years.iter().filter_map(|y| y.by_account.get(i)).sum()).collect()
    }
}

/// The Withdrawals screen's state.
#[derive(Default)]
pub struct WithdrawalsModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    scenario: Option<String>,
    kinds: Vec<KindSpec>,
    targets: Vec<TargetData>,
    pairs: Vec<ConversionPairData>,
    milestones: Vec<MilestoneData>,
    error: Option<String>,
    /// Why the pack's targets or conversion pairs could not be read.
    lists_error: Option<String>,
    new_phase: Option<PhaseDraft>,
    /// The phase as its form opened, which what is typed is compared with.
    phase_opened: Option<PhaseDraft>,
    new_conversion: Option<ConversionDraft>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    /// The hub's open task, with its draft (docs/ui-style-guide.md §4, #559).
    task: Option<WithdrawalsTask>,
    /// How many tasks have been opened, so each opens with fields of its own.
    opened: u64,
}

impl WithdrawalsModel {
    /// Whether a form open here holds something typed that is not confirmed, for the household open now (#417).
    pub fn typed_at(&self, shell: &ShellModel) -> bool {
        let here = self.stamp.as_ref().map(|s| s.0.as_str()) == shell.household();
        here && (self.task.as_ref().is_some_and(WithdrawalsTask::changed)
            || self.new_phase.is_some() && self.new_phase != self.phase_opened
            || self.new_conversion.as_ref().is_some_and(|draft| *draft != ConversionDraft::default()))
    }

    /// Reads the household and what the pack offers again when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        self.close_task_if_moved(shell);
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        self.stamp = now;
        self.revision += 1;
        self.scenario = shell.scenario().map(str::to_owned);
        let reading = match read_household(shell) {
            Ok(reading) => reading,
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
                return;
            }
        };
        self.error = None;
        self.lists_error = None;
        let household = reading.household.id.clone();
        let session = &reading.session;
        let said = |error: retirecraft_ops::OpError| {
            trf(
                "What the pack offers could not be read: {message} ({code})",
                &[("message", &tr_text(&error.to_string())), ("code", error.code())],
            )
        };
        match retirecraft_ops::call(session, LIST_KINDS, args(&OfHousehold { household: &household }))
            .and_then(read::<Kinds>)
        {
            Ok(kinds) => self.kinds = kinds.account_kinds,
            Err(error) => {
                self.kinds.clear();
                self.lists_error = Some(said(error));
            }
        }
        self.targets.clear();
        self.pairs.clear();
        self.milestones.clear();
        if let Some(scenario) = self.scenario.clone() {
            let of = args(&PackListsOf { household: &household, scenario: &scenario });
            let listed = retirecraft_ops::call(session, LIST_TARGETS, of.clone())
                .and_then(read::<TargetsResult>)
                .and_then(|t| Ok((t, retirecraft_ops::call(session, LIST_CONVERSION_PAIRS, of)?)))
                .and_then(|(t, p)| Ok((t, read::<PairsResult>(p)?)));
            match listed {
                Ok((targets, pairs)) => {
                    self.targets = targets.targets;
                    self.pairs = pairs.conversion_pairs;
                }
                Err(error) => self.lists_error = Some(said(error)),
            }
            self.milestones = retirecraft_ops::call(
                session,
                LIST_MILESTONES,
                args(&OfScenario { household: &household, scenario: &scenario }),
            )
            .and_then(read::<MilestonesResult>)
            .map(|m| m.milestones)
            .unwrap_or_default();
        }
        self.reading = Some(reading);
        self.close_task_if_changed();
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the household could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Why what the pack offers could not be read.
    pub fn lists_error(&self) -> Option<&str> {
        self.lists_error.as_deref()
    }

    /// The current scenario as the screen shows it.
    pub fn current(&self) -> Option<&ScenarioItem> {
        let id = self.scenario.as_deref()?;
        self.reading.as_ref()?.household.scenarios.iter().find(|s| s.id == id)
    }

    /// The pack's account kinds.
    pub fn kinds(&self) -> &[KindSpec] {
        &self.kinds
    }

    /// The targets the scenario's plan lets a phase or a conversion fill.
    pub fn targets(&self) -> &[TargetData] {
        &self.targets
    }

    /// The conversions the scenario's plan allows, from one kind to another. The conversion editor is shown only when
    /// there is one (§11.2).
    pub fn pairs(&self) -> &[ConversionPairData] {
        &self.pairs
    }

    /// The pack's milestones in the current scenario.
    pub fn milestones(&self) -> &[MilestoneData] {
        &self.milestones
    }

    /// The new phase's form, while it is open.
    pub fn new_phase(&self) -> Option<&PhaseDraft> {
        self.new_phase.as_ref()
    }

    /// The new conversion's form, while it is open.
    pub fn new_conversion(&self) -> Option<&ConversionDraft> {
        self.new_conversion.as_ref()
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

    /// The household's currency.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// A kind's name in words.
    pub fn kind_name(&self, id: &str) -> String {
        self.kinds.iter().find(|k| k.id == id).map_or_else(|| id.to_owned(), |k| tr_text(&k.label_key))
    }

    /// An account's name.
    pub fn account_name(&self, id: &str) -> String {
        self.reading
            .as_ref()
            .and_then(|r| r.household.accounts.iter().find(|a| a.id == id))
            .map_or_else(|| id.to_owned(), |a| a.name.clone())
    }

    /// The names a point in the plan is written with: people, dependants, debts and the pack's milestones.
    pub fn names(&self) -> Names {
        let mut names = Names::default();
        if let Some(reading) = &self.reading {
            let h = &reading.household;
            names.people.extend(h.people.iter().map(|p| (p.id.clone(), p.name.clone())));
            names.people.extend(h.dependants.iter().map(|d| (d.id.clone(), d.name.clone())));
            names.debts.extend(h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())));
        }
        let currency = self.currency().to_owned();
        names
            .milestones
            .extend(self.milestones.iter().map(|m| ((m.who.clone(), m.code.clone()), label_text(&m.label, &currency))));
        names
    }

    /// A target's name in words.
    pub fn target_name(&self, id: &str) -> String {
        self.targets.iter().find(|t| t.id == id).map_or_else(|| id.to_owned(), |t| tr_text(&t.label_key))
    }

    /// The accounts money may be converted from: those whose kind a pair converts from.
    pub fn conversion_sources(&self) -> Vec<(String, String)> {
        let Some(reading) = &self.reading else { return Vec::new() };
        reading
            .household
            .accounts
            .iter()
            .filter(|a| self.pairs.iter().any(|p| p.from == a.kind))
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect()
    }

    /// The accounts money from account `from` may be converted into: those whose kind a pair from its kind converts to.
    pub fn conversion_targets(&self, from: &str) -> Vec<(String, String)> {
        let Some(reading) = &self.reading else { return Vec::new() };
        let Some(kind) = reading.household.accounts.iter().find(|a| a.id == from).map(|a| a.kind.clone()) else {
            return Vec::new();
        };
        reading
            .household
            .accounts
            .iter()
            .filter(|a| a.id != from && self.pairs.iter().any(|p| p.from == kind && p.to == a.kind))
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect()
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: WithdrawalsIntent) {
        self.refresh(shell);
        self.act(shell, intent);
        // What the change made is shown at once, not only at the next pass.
        self.refresh(shell);
    }

    fn act(&mut self, shell: &mut ShellModel, intent: WithdrawalsIntent) {
        match intent {
            WithdrawalsIntent::SetDrawdown(policy) => {
                self.set_drawdown(shell, &policy, None);
            }
            WithdrawalsIntent::OpenPhase => {
                let first =
                    !matches!(self.current().map(|s| &s.drawdown), Some(DrawdownData::Phased(p)) if !p.is_empty());
                let start = first.then_some(PhaseStartData::Boundary(Boundary::PlanStart));
                self.new_phase = Some(PhaseDraft { name: String::new(), start });
                self.phase_opened = self.new_phase.clone();
                self.problem = None;
            }
            WithdrawalsIntent::ClosePhase => {
                self.new_phase = None;
                self.problem = None;
            }
            WithdrawalsIntent::EditPhase(draft) => self.new_phase = Some(draft),
            WithdrawalsIntent::AddPhase => self.add_phase(shell),
            WithdrawalsIntent::SetConversions(list) => {
                self.set_conversions(shell, &list, None);
            }
            WithdrawalsIntent::OpenConversion => {
                self.new_conversion = Some(ConversionDraft::default());
                self.problem = None;
            }
            WithdrawalsIntent::CloseConversion => {
                self.new_conversion = None;
                self.problem = None;
            }
            WithdrawalsIntent::EditConversion(draft) => self.new_conversion = Some(draft),
            WithdrawalsIntent::AddConversion => self.add_conversion(shell),
            WithdrawalsIntent::OpenTask(kind) => self.open_task(shell, kind),
            WithdrawalsIntent::EditTask(draft) => self.edit_task(draft),
            WithdrawalsIntent::AddTaskConversion => self.add_conversion_to_task(),
            WithdrawalsIntent::ConfirmTask => self.confirm_task(shell),
            WithdrawalsIntent::CloseTask => self.close_task(),
            WithdrawalsIntent::GoToTask(kind) => {
                if self.task.as_ref().is_some_and(|t| !t.changed()) {
                    self.close_task();
                    self.open_task(shell, kind);
                }
            }
        }
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &outcome.context)).collect();
                self.said.extend(outcome.announcements());
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Shows why a draft or an edit was not sent, and announces it, since nothing else does (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Sends the whole drawdown policy; `done` names the change, else it is said as the policy changed.
    fn set_drawdown(&mut self, shell: &mut ShellModel, policy: &DrawdownData, done: Option<String>) -> bool {
        let Some(scenario) = self.current().cloned() else {
            self.refuse(tr("The household has no plan, so it has no drawdown policy to change.").to_owned());
            return false;
        };
        if scenario.drawdown == *policy {
            return false;
        }
        let household = self.household();
        let done = done
            .unwrap_or_else(|| trf("Changed how accounts are drawn in {scenario}.", &[("scenario", &scenario.name)]));
        let request = SetDrawdown { household: &household, scenario: &scenario.id, drawdown: policy };
        let outcome = commit(shell, self.reading.as_ref(), SET_DRAWDOWN, args(&request), &done);
        self.took(outcome)
    }

    /// The phase `draft` describes, as it would join `phases`: named, started, with no order yet. Why not, in words.
    fn phase_of(draft: &PhaseDraft, phases: &[PhaseData]) -> Result<PhaseData, String> {
        let name = draft.name.trim().to_owned();
        if name.is_empty() {
            return Err(tr("Give the phase a name.").to_owned());
        }
        let Some(start) = draft.start.clone() else {
            return Err(tr("Choose when the phase starts.").to_owned());
        };
        let taken: Vec<&str> = phases.iter().map(|p| p.id.as_str()).collect();
        let id = new_id(&name, &taken);
        Ok(PhaseData { id, name, start, rule: PhaseRuleData::Stack, stack: Vec::new() })
    }

    fn add_phase(&mut self, shell: &mut ShellModel) {
        let Some(draft) = self.new_phase.clone() else { return };
        let Some(scenario) = self.current().cloned() else {
            self.refuse(tr("The household has no plan, so it has no drawdown policy to change.").to_owned());
            return;
        };
        let mut phases = match &scenario.drawdown {
            DrawdownData::Phased(phases) => phases.clone(),
            DrawdownData::Proportional => Vec::new(),
        };
        let phase = match Self::phase_of(&draft, &phases) {
            Ok(phase) => phase,
            Err(why) => return self.refuse(why),
        };
        let name = phase.name.clone();
        phases.push(phase);
        let done = trf("Added the phase {name} to {scenario}.", &[("name", &name), ("scenario", &scenario.name)]);
        if self.set_drawdown(shell, &DrawdownData::Phased(phases), Some(done)) {
            self.new_phase = None;
        }
    }

    /// Sends the whole list of conversions; `done` names the change, else it is said as the conversions changed.
    fn set_conversions(&mut self, shell: &mut ShellModel, list: &[ConversionData], done: Option<String>) -> bool {
        let Some(scenario) = self.current().cloned() else {
            self.refuse(tr("The household has no plan, so it has no conversions to change.").to_owned());
            return false;
        };
        if scenario.conversions == list {
            return false;
        }
        let household = self.household();
        let done =
            done.unwrap_or_else(|| trf("Changed the conversions in {scenario}.", &[("scenario", &scenario.name)]));
        let request = SetConversions { household: &household, scenario: &scenario.id, conversions: list };
        let outcome = commit(shell, self.reading.as_ref(), SET_CONVERSIONS, args(&request), &done);
        self.took(outcome)
    }

    /// The conversion `draft` describes, from the start of the plan to its end. Why not, in words.
    fn conversion_of(&self, draft: &ConversionDraft) -> Result<ConversionData, String> {
        let Some(from) = draft.from.clone().filter(|f| self.conversion_sources().iter().any(|(id, _)| id == f)) else {
            return Err(tr("Choose the account the money leaves.").to_owned());
        };
        let Some(to) = draft.to.clone().filter(|t| self.conversion_targets(&from).iter().any(|(id, _)| id == t)) else {
            return Err(tr("Choose the account the money goes to.").to_owned());
        };
        let Some(amount) = draft.amount else {
            return Err(tr("Type the amount converted each year.").to_owned());
        };
        Ok(ConversionData {
            from,
            to,
            rule: ConversionRuleData::Fixed { amount, growth: Growth::Inflation { floor: None, cap: None } },
            start: Boundary::PlanStart,
            end: Boundary::PlanEnd,
            pay_tax_from: None,
        })
    }

    fn add_conversion(&mut self, shell: &mut ShellModel) {
        let Some(draft) = self.new_conversion.clone() else { return };
        let Some(scenario) = self.current().cloned() else {
            self.refuse(tr("The household has no plan, so it has no conversions to change.").to_owned());
            return;
        };
        let conversion = match self.conversion_of(&draft) {
            Ok(conversion) => conversion,
            Err(why) => return self.refuse(why),
        };
        let mut list = scenario.conversions.clone();
        let done = trf(
            "Added a conversion from {from} to {to} in {scenario}.",
            &[
                ("from", &self.account_name(&conversion.from)),
                ("to", &self.account_name(&conversion.to)),
                ("scenario", &scenario.name),
            ],
        );
        list.push(conversion);
        if self.set_conversions(shell, &list, Some(done)) {
            self.new_conversion = None;
        }
    }
}
