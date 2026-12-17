//! The Spending screen's "Set the spending rule" task (docs/ui-style-guide.md §4, docs/07 §7.9 and §11.2 "Spending",
//! #502): the rule's draft, which changes nothing until it is confirmed, and its confirm, one `set_spending_rule`, the
//! command the CLI and MCP use (AGENTS.md rule 14). Plain Rust: no egui. The view is in [`super::rule_task_view`].
//!
//! A guardrail needs its trigger, release and cut, and a stepped restore its step. None is made up (rule 15): the
//! confirm refuses until each is typed, and says so beside the field. A switch of what the rule measures asks for its
//! trigger and release again, whose values mean something else under the other measure. The rule is one the user sets;
//! the task never suggests one (R17, §7.9).

use super::common::{Names, boundary_words, commit, read_household};
use super::data::{Boundary, GuardrailMeasureItem, RestoreItem, SetSpendingRule, SpendingRuleItem, args};
use super::spending::{SpendingModel, TaskKind};
use super::spending_run::{RuleSetAside, SpendingRun, set_aside_why};
use super::task::{TaskPlace, TileStatus};
use crate::i18n::{tr, tr_text, trf};
use crate::shell::ShellModel;
use retirecraft_ops::scenarios::SET_SPENDING_RULE;

/// Whether the scenario has a spending rule, as the task's first choice.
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

/// Which field of the rule task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleField {
    /// The trigger.
    Trigger,
    /// The release.
    Release,
    /// The cut to discretionary spending.
    Cut,
    /// The share given back each tax year.
    Step,
    /// The task as a whole: the rule, or the plan, household or what-if mode it was opened in.
    Whole,
}

/// The rule as its task holds it: each value that has one, and `None` for each that waits to be typed.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleDraft {
    /// Whether there is a rule.
    pub kind: RuleKind,
    /// What it measures.
    pub measure: MeasureKind,
    /// The withdrawal-rate measure's end, as set; the task shows it and keeps it.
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

    /// The fields the rule still needs a value in, in the order they are asked.
    pub fn missing(&self) -> Vec<RuleField> {
        if self.kind == RuleKind::None {
            return Vec::new();
        }
        let mut missing = Vec::new();
        if self.trigger.is_none() {
            missing.push(RuleField::Trigger);
        }
        if self.release.is_none() {
            missing.push(RuleField::Release);
        }
        if self.cut.is_none() {
            missing.push(RuleField::Cut);
        }
        if self.restore == RestoreKind::InSteps && self.step.is_none() {
            missing.push(RuleField::Step);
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
                "The release has to be at or above the trigger when the rule measures the portfolio against the plan, or the rule would not act. Nothing was saved.",
            )),
            MeasureKind::WithdrawalRate if release > trigger => Some(tr(
                "The release has to be at or below the trigger when the rule measures the withdrawal rate, or the rule would not act. Nothing was saved.",
            )),
            _ => None,
        }
    }

    /// The end the rule would drop if saved as it stands: one set under the withdrawal rate, held through a switch to
    /// the portfolio against the plan, which has no end. An end at the plan's end drops nothing: the rule applies to the
    /// end of the plan either way.
    pub fn dropped_until(&self) -> Option<&Boundary> {
        match (self.kind, self.measure, &self.until) {
            (_, _, Some(Boundary::PlanEnd)) => None,
            (RuleKind::Guardrail, MeasureKind::PlannedPath, until) => until.as_ref(),
            _ => None,
        }
    }
}

/// What a confirm with no value in `field` says beside it.
fn missing_text(field: RuleField) -> &'static str {
    match field {
        RuleField::Trigger => tr("Type the trigger: the share past which spending is cut."),
        RuleField::Release => tr("Type the release: the share past which spending is restored."),
        RuleField::Cut => tr("Type the cut to discretionary spending."),
        RuleField::Step => tr("Type the share given back each tax year."),
        RuleField::Whole => tr("Type each value the rule needs."),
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

/// Why the last run set the rule aside, in a few words, for the tile's status line (docs/ui-style-guide.md §3). The
/// whole sentence is the run's ([`super::spending_run::set_aside_text`]).
pub fn set_aside_reason(why: &RuleSetAside) -> &'static str {
    set_aside_why(why).0
}

/// The rule the last run set aside, when that run speaks for the plan as it is now: one that finished, was not
/// cancelled and did not fail. A run going is of a change not yet worked out, and the results shown after a cancelled
/// or failed run are of the run before it, which may be of another rule: the tile then says only whether a rule is set,
/// rather than that it needs attention it may no longer need (#515 review).
pub fn settled_set_aside(run: Option<&SpendingRun>) -> Option<RuleSetAside> {
    let run = run.filter(|r| !r.running() && !r.cancelled() && r.failure().is_none())?;
    run.model()?.rule_set_aside
}

