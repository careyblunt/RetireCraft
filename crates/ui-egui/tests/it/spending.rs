//! The Spending screen on the England UK sample: its view model run headless (docs/07 §11.7 C11), the typed results it
//! reads (C2), its run in the shell (C3, C4, C8), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_shell};
use crate::scenarios::{add_backwards_conversion, rename};
use crate::uk::measured_window;
use crate::{RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::analysis::{MONTE_CARLO, SUSTAINABLE_SPENDING};
use retirecraft_ops::scenarios::SET_SPENDING_RULE;
use retirecraft_ui::screens::data::{Boundary, GuardrailMeasureItem, SpendingClass, SpendingRuleItem};
use retirecraft_ui::screens::expense_task::{ExpenseDraft, ExpenseField};
use retirecraft_ui::screens::spending::{MeasureKind, RestoreKind, RuleKind, SpendingIntent, SpendingModel};
use retirecraft_ui::screens::spending_run::{Outcome, Settings, SpendingRun, SustainableOut, set_aside_text};
use retirecraft_ui::screens::spending_view::SpendingScreen;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{OpWarning, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use retirecraft_ui::uncertainty::MonteCarloOut;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// Few simulated paths, so the runs are quick: a search runs Monte Carlo some forty times, so even 40 paths a run was
/// slow enough on a loaded machine to miss [`RUN_TIMEOUT`] (#276). No test here depends on the count.
const PATHS: u32 = 10;

/// Draws `window` until `done` holds of the shell, within the shared bound.
pub fn drawn_until(window: &mut Fixture, shell: &Rc<RefCell<Shell>>, done: impl Fn(&mut ShellModel) -> bool) -> bool {
    wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        done(&mut shell.borrow_mut().model)
    })
}

/// Polls the shell, drawing nothing, until `done` holds, within the shared bound.
pub fn polled_until(shell: &mut ShellModel, done: impl Fn(&mut ShellModel) -> bool) -> bool {
    wait_until(RUN_TIMEOUT, || {
        shell.poll();
        done(shell)
    })
}

pub fn screen(shell: &mut ShellModel) -> SpendingModel {
    let mut model = SpendingModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The UK shell, its Spending run asking for few paths.
pub fn quick_shell() -> Got<(tempfile::TempDir, ShellModel)> {
    let (dir, mut shell) = uk_shell()?;
    shell.set_spending_settings(Settings { paths: Some(PATHS), ..Settings::default() });
    Ok((dir, shell))
}

/// The UK shell showing Spending in a 1280×720 window, its run asking for few paths from the first: no run at the
/// default settings starts and competes with the tests' runs for the machine.
pub fn spending_window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::Spending));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, fixture, shell))
}

/// Whether the shell's Spending run has landed and none is going.
pub fn landed(model: &mut ShellModel) -> bool {
    model.spending().is_some_and(|r| r.landed().is_some() && !r.running())
}

/// The shell's Spending run, finished.
fn finished(shell: &mut ShellModel) -> Got<&mut SpendingRun> {
    let run = shell.spending().ok_or("a household and a scenario are open")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the run lands: {failure:?}").into());
    }
    Ok(run)
}

/// The "N new warnings" toasts of the Spending run, made again after a poll as the window makes it.
fn spending_toasts(shell: &mut ShellModel) -> Got<Vec<String>> {
    shell.poll();
    shell.take_toasts();
    finished(shell)?;
    shell.poll();
    Ok(shell.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).map(|t| t.text).collect())
}

#[test]
fn an_edit_that_changes_no_warning_does_not_say_the_spending_runs_again() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    add_backwards_conversion(&mut shell);
    assert!(!spending_toasts(&mut shell)?.is_empty(), "the first run's warnings are new");
    for name in ["Retire later", "Retire later still"] {
        rename(&mut shell, name)?;
        let toasts = spending_toasts(&mut shell)?;
        assert!(toasts.is_empty(), "after renaming to {name}, nothing is toasted: {toasts:?}");
    }
    Ok(())
}

/// Turns on a guardrail that measures the withdrawal rate, with every value typed and the release below the trigger.
fn turn_on_guardrail(model: &mut SpendingModel, shell: &mut ShellModel) {
    let mut draft = model.rule_draft();
    draft.kind = RuleKind::Guardrail;
    draft.measure = MeasureKind::WithdrawalRate;
    model.apply(shell, SpendingIntent::EditRule(draft));
    let mut draft = model.rule_draft();
    draft.trigger = Some(1.05);
    draft.release = Some(0.9);
    draft.cut = Some(0.5);
    model.apply(shell, SpendingIntent::EditRule(draft));
}

