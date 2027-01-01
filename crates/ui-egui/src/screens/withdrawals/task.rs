//! The Withdrawals hub's tasks, on the model's side (docs/ui-style-guide.md §3, §4, docs/07 §11.2, #559). Plain Rust: no
//! egui. The view of them is in [`super::super::withdrawals_tasks_view`].
//!
//! Each task holds a draft of what it changes and the household, plan and what-if mode it was opened in
//! ([`TaskPlace`]); nothing reaches the household before the confirm. The confirm runs the commands the CLI and MCP
//! use, the ones the screen's fields sent one by one before the hub became tiles (AGENTS.md rule 14):
//!
//! | Task | Command |
//! |---|---|
//! | Choose how accounts are drawn | `set_drawdown` |
//! | Phases and the order of accounts | `set_drawdown`, with the whole list of phases as it is to be |
//! | Conversions | `set_conversions`, with the whole list as it is to be |
//!
//! The task belongs to what it changes as the plan held it when the task opened: once the plan's drawdown, or its
//! conversions, are changed elsewhere, by Undo, another screen or the automation interface, the task closes and says so,
//! and a confirm that is still made is refused, so what was changed there is never put back.

use super::{ConversionDraft, PhaseDraft, WithdrawalsModel};
use crate::i18n::{tr, trf, trn};
use crate::screens::common::{new_id, read_household};
use crate::screens::data::{
    Boundary, ConversionData, DrawdownData, PhaseData, PhaseRuleData, PhaseStartData, ScenarioItem, StackSourceData,
};
use crate::screens::task::{TaskPlace, TileStatus};
use crate::shell::ShellModel;

/// The phases in the order core runs them: by the month each starts. What a start is in months depends on the household
/// (an age, a retirement), which this side does not work out. So the phases are put in order of start only when every
/// start is the plan's first month, a fixed month or the plan's last; with any other start, they keep their saved order.
pub fn in_run_order(phases: &[PhaseData]) -> Vec<&PhaseData> {
    let key = |p: &PhaseData| match &p.start {
        PhaseStartData::Boundary(Boundary::PlanStart) => Some((0u8, None)),
        PhaseStartData::Boundary(Boundary::Date(month)) => Some((1, Some(*month))),
        PhaseStartData::Boundary(Boundary::PlanEnd) => Some((2, None)),
        _ => None,
    };
    let mut out: Vec<&PhaseData> = phases.iter().collect();
    if phases.iter().all(|p| key(p).is_some()) {
        out.sort_by_key(|p| key(p));
    }
    out
}

/// A task of the Withdrawals hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithdrawalsTaskKind {
    /// Whether accounts are drawn in proportion to their balances, or in phases.
    Policy,
    /// Each phase's start, what it draws for and its order of accounts.
    Phases,
    /// The yearly conversions from one account to another.
    Conversions,
}

impl WithdrawalsTaskKind {
    /// Every task, in the order the hub's tiles are in.
    pub const ALL: [WithdrawalsTaskKind; 3] =
        [WithdrawalsTaskKind::Policy, WithdrawalsTaskKind::Phases, WithdrawalsTaskKind::Conversions];

    /// The task, as its tile and its button name it.
    pub fn title(self) -> &'static str {
        match self {
            WithdrawalsTaskKind::Policy => tr("Choose how accounts are drawn"),
            WithdrawalsTaskKind::Phases => tr("Phases and the order of accounts"),
            WithdrawalsTaskKind::Conversions => tr("Conversions"),
        }
    }

    /// One sentence saying what the task does.
    pub fn description(self) -> &'static str {
        match self {
            WithdrawalsTaskKind::Policy => {
                tr("Chooses whether every account is drawn in proportion to its balance, or in phases.")
            }
            WithdrawalsTaskKind::Phases => {
                tr("Sets where each phase starts and the order of accounts it draws from, one phase at a time.")
            }
            WithdrawalsTaskKind::Conversions => {
                tr("Moves money from one account to another each year, as this country's rules allow.")
            }
        }
    }
}

/// What a task holds: the whole policy and the whole list of conversions as they are to be, the phase being edited, and
/// the forms for a new phase and a new conversion. A task changes only the part its kind is about.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskDraft {
    /// The drawdown policy, whole, as it is to be.
    pub policy: DrawdownData,
    /// The phase chosen, by its place in the policy; `None` for a new one, which [`TaskDraft::fresh`] holds.
    pub which: Option<usize>,
    /// The new phase: its name and where it starts.
    pub fresh: PhaseDraft,
    /// The conversions, whole, as they are to be.
    pub conversions: Vec<ConversionData>,
    /// The form for another conversion.
    pub conversion: ConversionDraft,
}