/// The "Set the spending rule" task (docs/ui-style-guide.md §4, #502): the current plan's rule as a draft. Nothing
/// reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleTask {
    /// The fields as the task holds them.
    pub draft: RuleDraft,
    /// The fields as they were when the task opened: what the draft is compared with to know whether anything was
    /// changed.
    start: RuleDraft,
    /// Why the last confirm was refused, each with the field it is about.
    pub problems: Vec<(RuleField, String)>,
    /// Why a request to open another task found this one open with something typed and kept it, said at its top.
    pub kept: Option<String>,
    /// The rule as it was stored when the task opened: once the plan holds another, it was changed elsewhere, as by
    /// Undo, and the task closes rather than undo that change.
    stored: SpendingRuleItem,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
}

impl RuleTask {
    /// Whether the draft differs from the rule the task opened on.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the rule the task opened on: for a draft edited in the pass that is not yet the
    /// task's.
    pub fn differs(&self, draft: &RuleDraft) -> bool {
        *draft != self.start
    }

    /// Why the task must close, now that the shell is at `now`: the line to say, or `None` while it still belongs here.
    pub(super) fn closes(&self, now: &TaskPlace) -> Option<&'static str> {
        self.place.closes(now, self.changed())
    }

    /// Why the task must close now that the plan holds `now` as its rule: the line to say once it was changed
    /// elsewhere, or `None` while it is as the task opened on it.
    fn changed_elsewhere(&self, now: &SpendingRuleItem) -> Option<&'static str> {
        if *now == self.stored {
            return None;
        }
        Some(if self.changed() {
            tr("The spending rule was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("The spending rule was changed elsewhere, so its task was closed.")
        })
    }
}

impl SpendingModel {
    /// The "Set the spending rule" task, while it is open.
    pub fn rule_task(&self) -> Option<&RuleTask> {
        self.rule_task.as_ref()
    }

    /// The status of the "Set the spending rule" tile (docs/ui-style-guide.md §3): whether a rule is set, or, when the
    /// last run set the rule aside (`set_aside`), that it needs attention and why, in a few words.
    pub fn rule_tile_status(&self, set_aside: Option<&RuleSetAside>) -> TileStatus {
        match (self.rule(), set_aside) {
            (SpendingRuleItem::None, _) => TileStatus::Count(tr("No rule set").to_owned()),
            (SpendingRuleItem::Guardrail { .. }, Some(why)) => TileStatus::Attention(set_aside_reason(why).to_owned()),
            (SpendingRuleItem::Guardrail { .. }, None) => TileStatus::Count(tr("A guardrail is set").to_owned()),
        }
    }

    /// What the task says, before anything is saved, of the end that `draft` would drop.
    pub fn dropped_until_text(&self, draft: &RuleDraft) -> Option<String> {
        let until = draft.dropped_until()?;
        Some(trf(
            "Measured against the plan, the rule has no end: once it is saved, it no longer stops applying at {when} and applies to the end of the plan.",
            &[("when", &self.boundary_text(until))],
        ))
    }

    /// `boundary` in words, with the household's people by name.
    pub fn boundary_text(&self, boundary: &Boundary) -> String {
        boundary_words(boundary, &Names::with_people(self.names()))
    }

    /// Opens the task on the current plan's rule. One already open is kept as it is.
    pub(super) fn open_rule_task(&mut self) {
        if self.rule_task.is_some() {
            return;
        }
        // One task shows at a time: another, with something typed, is kept, and says why (#503).
        if !self.make_way(TaskKind::Rule) {
            return;
        }
        if self.reading.is_none() || self.scenario().is_none() {
            return;
        }
        let stored = self.rule();
        let draft = RuleDraft::of(&stored);
        self.rule_task = Some(RuleTask {
            draft: draft.clone(),
            start: draft,
            problems: Vec::new(),
            kept: None,
            stored,
            place: self.place.clone(),
        });
        self.problem = None;
    }

    /// Closes the task, dropping its draft, and the hub's problem with it.
    pub(super) fn close_rule_task(&mut self) {
        self.rule_task = None;
        self.problem = None;
    }

    /// Keeps the task open with something typed when another task is asked for, as a link from another screen asks
    /// for one: what was typed is not dropped, and the task says why it is still open. `true` when it was kept; one with
    /// nothing typed is closed, so the other can open.
    pub(super) fn keep_rule_task(&mut self, then: &str) -> bool {
        let Some(task) = self.rule_task.as_mut() else { return false };
        if !task.changed() {
            self.rule_task = None;
            return false;
        }
        let why = trf(
            "Set the spending rule is still open with what was typed: save it or cancel it, then {then}.",
            &[("then", then)],
        );
        task.kept = Some(why.clone());
        self.said.push(why);
        true
    }