/// The "Add or change an expense" task's draft, while it is open.
pub fn task_draft(model: &SpendingModel) -> Option<ExpenseDraft> {
    model.expense_task().map(|task| task.draft.clone())
}

/// Adds a discretionary expense of `amount` a year, for the plan's whole span, as a user does: in the "Add or change
/// an expense" task, on a new one, its fields typed and the expense confirmed (#501: the inline form is gone).
#[track_caller]
pub fn add_discretionary(model: &mut SpendingModel, shell: &mut ShellModel, name: &str, amount: f64) {
    model.apply(shell, SpendingIntent::OpenExpenseTask);
    let opened = task_draft(model);
    assert!(opened.is_some(), "the task opens");
    let Some(mut draft) = opened else { return };
    draft.name = name.to_owned();
    draft.amount = Some(amount);
    model.apply(shell, SpendingIntent::EditExpense(draft));
    model.apply(shell, SpendingIntent::ConfirmExpense);
    let refused = model.expense_task().and_then(|task| task.problem.clone());
    assert!(refused.is_none() && model.problem().is_none(), "{refused:?} {:?}", model.problem());
    assert!(model.expense_task().is_none(), "the task closes once {name} is added");
}

#[test]
fn sustainable_spending_and_monte_carlo_read_as_the_screens_typed_results() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?;
    let args = json!({ "household": UK, "scenario": scenario, "paths": PATHS });
    let found: SustainableOut = read(retirecraft_ops::call(shell.session(), SUSTAINABLE_SPENDING, args.clone())?)?;
    assert!(found.chosen.success_rate >= 0.0 && found.current.annual_spending > 0.0);
    assert!(found.band.iter().any(|level| level.target != found.chosen.target), "the band has other levels");
    let simulated: MonteCarloOut = read(retirecraft_ops::call(shell.session(), MONTE_CARLO, args)?)?;
    assert_eq!(simulated.result.paths, PATHS);
    Ok(())
}

#[test]
fn expenses_are_grouped_by_class_and_a_change_of_class_moves_one() {
    // Moved from the inline details to the task (#501): the class is changed there, and saved with its confirm.
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let essential = model.expenses_of(SpendingClass::Essential).len();
    let discretionary = model.expenses_of(SpendingClass::Discretionary).len();
    assert_eq!(essential + discretionary, model.expenses().len(), "every expense is in one group");
    let moved = model.expenses_of(SpendingClass::Essential).first().map(|s| (*s).clone()).expect("an expense");
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(moved.id.clone())));
    let mut draft = task_draft(&model).expect("the task is open");
    assert_eq!(draft.class, SpendingClass::Essential, "choosing it fills the fields with its values");
    draft.class = SpendingClass::Discretionary;
    model.apply(&mut shell, SpendingIntent::EditExpense(draft));
    model.refresh(&shell);
    assert!(
        model.expenses_of(SpendingClass::Essential).iter().any(|s| s.id == moved.id),
        "nothing moves before the confirm"
    );
    model.apply(&mut shell, SpendingIntent::ConfirmExpense);
    assert!(model.problem().is_none() && model.expense_task().is_none(), "{:?}", model.problem());
    model.refresh(&shell);
    assert!(model.expenses_of(SpendingClass::Discretionary).iter().any(|s| s.id == moved.id), "it moved");
    assert!(model.expenses_of(SpendingClass::Essential).len() < essential.max(1));
}

#[test]
fn an_expense_without_its_yearly_amount_is_not_added_and_the_screen_says_and_announces_why() {
    // Moved from the inline "New expense" form to the task (#501): the task says why, beside the amount.
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.expenses().len();
    let generation = shell.generation();
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    let mut draft = task_draft(&model).expect("the task opens");
    assert_eq!(draft.amount, None, "no amount is made up");
    draft.name = "Travel".to_owned();
    model.apply(&mut shell, SpendingIntent::EditExpense(draft.clone()));
    model.take_said();
    model.apply(&mut shell, SpendingIntent::ConfirmExpense);
    let problem = model.expense_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((ExpenseField::Amount, _))), "the task says why, beside the amount: {problem:?}");
    let said = model.take_said();
    assert!(problem.is_some_and(|(_, p)| said.contains(&p)), "and announces it: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(task_draft(&model).is_some_and(|d| d.name == "Travel"), "the task stays open with what was typed");

    draft.amount = Some(6_000.0);
    model.apply(&mut shell, SpendingIntent::EditExpense(draft));
    model.apply(&mut shell, SpendingIntent::ConfirmExpense);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    assert!(model.expense_task().is_none(), "the task closes once the expense is added");
    model.refresh(&shell);
    let added = model.expenses().into_iter().find(|s| s.name == "Travel").cloned();
    assert!(model.expenses().len() > before && added.is_some(), "it is added");
    assert!(added.is_some_and(|s| s.class == SpendingClass::Discretionary), "a new expense may be cut");
}