/// An open task: its kind, its draft, the draft as it opened, and where it was opened.
#[derive(Clone, Debug, PartialEq)]
pub struct WithdrawalsTask {
    /// Which task it is.
    pub kind: WithdrawalsTaskKind,
    /// The draft, as typed.
    pub draft: TaskDraft,
    /// The draft as the task opened, from the plan as it was then: what the draft is compared with, and what the plan
    /// is compared with to know it was changed elsewhere.
    start: TaskDraft,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Which opening this is, so the fields of one opening are never the fields of the next.
    serial: u64,
}

impl WithdrawalsTask {
    /// Whether the draft differs from the plan as it was when the task opened.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from it: for a draft edited in the pass that is not yet the task's.
    pub fn differs(&self, draft: &TaskDraft) -> bool {
        *draft != self.start
    }

    /// Which opening this is.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The draft as the task opened.
    pub fn start(&self) -> &TaskDraft {
        &self.start
    }

    /// Whether the plan holds what the task changes as it did when the task opened.
    fn holds(&self, scenario: &ScenarioItem) -> bool {
        match self.kind {
            WithdrawalsTaskKind::Policy | WithdrawalsTaskKind::Phases => scenario.drawdown == self.start.policy,
            WithdrawalsTaskKind::Conversions => scenario.conversions == self.start.conversions,
        }
    }

    /// Said when the task is closed, or its confirm refused, because what it changes was changed elsewhere.
    fn elsewhere(&self, closed: bool) -> String {
        let typed = closed && self.changed();
        let conversions = self.kind == WithdrawalsTaskKind::Conversions;
        match (conversions, closed, typed) {
            (false, true, true) => tr(
                "How accounts are drawn in this plan was changed elsewhere, so its task was closed, and what was typed was not saved.",
            ),
            (false, true, false) => {
                tr("How accounts are drawn in this plan was changed elsewhere, so its task was closed.")
            }
            (false, false, _) => tr(
                "How accounts are drawn in this plan was changed elsewhere, so nothing was saved. Close the task and open it again.",
            ),
            (true, true, true) => tr(
                "The conversions in this plan were changed elsewhere, so their task was closed, and what was typed was not saved.",
            ),
            (true, true, false) => {
                tr("The conversions in this plan were changed elsewhere, so their task was closed.")
            }
            (true, false, _) => tr(
                "The conversions in this plan were changed elsewhere, so nothing was saved. Close the task and open it again.",
            ),
        }
        .to_owned()
    }
}

impl WithdrawalsModel {
    /// The open task.
    pub fn task(&self) -> Option<&WithdrawalsTask> {
        self.task.as_ref()
    }

    /// The draft of `kind` from the plan as it is now.
    fn draft_of(&self, scenario: &ScenarioItem) -> TaskDraft {
        let first = !matches!(&scenario.drawdown, DrawdownData::Phased(p) if !p.is_empty());
        // The first phase starts at the plan's start, as core requires; a later one's start is chosen, not assumed.
        let start = first.then_some(PhaseStartData::Boundary(Boundary::PlanStart));
        TaskDraft {
            policy: scenario.drawdown.clone(),
            which: (!first).then_some(0),
            fresh: PhaseDraft { name: String::new(), start },
            conversions: scenario.conversions.clone(),
            conversion: ConversionDraft::default(),
        }
    }

    /// Opens the task `kind` on the plan as it is now.
    pub(super) fn open_task(&mut self, shell: &ShellModel, kind: WithdrawalsTaskKind) {
        if self.task.is_some() {
            return;
        }
        let Some(scenario) = self.current().cloned() else {
            self.refuse(tr("The household has no plan, so it has no drawdown policy to change.").to_owned());
            return;
        };
        let start = self.draft_of(&scenario);
        self.opened += 1;
        self.task = Some(WithdrawalsTask {
            kind,
            draft: start.clone(),
            start,
            place: TaskPlace::of(shell),
            serial: self.opened,
        });
        self.problem = None;
        self.warnings.clear();
    }

    /// Takes what the task's fields changed. Another phase chosen while the new phase is typed drops what was typed for
    /// it, and says so.
    pub(super) fn edit_task(&mut self, draft: TaskDraft) {
        let Some(task) = self.task.as_mut() else { return };
        let mut draft = draft;
        if task.draft.which.is_none() && draft.which.is_some() && task.draft.fresh != task.start.fresh {
            draft.fresh = task.start.fresh.clone();
            self.said.push(tr("Another phase was chosen, so the new phase's name and start were cleared.").to_owned());
        }
        if task.draft != draft {
            self.problem = None;
        }
        task.draft = draft;
    }