    /// The task closes when its rule was changed elsewhere, as by Undo or the command line, and says so: a change to an
    /// expense leaves it open.
    pub(super) fn close_rule_task_if_changed(&mut self) {
        let now = self.rule();
        if let Some(said) = self.rule_task.as_ref().and_then(|task| task.changed_elsewhere(&now)) {
            self.said.push(said.to_owned());
            self.rule_task = None;
        }
    }

    /// The task's draft changed. A switch of what the rule measures asks for its trigger and release again: the old
    /// values mean something else under the other measure. When the rule stops applying (`until`) is held through a
    /// switch, so a switch away and back keeps an end set from the command line. The portfolio against the plan has no
    /// end, so a rule saved under it drops one: the task says so as soon as the switch is made, before anything is
    /// saved, and again in what the confirm announces. The user is answering, so what was said about the draft before
    /// no longer stands.
    pub(super) fn edit_rule(&mut self, mut draft: RuleDraft) {
        let Some(task) = self.rule_task.as_ref() else { return };
        let before = task.draft.clone();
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
        if before.dropped_until().is_none()
            && let Some(text) = self.dropped_until_text(&draft)
        {
            self.said.push(text);
        }
        if let Some(task) = self.rule_task.as_mut() {
            if task.draft != draft {
                task.problems.clear();
            }
            task.draft = draft;
        }
    }

    /// Refuses the task's confirm: says each problem beside its field, and announces it, since nothing else does
    /// (rule 21).
    fn refuse_rule(&mut self, problems: Vec<(RuleField, String)>) {
        self.said.extend(problems.iter().map(|(_, why)| why.clone()));
        if let Some(task) = self.rule_task.as_mut() {
            task.problems = problems;
        }
    }