#[test]
fn a_rule_is_held_until_its_values_are_typed_and_a_switch_of_measure_asks_for_them_again() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    assert_eq!(model.rule(), SpendingRuleItem::None);
    let generation = shell.generation();

    // Turned on with nothing typed: held, nothing made up, and what is to type is said.
    let mut draft = model.rule_draft();
    draft.kind = RuleKind::Guardrail;
    model.take_said();
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(model.rule_held() && !model.rule_draft().missing().is_empty(), "the switch waits for its values");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Type ")), "what is to type is announced: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");

    // The portfolio against the plan: released at or above the trigger, so a rule the core would act on.
    let mut draft = model.rule_draft();
    draft.trigger = Some(0.8);
    draft.release = Some(0.9);
    draft.cut = Some(0.1);
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(!model.rule_held() && shell.generation() > generation, "complete, it is committed");
    model.refresh(&shell);
    assert!(matches!(model.rule(), SpendingRuleItem::Guardrail { .. }));

    // Another measure: its trigger and release mean something else, so they are asked for again.
    let generation = shell.generation();
    let mut draft = model.rule_draft();
    draft.measure = MeasureKind::WithdrawalRate;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(model.rule_held(), "held");
    assert!(model.rule_draft().trigger.is_none() && model.rule_draft().release.is_none());
    assert!(model.rule_draft().cut.is_some(), "the cut means the same under either measure");
    assert_eq!(shell.generation(), generation, "nothing was committed");

    // Restored in steps: the step is needed too.
    let mut draft = model.rule_draft();
    draft.trigger = Some(1.1);
    draft.release = Some(0.9);
    draft.restore = RestoreKind::InSteps;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(model.rule_held() && shell.generation() == generation, "the step is needed");
    let mut draft = model.rule_draft();
    draft.step = Some(0.25);
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(!model.rule_held() && shell.generation() > generation, "{:?}", model.problem());
}

#[test]
fn a_release_on_the_wrong_side_of_the_trigger_is_held_and_said_not_sent() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let generation = shell.generation();
    let mut draft = model.rule_draft();
    draft.kind = RuleKind::Guardrail;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    // The portfolio against the plan falls when things go badly: a release below the trigger never comes.
    let mut draft = model.rule_draft();
    draft.trigger = Some(1.2);
    draft.release = Some(0.8);
    draft.cut = Some(0.1);
    model.take_said();
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.rule_held(), "the draft waits");
    let problem = model.problem().map(str::to_owned);
    assert!(problem.as_deref().is_some_and(|p| p.contains("release")), "the screen says why: {problem:?}");
    assert!(problem.is_some_and(|p| model.take_said().contains(&p)), "and announces it");
}

#[test]
fn a_switch_of_measure_keeps_when_the_rule_stops_applying() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    // Set from outside the screen, as the command line would.
    let rule = SpendingRuleItem::Guardrail {
        measure: GuardrailMeasureItem::WithdrawalRate { until: Some(Boundary::PlanEnd) },
        trigger: 1.2,
        release: 1.0,
        cut: 0.1,
        restore: Default::default(),
    };
    let args = json!({ "household": UK, "scenario": scenario, "spending_rule": rule });
    shell.command(SET_SPENDING_RULE, args)?;
    let mut model = screen(&mut shell);
    let mut draft = model.rule_draft();
    draft.measure = MeasureKind::PlannedPath;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    let mut draft = model.rule_draft();
    draft.measure = MeasureKind::WithdrawalRate;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(
        model.dropped_until_text(&model.rule_draft()).is_none(),
        "back under the withdrawal rate, nothing is dropped"
    );
    let mut draft = model.rule_draft();
    draft.trigger = Some(1.3);
    draft.release = Some(1.1);
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(!model.rule_held(), "{:?}", model.problem());
    model.refresh(&shell);
    let kept = matches!(
        model.rule(),
        SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::WithdrawalRate { until: Some(_) }, .. }
    );
    assert!(kept, "the end set from outside survives the switch away and back: {:?}", model.rule());
    Ok(())
}