    /// Closes the open task, dropping its draft.
    pub(super) fn close_task(&mut self) {
        self.task = None;
        self.problem = None;
    }

    /// The task's draft with the policy chosen: in phases, with the phases the plan had when the task opened, or, for a
    /// plan that had none, one from the start of the plan with no order yet; or in proportion.
    pub fn with_policy(&self, phased: bool) -> Option<TaskDraft> {
        let task = self.task.as_ref()?;
        let mut draft = task.draft.clone();
        draft.policy = if !phased {
            DrawdownData::Proportional
        } else if let DrawdownData::Phased(phases) = &task.start.policy
            && !phases.is_empty()
        {
            DrawdownData::Phased(phases.clone())
        } else {
            DrawdownData::Phased(vec![PhaseData {
                // An id of its own, the same in every language: none is taken in a list of none.
                id: new_id("", &[]),
                name: tr("From the start of the plan").to_owned(),
                start: PhaseStartData::Boundary(Boundary::PlanStart),
                rule: PhaseRuleData::Stack,
                stack: Vec::new(),
            }])
        };
        draft.which = matches!(&draft.policy, DrawdownData::Phased(p) if !p.is_empty()).then_some(0);
        Some(draft)
    }

    /// Adds the conversion the form describes to the task's list, or says why it is not added.
    pub(super) fn add_conversion_to_task(&mut self) {
        let Some(task) = self.task.clone() else { return };
        match self.conversion_of(&task.draft.conversion) {
            Ok(conversion) => {
                if let Some(open) = self.task.as_mut() {
                    open.draft.conversions.push(conversion);
                    open.draft.conversion = ConversionDraft::default();
                }
                self.problem = None;
            }
            Err(why) => self.refuse(why),
        }
    }

    /// Closes the task once the household, the plan or the what-if mode is another than the one it was opened in, and
    /// says why (docs/ui-style-guide.md §4). Read on every refresh.
    pub(super) fn close_task_if_moved(&mut self, shell: &ShellModel) {
        let Some(task) = &self.task else { return };
        if let Some(said) = task.place.closes(&TaskPlace::of(shell), task.changed()) {
            self.said.push(said.to_owned());
            self.task = None;
            self.problem = None;
        }
    }

    /// Closes the task once what it changes is held otherwise than when it opened: changed elsewhere, by Undo, another
    /// screen or the automation interface. Saving it would put back what was changed there. What the task does not
    /// change, such as the conversions for a task of the policy, leaves it open.
    pub(super) fn close_task_if_changed(&mut self) {
        let Some(task) = &self.task else { return };
        if self.current().is_some_and(|scenario| task.holds(scenario)) {
            return;
        }
        self.said.push(task.elsewhere(true));
        self.task = None;
        self.problem = None;
    }