    /// Confirms the task: sets the rule through one `set_spending_rule` (AGENTS.md rule 14). The household is read
    /// afresh from the shell, so a rule changed elsewhere is not overwritten. On success the task closes; on a refusal
    /// it stays open with its draft, and says why beside the field it is about.
    pub(super) fn confirm_rule(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.rule_task.clone() else { return };
        let whole = |why: &str| vec![(RuleField::Whole, why.to_owned())];
        // A second guard: nothing typed in one plan, household or what-if mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_rule(whole(why));
        }
        let draft = &task.draft;
        let missing = draft.missing();
        if !missing.is_empty() {
            return self.refuse_rule(missing.into_iter().map(|f| (f, missing_text(f).to_owned())).collect());
        }
        if let Some(why) = draft.wrong_side() {
            // The core would set the rule aside and run without it: refused, and said, rather than sent (rule 15).
            return self.refuse_rule(vec![(RuleField::Release, why.to_owned())]);
        }
        let Some(rule) = draft.rule() else {
            return self.refuse_rule(whole(missing_text(RuleField::Whole)));
        };
        // Read from the shell as it is now, not as this screen last read it: the guard is for a change the screen has
        // not yet read.
        let fresh = match read_household(shell) {
            Ok(fresh) => fresh,
            Err(error) => {
                let why = trf(
                    "The household could not be read, so nothing was saved: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                );
                return self.refuse_rule(whole(&why));
            }
        };
        let scenario_id = shell.scenario().unwrap_or_default().to_owned();
        let Some(scenario) = fresh.household.scenarios.iter().find(|s| s.id == scenario_id) else {
            return self.refuse_rule(whole(tr("The household has no scenario to set the rule of.")));
        };
        // A backstop to the task closing when it is read so: a rule changed elsewhere since the task opened is not
        // overwritten.
        if scenario.spending_rule != task.stored {
            return self.refuse_rule(whole(tr(
                "The spending rule was changed elsewhere since this task was opened, so nothing was saved. Close the task and open it again.",
            )));
        }
        if rule == scenario.spending_rule {
            self.rule_task = None;
            self.problem = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let name = scenario.name.clone();
        let done = match &rule {
            SpendingRuleItem::None => {
                trf("Saved the spending rule of {scenario}: no rule, so nothing is cut.", &[("scenario", &name)])
            }
            SpendingRuleItem::Guardrail { .. } => match draft.dropped_until() {
                Some(until) => trf(
                    "Saved the spending rule of {scenario}. It no longer stops applying at {when}: measured against the plan, it applies to the end of the plan.",
                    &[("scenario", &name), ("when", &self.boundary_text(until))],
                ),
                None => trf("Saved the spending rule of {scenario}.", &[("scenario", &name)]),
            },
        };
        let household = fresh.household.id.clone();
        let request = args(&SetSpendingRule { household: &household, scenario: &scenario_id, spending_rule: &rule });
        let outcome = commit(shell, Some(&fresh), SET_SPENDING_RULE, request, &done);
        if self.took(outcome) {
            self.rule_task = None;
        }
    }
}

/// The confirm's guards, which the task closing on a refresh stands in front of: [`SpendingModel::apply`] reads the
/// shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::spending::SpendingIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, kept in a data folder, and a screen's model read over it with the task open
    /// and a guardrail typed in it.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, SpendingModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = SpendingModel::default();
        model.refresh(&shell);
        model.apply(&mut shell, SpendingIntent::OpenRuleTask);
        let mut draft = model.rule_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.kind = RuleKind::Guardrail;
        draft.trigger = Some(0.8);
        draft.release = Some(0.9);
        draft.cut = Some(0.1);
        model.apply(&mut shell, SpendingIntent::EditRule(draft));
        Ok((dir, shell, model))
    }

    /// The current plan's rule as the shell holds it now.
    fn held(shell: &ShellModel) -> Option<SpendingRuleItem> {
        let scenario = shell.scenario()?.to_owned();
        let household = read_household(shell).ok()?.household;
        household.scenarios.into_iter().find(|s| s.id == scenario).map(|s| s.spending_rule)
    }

    fn whole(model: &SpendingModel) -> Option<String> {
        let problems = model.rule_task().map(|t| t.problems.clone()).unwrap_or_default();
        problems.into_iter().find(|(f, _)| *f == RuleField::Whole).map(|(_, why)| why)
    }

    #[test]
    fn a_confirm_after_what_if_was_switched_unread_is_refused_and_nothing_is_saved() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let before = held(&shell);
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_rule(&mut shell);
        let why = whole(&model);
        assert!(why.as_deref().is_some_and(|w| w.contains("What-if")), "the place guard refuses: {why:?}");
        assert!(shell.what_if_edits().is_empty(), "nothing is held in the what-if copy");
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(held(&shell), before, "nor saved");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_rule_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
        // Another screen, the CLI or Undo sets another rule.
        let rule = SpendingRuleItem::Guardrail {
            measure: GuardrailMeasureItem::WithdrawalRate { until: None },
            trigger: 1.2,
            release: 1.0,
            cut: 0.2,
            restore: RestoreItem::AtOnce,
        };
        let request = json!({ "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "spending_rule": rule });
        shell.command(SET_SPENDING_RULE, request)?;
        model.confirm_rule(&mut shell);
        let why = whole(&model);
        assert!(why.as_deref().is_some_and(|w| w.contains("changed elsewhere")), "the backstop refuses: {why:?}");
        assert_eq!(held(&shell), Some(rule), "and the change made elsewhere stands");
        model.refresh(&shell);
        assert!(model.rule_task().is_none(), "the task closes once the change is read");
        assert!(model.take_said().iter().any(|s| s.contains("changed elsewhere")), "and says why");
        Ok(())
    }

    #[test]
    fn typing_after_a_refusal_takes_the_refusal_away() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_rule(&mut shell);
        assert!(whole(&model).is_some(), "the confirm is refused");
        let mut draft = model.rule_task().map(|t| t.draft.clone()).ok_or("the task stays open")?;
        draft.cut = Some(0.2);
        model.edit_rule(draft);
        let problems = model.rule_task().map(|t| t.problems.clone()).unwrap_or_default();
        assert!(problems.is_empty(), "what was said no longer stands once the user answers: {problems:?}");
        Ok(())
    }

    #[test]
    fn a_problem_the_hub_shows_is_not_carried_into_the_task_opened_after_it() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        model.apply(&mut shell, SpendingIntent::CloseRuleTask);
        assert!(model.rule_task().is_none(), "the task is closed");
        model.problem = Some("A problem the hub shows".to_owned());
        model.apply(&mut shell, SpendingIntent::OpenRuleTask);
        assert!(model.rule_task().is_some(), "the task opens");
        assert!(model.problem().is_none(), "without the hub's problem: {:?}", model.problem());
        // Closed again, the hub's problem goes with it.
        model.problem = Some("A problem the task shows".to_owned());
        model.apply(&mut shell, SpendingIntent::CloseRuleTask);
        assert!(model.problem().is_none(), "nor is one carried back to the hub: {:?}", model.problem());
        // Nor when a confirm with nothing changed closes the task.
        model.apply(&mut shell, SpendingIntent::OpenRuleTask);
        model.problem = Some("A problem the task shows".to_owned());
        model.apply(&mut shell, SpendingIntent::ConfirmRule);
        assert!(model.rule_task().is_none(), "nothing changed closes the task");
        assert!(model.problem().is_none(), "and takes the problem with it: {:?}", model.problem());
        Ok(())
    }
}