#[test]
fn a_switch_to_a_measure_with_no_end_says_the_end_is_dropped_before_it_is_committed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let person = screen(&mut shell).people().first().ok_or("a person")?.id.clone();
    let rule = SpendingRuleItem::Guardrail {
        measure: GuardrailMeasureItem::WithdrawalRate { until: Some(Boundary::AtRetirement(person)) },
        trigger: 1.2,
        release: 1.0,
        cut: 0.1,
        restore: Default::default(),
    };
    let args = json!({ "household": UK, "scenario": scenario, "spending_rule": rule });
    shell.command(SET_SPENDING_RULE, args)?;
    let mut model = screen(&mut shell);
    let mut draft = model.rule_draft();
    draft.measure = MeasureKind::PlannedPath;
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(model.rule_held(), "the switch waits for its trigger and release");
    let warning = model.dropped_until_text(&model.rule_draft()).ok_or("the screen says the end will be dropped")?;
    assert!(model.take_said().contains(&warning), "and announces it, before anything is committed");
    model.refresh(&shell);
    assert_eq!(model.rule(), rule, "nothing is committed yet");

    let mut draft = model.rule_draft();
    draft.trigger = Some(0.8);
    draft.release = Some(0.9);
    model.apply(&mut shell, SpendingIntent::EditRule(draft));
    assert!(!model.rule_held(), "{:?}", model.problem());
    let said = model.take_said();
    assert!(!said.contains(&warning), "said once, not again at the commit: {said:?}");
    assert!(said.iter().any(|s| s.contains("no longer stops applying")), "the commit says what it dropped: {said:?}");
    model.refresh(&shell);
    let planned =
        matches!(model.rule(), SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::PlannedPath, .. });
    assert!(planned, "{:?}", model.rule());

    // An end at the plan's end is no end to drop: the rule applies to the end of the plan under either measure.
    let mut draft = model.rule_draft();
    draft.until = Some(Boundary::PlanEnd);
    assert!(model.dropped_until_text(&draft).is_none(), "an end at the plan's end drops nothing");
    Ok(())
}

#[test]
fn removing_an_expense_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let expense = model.expenses().first().map(|s| (*s).clone()).expect("an expense");
    let generation = shell.generation();
    // Remove sits in the task, once the expense is chosen (#501).
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(expense.id.clone())));
    model.apply(&mut shell, SpendingIntent::AskRemove(expense.id.clone()));
    let first = model.removal().map(|r| r.serial);
    assert!(model.removal().is_some_and(|r| r.name == expense.name), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, SpendingIntent::CancelRemove);
    assert!(model.removal().is_none(), "Keep it closes the question");
    model.apply(&mut shell, SpendingIntent::AskRemove(expense.id.clone()));
    assert!(model.removal().map(|r| r.serial) != first, "asked again, it is a new question");
    model.apply(&mut shell, SpendingIntent::ConfirmRemove);
    assert!(model.expense_task().is_none(), "and closes the task: there is nothing left to change");
    model.refresh(&shell);
    let said = model.take_said();
    assert!(!said.iter().any(|s| s.contains("changed elsewhere")), "its own removal is no change elsewhere: {said:?}");
    assert!(model.expenses().iter().all(|s| s.id != expense.id), "the confirm removes it");
}

#[test]
fn a_higher_share_of_paths_reached_never_allows_more_spending() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let results = finished(&mut shell)?.model().ok_or("a result")?;
    let found: Vec<(f64, f64)> = results
        .levels
        .iter()
        .filter(|l| l.outcome == Outcome::Found)
        .filter_map(|l| l.annual_spending.map(|s| (l.target, s)))
        .collect();
    assert!(found.len() > 1, "more than one level was found: {:?}", results.levels);
    for pair in found.windows(2) {
        if let [(lower, more), (higher, less)] = pair {
            assert!(lower < higher && less <= more, "{higher} reached allows no more than {lower}: {found:?}");
        }
    }
    assert_eq!(results.levels.iter().filter(|l| l.chosen).count(), 1, "the chosen level is shown once");
    assert!(results.what_if.is_none() && results.real, "the household's own, in today's money");
    assert!(results.cuts.is_none() && results.paths.is_none(), "with no rule nothing is cut");
    Ok(())
}