    /// Confirms the open task: runs its command. On success the task closes and the command's own words are announced;
    /// on a refusal it stays open with its draft, and says why.
    pub(super) fn confirm_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one household, plan or what-if mode is saved in another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse(why.to_owned());
        }
        // Read from the shell as it is now, not as this screen last read it: the guard is for a change it has not read.
        let fresh = match read_household(shell) {
            Ok(fresh) => fresh,
            Err(error) => {
                let why = trf(
                    "The household could not be read, so nothing was saved: {message} ({code})",
                    &[("message", &crate::i18n::tr_text(&error.to_string())), ("code", error.code())],
                );
                return self.refuse(why);
            }
        };
        let Some(scenario) = fresh.household.scenarios.iter().find(|s| Some(s.id.as_str()) == shell.scenario()) else {
            return self.refuse(tr("The household has no plan, so nothing was saved.").to_owned());
        };
        if !task.holds(scenario) {
            return self.refuse(task.elsewhere(false));
        }
        let saved = match task.kind {
            WithdrawalsTaskKind::Policy => self.confirm_policy(shell, &task),
            WithdrawalsTaskKind::Phases => self.confirm_phases(shell, &task),
            WithdrawalsTaskKind::Conversions => self.confirm_conversions(shell, &task),
        };
        if saved == Some(true) {
            self.task = None;
        } else if saved.is_none() {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
        }
    }

    /// Saves the policy chosen: `Some(true)` when it was saved, `None` when it is the policy the plan has, and
    /// `Some(false)` when it was refused.
    fn confirm_policy(&mut self, shell: &mut ShellModel, task: &WithdrawalsTask) -> Option<bool> {
        if task.draft.policy == task.start.policy {
            return None;
        }
        Some(self.set_drawdown(shell, &task.draft.policy, None))
    }

    /// Saves the phases as they are in the draft, the new phase too when it is chosen and typed.
    fn confirm_phases(&mut self, shell: &mut ShellModel, task: &WithdrawalsTask) -> Option<bool> {
        let DrawdownData::Phased(phases) = &task.draft.policy else { return self.confirm_policy(shell, task) };
        let mut phases = phases.clone();
        let mut done = None;
        // A new phase untouched, beside others that were edited, is not a phase to add.
        let untouched = task.draft.fresh == task.start.fresh && !phases.is_empty();
        if task.draft.which.is_none() && !untouched {
            let phase = match Self::phase_of(&task.draft.fresh, &phases) {
                Ok(phase) => phase,
                Err(why) => {
                    self.refuse(why);
                    return Some(false);
                }
            };
            let scenario = self.current().map(|s| s.name.clone()).unwrap_or_default();
            done =
                Some(trf("Added the phase {name} to {scenario}.", &[("name", &phase.name), ("scenario", &scenario)]));
            phases.push(phase);
        }
        let next = DrawdownData::Phased(phases);
        if next == task.start.policy {
            return None;
        }
        let done = done.unwrap_or_else(|| {
            let scenario = self.current().map(|s| s.name.clone()).unwrap_or_default();
            trf("Changed the phases in {scenario}.", &[("scenario", &scenario)])
        });
        Some(self.set_drawdown(shell, &next, Some(done)))
    }

    /// Saves the conversions as they are in the draft, the one typed in the form too when it is complete.
    fn confirm_conversions(&mut self, shell: &mut ShellModel, task: &WithdrawalsTask) -> Option<bool> {
        let mut list = task.draft.conversions.clone();
        if task.draft.conversion != ConversionDraft::default() {
            match self.conversion_of(&task.draft.conversion) {
                Ok(conversion) => list.push(conversion),
                Err(why) => {
                    self.refuse(why);
                    return Some(false);
                }
            }
        }
        if list == task.start.conversions {
            return None;
        }
        Some(self.set_conversions(shell, &list, None))
    }

    /// An entry of a phase's order in words.
    pub fn source_name(&self, source: &StackSourceData) -> String {
        match source {
            StackSourceData::Account(id) => self.account_name(id),
            StackSourceData::Kind(kind) => trf("every {kind} account", &[("kind", &self.kind_name(kind))]),
        }
    }

    /// What `phase` draws, in a few words, as core draws it (crates/core/src/drawdown/phased.rs): an order of accounts
    /// as listed; with none, by the kind of account, money free of a penalty before money with one; up to a target,
    /// from pensions, after which the phase's order is not used at all ("A fill target replaces the stack").
    fn draws_text(&self, phase: &PhaseData) -> String {
        match &phase.rule {
            PhaseRuleData::FillTarget { target, .. } => trf(
                "pension income up to {target}, then other accounts by kind, then the rest of the pensions, then money with a penalty",
                &[("target", &self.target_name(target))],
            ),
            PhaseRuleData::Stack if phase.stack.is_empty() => tr(
                "by type of account: cash, then taxable accounts, then pensions, then tax-free accounts, then health accounts, then any other, money free of a penalty first",
            )
            .to_owned(),
            PhaseRuleData::Stack => {
                phase.stack.iter().map(|e| self.source_name(&e.source)).collect::<Vec<_>>().join(tr(", then "))
            }
        }
    }

    /// The hub's one-line summary of the policy: in proportion, or each phase, in the order core runs them, and what it
    /// draws. `None` with no plan.
    pub fn policy_summary(&self) -> Option<String> {
        let scenario = self.current()?;
        Some(match &scenario.drawdown {
            DrawdownData::Proportional => tr("Every account is drawn in proportion to its balance.").to_owned(),
            DrawdownData::Phased(phases) if phases.is_empty() => {
                tr("In phases, with none set yet: the plan needs a phase before it can be projected.").to_owned()
            }
            DrawdownData::Phased(phases) => {
                let count = trn(u64::try_from(phases.len()).unwrap_or(u64::MAX), "In {n} phase", "In {n} phases");
                let each: Vec<String> = in_run_order(phases)
                    .into_iter()
                    .map(|p| trf("{name}: {draws}", &[("name", &p.name), ("draws", &self.draws_text(p))]))
                    .collect();
                trf("{count}. {phases}.", &[("count", &count), ("phases", &each.join("; "))])
            }
        })
    }

    /// The status line of the policy's tile.
    pub fn policy_status(&self) -> TileStatus {
        match self.current().map(|s| &s.drawdown) {
            Some(DrawdownData::Phased(phases)) if !phases.is_empty() => {
                TileStatus::Count(trn(u64::try_from(phases.len()).unwrap_or(u64::MAX), "In {n} phase", "In {n} phases"))
            }
            Some(DrawdownData::Phased(_)) => {
                TileStatus::Attention(tr("in phases, and needs a phase before it can be projected").to_owned())
            }
            _ => TileStatus::Count(tr("In proportion to balances").to_owned()),
        }
    }

    /// The status line of the phases' tile: what it needs first when the plan draws in proportion.
    pub fn phases_status(&self) -> TileStatus {
        match self.current().map(|s| &s.drawdown) {
            Some(DrawdownData::Phased(phases)) if !phases.is_empty() => {
                TileStatus::Count(trn(u64::try_from(phases.len()).unwrap_or(u64::MAX), "{n} phase", "{n} phases"))
            }
            Some(DrawdownData::Phased(_)) => TileStatus::Attention(tr("no phase yet").to_owned()),
            _ => TileStatus::Needs(tr("Choose drawing in phases first").to_owned()),
        }
    }

    /// Whether the hub offers the conversions' tile: the plan's rules allow a conversion, or the plan keeps one the
    /// projection sets aside, which is then said (§11.2).
    pub fn offers_conversions(&self) -> bool {
        !self.pairs().is_empty() || self.current().is_some_and(|s| !s.conversions.is_empty())
    }

    /// The status line of the conversions' tile; `set_aside` is whether the projection set one aside.
    pub fn conversions_status(&self, set_aside: bool) -> TileStatus {
        let count = self.current().map_or(0, |s| s.conversions.len());
        if count == 0 {
            TileStatus::Nothing
        } else if set_aside {
            TileStatus::Attention(tr("the projection set a conversion aside").to_owned())
        } else {
            TileStatus::Count(trn(u64::try_from(count).unwrap_or(u64::MAX), "{n} conversion", "{n} conversions"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::withdrawals::WithdrawalsIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, and the model read over it with the phases task open and a phase renamed.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, WithdrawalsModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = WithdrawalsModel::default();
        model.refresh(&shell);
        model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Phases));
        let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        if let DrawdownData::Phased(phases) = &mut draft.policy {
            phases[0].name = "Renamed".to_owned();
        }
        model.apply(&mut shell, WithdrawalsIntent::EditTask(draft));
        Ok((dir, shell, model))
    }

    /// The confirm's own guard, which the task closing on a refresh stands in front of: [`WithdrawalsModel::apply`]
    /// reads the shell first, so it is reached here by confirming without that read.
    #[test]
    fn a_confirm_after_the_drawdown_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let mut other = WithdrawalsModel::default();
        other.refresh(&shell);
        other.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Proportional));
        model.confirm_task(&mut shell);
        let said = model.problem().unwrap_or_default();
        assert!(said.contains("changed elsewhere"), "{said}");
        assert!(model.task().is_some(), "the task stays open");
        let now = other.current().map(|s| s.drawdown.clone());
        assert_eq!(now, Some(DrawdownData::Proportional), "and the change made stands");
        Ok(())
    }

    /// Core refuses a phased policy with no phase (`no_phases`), so no command makes one; a household file can hold
    /// one, and the hub says the plan needs a phase before it can be projected, not that it draws in proportion.
    #[test]
    fn a_phased_policy_with_no_phase_says_it_needs_one_and_not_that_it_draws_in_proportion() -> Got<()> {
        let (_dir, _shell, mut model) = typed_task()?;
        model.close_task();
        let id = model.scenario.clone().ok_or("a plan is open")?;
        let reading = model.reading.as_mut().ok_or("the household is read")?;
        for scenario in reading.household.scenarios.iter_mut().filter(|s| s.id == id) {
            scenario.drawdown = DrawdownData::Phased(Vec::new());
        }
        let line = model.policy_summary().ok_or("a line")?;
        assert!(line.contains("before it can be projected"), "{line}");
        assert!(!line.contains("proportion"), "{line}");
        assert!(matches!(model.policy_status(), TileStatus::Attention(_)));
        assert!(matches!(model.phases_status(), TileStatus::Attention(_)));
        Ok(())
    }
}