#[test]
fn a_guardrail_shows_its_cuts_on_the_planned_path_and_how_often_paths_were_cut() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Holidays", 8_000.0);
    turn_on_guardrail(&mut model, &mut shell);
    assert!(!model.rule_held(), "{:?}", model.problem());
    let results = finished(&mut shell)?.model().ok_or("a result")?;
    assert_eq!(results.rule_set_aside, None, "the rule acted");
    let cuts = results.cuts.as_ref().ok_or("the planned path's cuts")?;
    assert!(!cuts.is_empty() && cuts.iter().all(|c| (0.0..=1.0).contains(&c.cut)), "{cuts:?}");
    let paths = results.paths.as_ref().ok_or("how often paths were cut")?;
    assert_eq!(paths.paths, PATHS);
    assert!(paths.cut_share.is_some_and(|share| (0.0..=1.0).contains(&share)), "{paths:?}");
    let by_year = paths.by_tax_year.as_ref().ok_or("the share of paths cut in each tax year (#216)")?;
    assert_eq!(by_year.len(), cuts.len(), "one share for each tax year the single path has");
    assert!(by_year.iter().all(|y| (0.0..=1.0).contains(&y.share)), "{by_year:?}");
    Ok(())
}

/// A warning the single path and each of its tax years' `explain_year` both give is counted and listed once, and one
/// code in two tax years stays two warnings (#351).
#[test]
fn a_warning_the_single_path_and_its_tax_years_both_give_is_counted_once() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Holidays", 8_000.0);
    turn_on_guardrail(&mut model, &mut shell);
    let toasts = spending_toasts(&mut shell)?;
    let run = finished(&mut shell)?;
    assert!(run.model().is_some_and(|r| r.cuts.is_some()), "each tax year was explained");
    let warnings = run.warnings();
    // The key ignores message and data on purpose, so a copy differing only in its text is still a duplicate; revisit it
    // if a code ever legitimately repeats within one tax year, person, account and path.
    let key = |w: &OpWarning| {
        (w.code.clone(), w.tax_year.as_ref().map(|y| y.tax_year), w.person.clone(), w.account.clone(), w.path.clone())
    };
    let mut distinct: Vec<_> = warnings.iter().map(key).collect();
    distinct.sort();
    distinct.dedup();
    assert_eq!(warnings.len(), distinct.len(), "each warning once: {warnings:#?}");
    let counted: Vec<Option<usize>> =
        toasts.iter().map(|t| t.split_whitespace().next().and_then(|n| n.parse().ok())).collect();
    assert_eq!(counted, [Some(distinct.len())], "one toast, counting each once: {toasts:?}");
    let mut years: Vec<i32> = warnings
        .iter()
        .filter(|w| w.code == "uk.mpaa_triggered")
        .filter_map(|w| w.tax_year.as_ref().map(|y| y.tax_year))
        .collect();
    years.dedup();
    assert!(years.len() >= 2, "one code in two tax years is two warnings: {warnings:#?}");
    Ok(())
}

/// The names of the nodes of `role` in `window`.
fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

const PATHS_CUT: &str = "Share of simulated paths with spending cut, by tax year";

#[test]
fn the_share_of_paths_cut_in_each_tax_year_is_charted_with_a_name_a_readout_and_a_table() -> Got<()> {
    let (_dir, mut window, shell) = spending_window()?;
    assert!(drawn_until(&mut window, &shell, landed), "the run lands");
    window.idle(2);
    let images = names_of(&window, AccessRole::Image);
    assert!(!images.iter().any(|n| n.starts_with(PATHS_CUT)), "with no rule, no chart of paths cut: {images:?}");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.starts_with("No spending rule is set")), "and the page says why: {texts:?}");

    {
        let model = &mut shell.borrow_mut().model;
        let mut screen = screen(model);
        add_discretionary(&mut screen, model, "Holidays", 8_000.0);
        turn_on_guardrail(&mut screen, model);
    }
    let charted = |m: &mut ShellModel| {
        landed(m)
            && m.spending().and_then(|r| r.model()).is_some_and(|r| r.paths.is_some_and(|p| p.by_tax_year.is_some()))
    };
    assert!(drawn_until(&mut window, &shell, charted), "the run with the rule lands");
    window.idle(4);
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let images = names_of(&window, AccessRole::Image);
    let chart = images.iter().find(|n| n.starts_with(PATHS_CUT)).ok_or(format!("the chart is named: {images:?}"))?;
    assert!(chart.contains("Paths cut from"), "its name sums up the series: {chart}");
    let sliders = names_of(&window, AccessRole::Slider);
    assert!(sliders.iter().any(|n| n.starts_with("Tax year on the paths cut chart")), "a readout: {sliders:?}");
    let buttons = names_of(&window, AccessRole::Button);
    assert!(
        buttons.iter().any(|n| n.starts_with(&format!("Show as table: {PATHS_CUT}"))),
        "a table of the same data: {buttons:?}"
    );
    Ok(())
}

#[test]
fn a_guardrail_with_no_discretionary_spending_to_cut_says_it_did_not_act() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    assert!(model.expenses_of(SpendingClass::Discretionary).is_empty(), "the sample has none");
    turn_on_guardrail(&mut model, &mut shell);
    assert!(!model.rule_held(), "{:?}", model.problem());
    shell.take_announcements();
    assert!(polled_until(&mut shell, |s| s.spending().is_some_and(|r| !r.running())), "the run lands");
    let said = shell.take_announcements();
    let results = shell.spending().and_then(|run| run.model()).ok_or("a result")?;
    let why = results.rule_set_aside.as_ref().ok_or("the rule was set aside, and the results say so")?;
    assert_eq!(why.code, "spending_rule_nothing_to_cut");
    let text = set_aside_text(why).sentence;
    assert!(text.contains("did not act") && text.contains("discretionary"), "{text}");
    let run = said.iter().find(|s| s.starts_with("Spending results updated")).ok_or("the run is announced")?;
    assert!(run.contains(&text), "and its announcement says what the page says of the rule: {run:?}");
    Ok(())
}

#[test]
fn in_the_what_if_mode_the_results_are_of_the_copy_and_say_so() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let saved = finished(&mut shell)?.model().ok_or("a result")?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Boat", 20_000.0);
    assert!(!shell.unsaved(), "the expense is held, not saved");
    let held = finished(&mut shell)?.model().ok_or("a result")?;
    assert!(held.what_if.is_some(), "labelled as the what-if copy's");
    assert!(held.current_spending > saved.current_spending, "the held expense is counted");
    shell.apply(Intent::SetWhatIf(false));
    let back = finished(&mut shell)?.model().ok_or("a result")?;
    assert!(back.what_if.is_none(), "the household's own again");
    Ok(())
}

#[test]
fn a_finished_run_is_taken_without_the_screen_and_one_started_before_an_edit_is_dropped_unsaid() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    shell.take_announcements();
    assert!(polled_until(&mut shell, |s| s.spending().is_some_and(|r| !r.running())), "the run lands");
    let said = shell.take_announcements();
    assert!(said.iter().any(|s| s.starts_with("Spending results updated")), "said once it landed: {said:?}");

    // A run started, then an edit: the run is dropped, and only the run after the edit is said. It has finished by the
    // time of the edit, so the shell's poll, not a new run, is what drops it.
    shell.rerun_spending();
    let runs = shell.spending().map(|run| run.runs()).unwrap_or_default();
    let done = wait_until(RUN_TIMEOUT, || shell.spending().is_none_or(|run| !run.working()));
    assert!(done, "the run finishes");
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Garden", 1_000.0);
    shell.take_announcements();
    shell.poll();
    assert!(shell.spending().is_some_and(|r| r.runs() == runs), "the earlier run was dropped, not taken");
    assert!(shell.take_announcements().is_empty(), "and not said");
    assert!(polled_until(&mut shell, |s| s.spending().is_some_and(|r| !r.running())), "the new run lands");
    let said = shell.take_announcements();
    assert_eq!(said.iter().filter(|s| s.starts_with("Spending results updated")).count(), 1, "{said:?}");
    Ok(())
}

#[test]
fn a_cancelled_first_run_says_so_and_run_again_brings_the_results() -> Got<()> {
    // The first run is cancelled as soon as it starts, before any frame is drawn.
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::Spending));
    assert!(model.spending().is_some_and(|r| r.running()), "the first run starts");
    model.apply(Intent::CancelRun);
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let _dir = dir;
    let settled = drawn_until(&mut window, &shell, |m| m.spending().is_some_and(|r| !r.running()));
    assert!(settled, "the cancelled run settles");
    let cancelled = shell.borrow_mut().model.spending().is_some_and(|r| r.cancelled() && r.landed().is_none());
    assert!(cancelled, "the first run was cancelled before it landed");
    window.idle(2);
    let notice = "The run was cancelled, so there are no spending results to show.";
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == notice), "the screen says so: {texts:?}");
    let reached = tab_to(&mut window, "Run again");
    assert!(focused_name(&window).starts_with("Run again"), "Tab reaches Run again: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(drawn_until(&mut window, &shell, landed), "Run again starts a run that lands");
    window.idle(2);
    assert!(!window.texts().iter().any(|t| t.text == notice), "the notice goes once the run lands");
    Ok(())
}

/// Every control the window shows that a keyboard or a screen reader reaches by name.
fn control_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    [AccessRole::Button, AccessRole::ComboBox, AccessRole::SpinButton, AccessRole::TextInput, AccessRole::Slider]
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .map(|k| tree.name_of(k).unwrap_or_default().to_owned())
        .collect()
}

/// The names more than one control has, but for craft's date button (as on the Income screen).
fn shared_names(mut names: Vec<String>) -> Vec<String> {
    names.retain(|n| n != "Pick a date");
    names.sort();
    let mut twice: Vec<String> =
        names.iter().zip(names.iter().skip(1)).filter(|(a, b)| a == b).map(|(a, _)| a.clone()).collect();
    twice.dedup();
    twice
}

/// The "Add or change an expense" tile's title, which its button is named by (#501).
pub const TILE: &str = "Add or change an expense";
/// The heading of the task the tile opens.
pub const HEADING: &str = "Spending: add or change an expense";
/// The "Change the sustainable spending search" tile's title, which its button is named by (#503).
pub const SEARCH_TILE: &str = "Change the sustainable spending search";
/// The heading of the task that tile opens.
pub const SEARCH_HEADING: &str = "Spending: change the sustainable spending search";

#[test]
fn the_spending_screen_names_its_controls_once_each_and_the_keyboard_reaches_them() -> Got<()> {
    let (_dir, mut window, shell) = spending_window()?;
    assert!(drawn_until(&mut window, &shell, landed), "the run lands");
    window.idle(4);
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    for label in [TILE, SEARCH_TILE, "Spending rule"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is named by its label: {names:?}");
    }
    // The hub keeps no list of expenses to pick, and no inline form (#501): an expense is chosen in its task.
    assert!(!names.iter().any(|n| n.starts_with("Living costs")), "no expense is a control on the hub: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two controls share a name");
    // The search's settings moved from their fold on the screen to their own task (#503): the tile opens it, on its
    // named fields.
    let reached = tab_to(&mut window, SEARCH_TILE);
    assert!(focused_name(&window).starts_with(SEARCH_TILE), "Tab reaches {SEARCH_TILE}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(focused_name(&window), SEARCH_HEADING, "the task puts the focus on its heading");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the search task too");
    let names = control_names(&window);
    let share = "Share of simulated paths";
    assert!(names.iter().any(|n| n.starts_with(share)), "{share} is named by its label: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two controls share a name with the task open");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with(SEARCH_TILE), "back to its tile: {}", focused_name(&window));

    // Moved from the inline form to the task (#501): the tile opens it, its heading taking the focus.
    let reached = tab_to(&mut window, TILE);
    assert!(focused_name(&window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(focused_name(&window), HEADING, "the task puts the focus on its heading");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
    let names = control_names(&window);
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two share a name with the task open");
    for label in ["Back to Spending", "Name", "Paid by", "Yearly amount", "Kind of spending", "Add the expense"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "the task asks {label}: {names:?}");
    }
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with(TILE), "back to the tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    // Nothing polls the shell here, so the quick run the screen starts is never taken: the page stays as it is.
    let (_dir, shell) = quick_shell()?;
    let mut screen = SpendingScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    // The task's heading takes the focus as its tile opens it, as the add form's first field did (#501).
    add_form_takes_the_focus(&mut window, TILE, HEADING);
    Ok(())
}

/// Opens the task by keyboard and chooses the expense named `name` in its first question, by keyboard: Tab arrives at
/// the choice made, a new one, and the arrows move to the expense.
pub fn choose_expense(window: &mut Fixture, name: &str) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let reached = tab_to(window, "A new one");
    assert!(focused_name(window).starts_with("A new one"), "Tab reaches the choice: {reached:?}");
    for _ in 0..20 {
        if focused_name(window).starts_with(name) {
            break;
        }
        window.key(Key::ArrowUp, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(window).starts_with(name), "the arrows reach {name}: {}", focused_name(window));
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(window.by_label("Save the changes").is_some(), "choosing {name} offers to save its changes");
}

#[test]
fn a_confirmed_removal_gives_the_focus_to_the_tile() -> Got<()> {
    // Moved from the inline details' Remove to the task's (#501): the task closes with the expense, and the focus goes
    // to the tile that opened it.
    let (_dir, mut window, shell) = spending_window()?;
    // A second expense, so one is left after the removal.
    {
        let mut shell = shell.borrow_mut();
        let mut model = screen(&mut shell.model);
        add_discretionary(&mut model, &mut shell.model, "Hobbies", 2_000.0);
    }
    // The run the expense started lands first, so the page no longer changes under the keyboard.
    assert!(drawn_until(&mut window, &shell, landed), "the run lands");
    window.idle(4);
    choose_expense(&mut window, "Living costs");
    let reached = tab_to(&mut window, "Remove the expense");
    assert!(focused_name(&window).starts_with("Remove the expense"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(1);
    let asked = wait_until(RUN_TIMEOUT, || window.idle(1).by_label("Keep it").is_some());
    assert!(asked, "the question is asked");
    let remove = window.by_label("Remove");
    if let Some(remove) = remove {
        window.click(&remove).idle(1);
    }
    // The removal is taken, the page drawn without it and the run it started landed, before the focus is read.
    let gone = wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        landed(&mut shell.borrow_mut().model) && window.by_label("Save the changes").is_none()
    });
    assert!(gone, "the expense is removed, and its task closed");
    window.idle(4);
    let left = screen(&mut shell.borrow_mut().model).expenses().iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(left, ["Hobbies"], "only the expense chosen is removed");
    assert!(focused_name(&window).starts_with(TILE), "after Remove: {}", focused_name(&window));
    Ok(())
}

#[test]
fn with_no_expense_and_the_task_open_f6_still_reaches_the_content() -> Got<()> {
    // Moved from the inline form to the task (#501).
    let (_dir, mut window, shell) = spending_window()?;
    {
        let mut shell = shell.borrow_mut();
        let mut model = screen(&mut shell.model);
        let ids: Vec<String> = model.expenses().iter().map(|s| s.id.clone()).collect();
        for id in ids {
            model.apply(&mut shell.model, SpendingIntent::AskRemove(id));
            model.apply(&mut shell.model, SpendingIntent::ConfirmRemove);
        }
        model.refresh(&shell.model);
        assert!(model.expenses().is_empty(), "every expense is removed");
    }
    assert!(drawn_until(&mut window, &shell, landed), "the run lands");
    window.idle(4);
    let reached = tab_to(&mut window, TILE);
    assert!(focused_name(&window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label(TILE).is_none(), "the task takes the hub's place");
    // From the task, F6 goes round the regions (status bar, rail, top bar) and back to the content, not past it.
    let mut reached = Vec::new();
    for _ in 0..4 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
        reached.push(focused_name(&window));
    }
    assert!(reached[1].starts_with("Households") && reached[2].starts_with("Scenario"), "F6 order {reached:?}");
    assert!(reached[3].starts_with("Back to Spending"), "F6 lands on the task's first control: {reached:?}");
    Ok(())
}

#[test]
fn removing_one_of_two_expenses_of_one_name_names_it_as_the_task_tells_them_apart() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Holidays", 1_000.0);
    model.refresh(&shell);
    add_discretionary(&mut model, &mut shell, "Holidays", 2_000.0);
    model.refresh(&shell);
    let items = model.expense_items();
    let second = items.iter().find(|i| i.name == "Holidays (2)").map(|i| i.key.clone());
    let second = second.ok_or_else(|| format!("the first question tells the two apart: {items:?}"))?;
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(second.clone())));
    model.apply(&mut shell, SpendingIntent::AskRemove(second.clone()));
    let asked = model.removal().map(|r| r.name.clone());
    assert_eq!(asked.as_deref(), Some("Holidays (2)"), "the question names the expense as the task does");
    model.take_said();
    model.apply(&mut shell, SpendingIntent::ConfirmRemove);
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("Holidays (2)")), "and so does the live region: {said:?}");
    model.refresh(&shell);
    assert!(model.expenses().iter().all(|s| s.id != second), "the one chosen is removed");
    Ok(())
}
