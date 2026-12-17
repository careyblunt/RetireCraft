//! The Spending screen's "Set the spending rule" task (docs/ui-style-guide.md §3 and §4, docs/07 §7.9, #502): its tile,
//! its one confirm, its refusals, what it belongs to, and leaving it, by its view model and by keyboard in a window over
//! the England UK sample. The tests of the rule's inline editor moved here when it became this task.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::spending::{
    HEADING, RULE_HEADING, RULE_TILE, SEARCH_TILE, TILE, add_discretionary, landed, polled_until, quick_shell,
    rule_draft, screen, turn_on_guardrail,
};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Event, Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::scenarios::SET_SPENDING_RULE;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::data::{Boundary, GuardrailMeasureItem, RestoreItem, SpendingRuleItem};
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::rule_task::{MeasureKind, RestoreKind, RuleDraft, RuleField, RuleKind, settled_set_aside};
use retirecraft_ui::screens::spending::{SpendingIntent, SpendingModel};
use retirecraft_ui::screens::spending_run::SpendingResults;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// Sets `rule` on the current plan from outside the screen, as the command line would.
fn set_rule(shell: &mut ShellModel, rule: &SpendingRuleItem) -> Got<()> {
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    shell.command(SET_SPENDING_RULE, json!({ "household": UK, "scenario": scenario, "spending_rule": rule }))?;
    Ok(())
}

/// A guardrail on the portfolio against the plan: cut at 80%, restored at 90%, by 10%.
fn planned_path() -> SpendingRuleItem {
    SpendingRuleItem::Guardrail {
        measure: GuardrailMeasureItem::PlannedPath,
        trigger: 0.8,
        release: 0.9,
        cut: 0.1,
        restore: RestoreItem::AtOnce,
    }
}

/// The fields the open task's refusal is about.
fn refused(model: &SpendingModel) -> Vec<RuleField> {
    model.rule_task().map(|t| t.problems.iter().map(|(field, _)| *field).collect()).unwrap_or_default()
}

/// Puts `edit` to the open task's draft.
#[track_caller]
fn edit(model: &mut SpendingModel, shell: &mut ShellModel, edit: impl FnOnce(&mut RuleDraft)) {
    let draft = rule_draft(model);
    assert!(draft.is_some(), "the task is open");
    let Some(mut draft) = draft else { return };
    edit(&mut draft);
    model.apply(shell, SpendingIntent::EditRule(draft));
}

#[test]
fn a_rule_is_refused_until_its_values_are_typed_and_a_switch_of_measure_asks_for_them_again() {
    // Moved from the inline editor, which held the draft until it was complete (#502): the task refuses at its confirm,
    // beside each field still to type.
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    assert_eq!(model.rule(), SpendingRuleItem::None);
    let generation = shell.generation();

    // Turned on with nothing typed: refused, nothing made up, and what is to type is said.
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| d.kind = RuleKind::Guardrail);
    model.take_said();
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert_eq!(refused(&model), [RuleField::Trigger, RuleField::Release, RuleField::Cut], "beside each field");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Type ")), "what is to type is announced: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");

    // The portfolio against the plan: released at or above the trigger, so a rule the core would act on.
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(0.8);
        d.release = Some(0.9);
        d.cut = Some(0.1);
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none() && shell.generation() > generation, "complete, it is committed");
    model.refresh(&shell);
    assert!(matches!(model.rule(), SpendingRuleItem::Guardrail { .. }));

    // Another measure: its trigger and release mean something else, so they are asked for again.
    let generation = shell.generation();
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| d.measure = MeasureKind::WithdrawalRate);
    let draft = rule_draft(&model).expect("the task is open");
    assert!(draft.trigger.is_none() && draft.release.is_none());
    assert!(draft.cut.is_some(), "the cut means the same under either measure");
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert_eq!(refused(&model), [RuleField::Trigger, RuleField::Release], "refused");
    assert_eq!(shell.generation(), generation, "nothing was committed");

    // Restored in steps: the step is needed too.
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(1.1);
        d.release = Some(0.9);
        d.restore = RestoreKind::InSteps;
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert_eq!(refused(&model), [RuleField::Step], "the step is needed");
    assert_eq!(shell.generation(), generation);
    edit(&mut model, &mut shell, |d| d.step = Some(0.25));
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none() && shell.generation() > generation, "{:?}", model.rule_task());
}

#[test]
fn a_release_on_the_wrong_side_of_the_trigger_is_refused_beside_it_and_said_not_sent() {
    // Moved from the inline editor, which held it (#502).
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    // The portfolio against the plan falls when things go badly: a release below the trigger never comes.
    edit(&mut model, &mut shell, |d| {
        d.kind = RuleKind::Guardrail;
        d.trigger = Some(1.2);
        d.release = Some(0.8);
        d.cut = Some(0.1);
    });
    model.take_said();
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert_eq!(shell.generation(), generation, "nothing was committed");
    let problems = model.rule_task().map(|t| t.problems.clone()).unwrap_or_default();
    let why = problems.iter().find(|(f, _)| *f == RuleField::Release).map(|(_, why)| why.clone());
    assert!(why.as_deref().is_some_and(|p| p.contains("release")), "the task says why, beside it: {problems:?}");
    assert!(why.is_some_and(|p| model.take_said().contains(&p)), "and announces it");
    let draft = rule_draft(&model).expect("the task stays open");
    assert_eq!((draft.trigger, draft.release), (Some(1.2), Some(0.8)), "with what was typed");
}

#[test]
fn a_restore_at_once_drops_the_step_and_a_release_at_the_trigger_is_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| {
        d.kind = RuleKind::Guardrail;
        d.restore = RestoreKind::InSteps;
        d.step = Some(0.25);
    });
    // Restored at once, there is no step: none is kept to come back with a stepped restore unasked.
    edit(&mut model, &mut shell, |d| d.restore = RestoreKind::AtOnce);
    assert_eq!(rule_draft(&model).and_then(|d| d.step), None, "the step goes with the stepped restore");
    // A release at the trigger is on neither wrong side (docs/07 §7.9: the core acts on release >= trigger for the
    // portfolio measure), as the editor allowed: saved.
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(0.85);
        d.release = Some(0.85);
        d.cut = Some(0.1);
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none(), "saved: {:?}", model.rule_task().map(|t| &t.problems));
    model.refresh(&shell);
    let saved = matches!(model.rule(), SpendingRuleItem::Guardrail { trigger, release, restore: RestoreItem::AtOnce, .. }
        if trigger == release);
    assert!(saved, "{:?}", model.rule());
    // The same under the withdrawal rate, released at or below its trigger.
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| d.measure = MeasureKind::WithdrawalRate);
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(1.2);
        d.release = Some(1.2);
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none(), "saved: {:?}", model.rule_task().map(|t| &t.problems));
    Ok(())
}

#[test]
fn a_switch_of_measure_keeps_when_the_rule_stops_applying() -> Got<()> {
    // Moved from the inline editor (#502).
    let (_dir, mut shell) = uk_shell()?;
    // Set from outside the screen, as the command line would.
    let rule = SpendingRuleItem::Guardrail {
        measure: GuardrailMeasureItem::WithdrawalRate { until: Some(Boundary::PlanEnd) },
        trigger: 1.2,
        release: 1.0,
        cut: 0.1,
        restore: Default::default(),
    };
    set_rule(&mut shell, &rule)?;
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| d.measure = MeasureKind::PlannedPath);
    edit(&mut model, &mut shell, |d| d.measure = MeasureKind::WithdrawalRate);
    let draft = rule_draft(&model).ok_or("the task is open")?;
    assert!(model.dropped_until_text(&draft).is_none(), "back under the withdrawal rate, nothing is dropped");
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(1.3);
        d.release = Some(1.1);
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none(), "{:?}", model.rule_task());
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
    // Moved from the inline editor (#502).
    let (_dir, mut shell) = uk_shell()?;
    let person = screen(&mut shell).people().first().ok_or("a person")?.id.clone();
    let rule = SpendingRuleItem::Guardrail {
        measure: GuardrailMeasureItem::WithdrawalRate { until: Some(Boundary::AtRetirement(person)) },
        trigger: 1.2,
        release: 1.0,
        cut: 0.1,
        restore: Default::default(),
    };
    set_rule(&mut shell, &rule)?;
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    edit(&mut model, &mut shell, |d| d.measure = MeasureKind::PlannedPath);
    let draft = rule_draft(&model).ok_or("the task is open")?;
    assert!(draft.trigger.is_none(), "the switch waits for its trigger and release");
    let warning = model.dropped_until_text(&draft).ok_or("the task says the end will be dropped")?;
    assert!(model.take_said().contains(&warning), "and announces it, before anything is committed");
    model.refresh(&shell);
    assert_eq!(model.rule(), rule, "nothing is committed yet");

    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(0.8);
        d.release = Some(0.9);
    });
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none(), "{:?}", model.rule_task());
    let said = model.take_said();
    assert!(!said.contains(&warning), "said once, not again at the commit: {said:?}");
    assert!(said.iter().any(|s| s.contains("no longer stops applying")), "the commit says what it dropped: {said:?}");
    model.refresh(&shell);
    let planned =
        matches!(model.rule(), SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::PlannedPath, .. });
    assert!(planned, "{:?}", model.rule());

    // An end at the plan's end is no end to drop: the rule applies to the end of the plan under either measure.
    let mut draft = draft;
    draft.until = Some(Boundary::PlanEnd);
    assert!(model.dropped_until_text(&draft).is_none(), "an end at the plan's end drops nothing");
    Ok(())
}

/// The shell's Spending run, finished, as the screen reads it.
fn results(shell: &mut ShellModel) -> Option<SpendingResults> {
    let run = shell.spending()?;
    run.wait();
    run.model()
}

#[test]
fn the_tile_says_whether_a_rule_is_set_and_when_the_last_run_set_it_aside() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    // As the hub reads it: from the last run, once it has finished.
    let status = |model: &SpendingModel, shell: &mut ShellModel| {
        results(shell);
        model.rule_tile_status(settled_set_aside(shell.spending().map(|r| &*r)).as_ref()).text()
    };
    assert_eq!(status(&model, &mut shell), "No rule set");
    // The sample has no discretionary spending, so the run sets a guardrail aside.
    turn_on_guardrail(&mut model, &mut shell);
    model.refresh(&shell);
    let set_aside = status(&model, &mut shell);
    assert!(set_aside.starts_with("Needs attention: "), "{set_aside}");
    assert!(set_aside.contains("discretionary"), "with the reason in a few words: {set_aside}");
    let sentence = results(&mut shell).and_then(|r| r.rule_set_aside).ok_or("the run set it aside")?;
    let sentence = retirecraft_ui::screens::spending_run::set_aside_text(&sentence).sentence;
    assert!(set_aside.len() < sentence.len(), "fewer words than the run's own sentence: {set_aside} / {sentence}");
    // While another run is going, the last one's results may be of another rule: the tile claims no attention.
    shell.rerun_spending();
    let going = shell.spending().map(|r| &*r);
    assert!(going.is_some_and(|r| r.running()), "a run is going");
    let now = model.rule_tile_status(settled_set_aside(going).as_ref()).text();
    assert_eq!(now, "A guardrail is set", "not the attention of a run that may be stale");
    // Nor after a cancelled run, whose results shown are of the run before it.
    let cancelled = shell.spending().map(|r| {
        r.cancel();
        r.wait();
        &*r
    });
    assert!(cancelled.is_some_and(|r| r.cancelled()), "the run was cancelled");
    assert_eq!(model.rule_tile_status(settled_set_aside(cancelled).as_ref()).text(), "A guardrail is set");
    shell.rerun_spending();
    // With something to cut, the rule acts.
    add_discretionary(&mut model, &mut shell, "Holidays", 8_000.0);
    model.refresh(&shell);
    assert_eq!(status(&model, &mut shell), "A guardrail is set");
    Ok(())
}

#[test]
fn setting_the_rule_saves_nothing_until_its_one_confirm_and_one_undo_takes_it_back() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let before = model.rule();
    let generation = shell.generation();
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    assert_eq!(rule_draft(&model).map(|d| d.kind), Some(RuleKind::None), "the task starts from the plan's rule");
    edit(&mut model, &mut shell, |d| d.kind = RuleKind::Guardrail);
    edit(&mut model, &mut shell, |d| {
        d.trigger = Some(0.8);
        d.release = Some(0.9);
        d.cut = Some(0.2);
        d.restore = RestoreKind::InSteps;
        d.step = Some(0.5);
    });
    assert_eq!(shell.generation(), generation, "the draft changes nothing");
    model.take_said();
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none(), "the task closes: {:?}", model.rule_task());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Saved the spending rule of")), "the live region says so: {said:?}");
    model.refresh(&shell);
    let set = model.rule();
    assert!(matches!(set, SpendingRuleItem::Guardrail { restore: RestoreItem::InSteps(_), .. }), "{set:?}");
    // One command: one Undo takes the whole rule back.
    shell.apply(Intent::Undo);
    model.refresh(&shell);
    assert_eq!(model.rule(), before, "one undo takes the whole change back");
    // Confirmed with nothing changed, it closes and says so.
    model.apply(&mut shell, SpendingIntent::OpenRuleTask);
    model.take_said();
    let generation = shell.generation();
    model.apply(&mut shell, SpendingIntent::ConfirmRule);
    assert!(model.rule_task().is_none() && shell.generation() == generation, "nothing is sent");
    assert!(model.take_said().iter().any(|s| s == "Nothing was changed."), "and the live region says so");
    Ok(())
}

#[test]
fn the_task_belongs_to_its_plan_and_what_if_mode_and_closes_on_the_rule_changed_elsewhere_only() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let typed = |model: &mut SpendingModel, shell: &mut ShellModel| {
        model.apply(shell, SpendingIntent::OpenRuleTask);
        edit(model, shell, |d| d.kind = RuleKind::Guardrail);
        model.take_said();
    };
    // What-if switched on, then off.
    for on in [true, false] {
        typed(&mut model, &mut shell);
        shell.apply(Intent::SetWhatIf(on));
        model.refresh(&shell);
        assert!(model.rule_task().is_none(), "what-if switched to {on} closes the task");
        let words = if on { "What-if was switched on" } else { "What-if was switched off" };
        let said = model.take_said();
        assert!(said.iter().any(|s| s.contains(words) && s.contains("not saved")), "and says so: {said:?}");
    }
    // Another plan.
    typed(&mut model, &mut shell);
    let first = shell.scenario().ok_or("a scenario")?.to_owned();
    let other = read_household(&shell)?.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first);
    shell.apply(Intent::SelectScenario(other.ok_or("another scenario")?));
    model.refresh(&shell);
    assert!(model.rule_task().is_none(), "the plan changed closes the task");
    assert!(model.take_said().iter().any(|s| s.contains("The plan changed")), "and says so");
    shell.apply(Intent::SelectScenario(first));
    model.refresh(&shell);
    // An expense changed elsewhere leaves it open, with what was typed.
    typed(&mut model, &mut shell);
    let mut other = screen(&mut shell);
    add_discretionary(&mut other, &mut shell, "Holidays", 1_000.0);
    model.refresh(&shell);
    assert_eq!(rule_draft(&model).map(|d| d.kind), Some(RuleKind::Guardrail), "an expense is not the task's");
    // The rule changed elsewhere, as by the command line, closes it.
    set_rule(&mut shell, &planned_path())?;
    model.refresh(&shell);
    assert!(model.rule_task().is_none(), "the rule changed elsewhere closes the task");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("changed elsewhere") && s.contains("not saved")), "{said:?}");
    assert_eq!(model.rule(), planned_path(), "and the change made elsewhere stands");
    Ok(())
}

/// The value of the field named `label`, as a screen reader hears it.
fn field_value(window: &Fixture, label: &str) -> String {
    let tree = window.tree();
    window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default()
}

/// Types `text` into the field named `label`, by keyboard, and commits it.
fn type_into(window: &mut Fixture, label: &str, text: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// Opens the task from its tile by keyboard: its heading takes the focus.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, RULE_TILE);
    assert!(focused_name(window).starts_with(RULE_TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(focused_name(window), RULE_HEADING, "the tile opens the task, its heading taking the focus");
}

/// Whether the task is open: its confirm is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label(CONFIRM).is_some()
}

const CONFIRM: &str = "Save the spending rule";
const CUT: &str = "Cut to discretionary spending";
const TRIGGER: &str = "Cut when the portfolio falls below this share of the plan";
const RELEASE: &str = "Restore when the portfolio is back above this share of the plan";

/// The spending window over a plan whose rule is `rule`, its first run landed before it is drawn and the run's toasts
/// taken unshown: an open toast takes Escape first.
fn settled_window(rule: &SpendingRuleItem) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    set_rule(&mut model, rule)?;
    model.apply(Intent::Show(View::SpendingRule));
    assert!(polled_until(&mut model, landed), "the run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::SpendingRule);
    Ok((dir, window, shell))
}

/// The rule the plan holds.
fn held(shell: &Rc<RefCell<Shell>>) -> SpendingRuleItem {
    screen(&mut shell.borrow_mut().model).rule()
}

#[test]
fn a_rule_saved_by_keyboard_is_said_in_the_live_region_and_the_focus_goes_back_to_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    open_task(&mut window);
    let names: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(window.by_label("Which rule").is_some(), "the task asks the rule first: {names:?}");
    type_into(&mut window, CUT, "25");
    assert_eq!(held(&shell), planned_path(), "nothing is saved before the confirm");
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(said.iter().any(|s| s.starts_with("Saved the spending rule of")), "the live region says so: {said:?}");
    window.idle(4);
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(RULE_TILE), "the focus goes back to its tile: {}", focused_name(&window));
    let cut = match held(&shell) {
        SpendingRuleItem::Guardrail { cut, .. } => cut,
        SpendingRuleItem::None => 0.0,
    };
    assert!(cut > 0.2, "the cut typed is saved: {cut}");
    Ok(())
}

#[test]
fn a_refused_confirm_keeps_what_was_typed_and_says_why_beside_the_release() -> Got<()> {
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    // Below the trigger of 80%: the portfolio measure would never release it.
    type_into(&mut window, RELEASE, "70");
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    let why = said.iter().find(|s| s.starts_with("The release has to be at or above the trigger"));
    let why = why.ok_or_else(|| format!("the refusal is said: {said:?}"))?.clone();
    assert!(task_open(&window), "the task stays open");
    assert!(field_value(&window, RELEASE).contains("70"), "with what was typed: {}", field_value(&window, RELEASE));
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.contains(&why), "and the task shows why: {texts:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    // A trigger moved below the release answers the refusal: what was said beside the release goes (#515 review).
    type_into(&mut window, TRIGGER, "60");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(!texts.contains(&why), "the refusal no longer stands: {texts:?}");
    Ok(())
}

#[test]
fn cancel_back_and_escape_ask_first_after_typing_and_close_at_once_with_nothing_typed() -> Got<()> {
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    let generation = shell.borrow().model.generation();
    // Cancel after typing asks; Keep editing gives the focus back to Cancel.
    open_task(&mut window);
    type_into(&mut window, CUT, "25");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let keep = window.by_label("Keep editing").ok_or("Cancel after typing asks first")?;
    window.click(&keep).idle(4);
    assert!(task_open(&window) && field_value(&window, CUT).contains("25"), "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    // Escape while the question is open answers only the question: what was typed stays.
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "asked again");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_none(), "Escape closes the question");
    assert!(task_open(&window) && field_value(&window, CUT).contains("25"), "and keeps the task as it was");
    // Back asks too; Discard closes the task with nothing changed.
    let reached = tab_to(&mut window, "Back to Spending");
    assert!(focused_name(&window).starts_with("Back to Spending"), "Tab reaches Back: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        if let Some(discard) = window.by_label("Discard") {
            window.click(&discard);
        }
    });
    assert!(!task_open(&window), "Discard closes the task");
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and says so: {said:?}");
    window.idle(4);
    assert!(focused_name(&window).starts_with(RULE_TILE), "the focus goes back to the tile: {}", focused_name(&window));
    // Opened again, nothing is typed: Escape on the heading closes it at once.
    open_task(&mut window);
    assert!(field_value(&window, CUT).contains("10"), "the task opens afresh on the plan's rule");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(RULE_TILE), "after Escape: {}", focused_name(&window));
    // Escape in a field after typing asks, as Cancel does.
    open_task(&mut window);
    type_into(&mut window, CUT, "25");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field asks first");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed throughout");
    Ok(())
}

#[test]
fn leaving_in_the_pass_the_cut_is_typed_asks_first() -> Got<()> {
    // The cut typed in the pass the task is left in counts as typed, though the task does not hold it yet.
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    let reached = tab_to(&mut window, CUT);
    assert!(focused_name(&window).starts_with(CUT), "Tab reaches {CUT}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND);
    // The cut is typed and committed with Enter, and Escape pressed, in one pass: the task does not hold the cut yet.
    let key = |key: Key, pressed: bool| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    window.frame(vec![Event::Text("25".to_owned()), key(Key::Enter, true), key(Key::Escape, true)]);
    window.frame(vec![key(Key::Enter, false), key(Key::Escape, false)]).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "leaving asks before dropping what was just typed");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_changes_and_the_tile_takes_the_focus() -> Got<()> {
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    let rules = |shell: &Rc<RefCell<Shell>>| -> Vec<SpendingRuleItem> {
        let household = read_household(&shell.borrow().model).map(|r| r.household);
        household.map(|h| h.scenarios.into_iter().map(|s| s.spending_rule).collect()).unwrap_or_default()
    };
    let before = rules(&shell);
    open_task(&mut window);
    type_into(&mut window, CUT, "25");
    let other = {
        let model = &shell.borrow().model;
        let first = model.scenario().ok_or("a scenario")?.to_owned();
        let reading = read_household(model)?;
        reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first).ok_or("another scenario")?
    };
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    window.idle(2);
    assert!(focused_name(&window).starts_with(RULE_TILE), "the tile takes the focus: {}", focused_name(&window));
    assert_eq!(rules(&shell), before, "what was typed was saved into neither plan");
    Ok(())
}

#[test]
fn a_link_to_the_expense_task_keeps_the_rule_task_with_something_typed_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = settled_window(&planned_path())?;
    open_task(&mut window);
    type_into(&mut window, CUT, "25");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(AddForm::Expense);
        window.idle(4);
    });
    let kept = said.iter().any(|s| s.starts_with("Set the spending rule is still open"));
    assert!(kept, "the live region says why the task is still open: {said:?}");
    assert_eq!(shell.borrow().model.view(), View::SpendingRule, "the kept task's tab is shown (#508)");
    assert!(task_open(&window) && field_value(&window, CUT).contains("25"), "what was typed is kept");
    assert_eq!(focused_name(&window), RULE_HEADING, "and the task's heading takes the focus");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.starts_with("Set the spending rule is still open")), "it says why: {texts:?}");
    // With nothing typed, the link opens the expense task in its place.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    open_task(&mut window);
    shell.borrow_mut().model.ask_form(AddForm::Expense);
    window.idle(4);
    assert!(!task_open(&window), "the rule task with nothing typed gives way");
    assert_eq!(shell.borrow().model.view(), View::Expenses, "the link lands on Expenses (#508)");
    assert_eq!(focused_name(&window), HEADING, "to the expense task, its heading taking the focus");
    Ok(())
}

/// The lead's ruling: at the reference window size, 1920×1080, the tiles are seen without scrolling (ui-style-guide
/// §2). The rule's tile and the search's are on the Spending rule tab, the expense tile on Expenses (#508), whose own
/// test checks it.
#[test]
fn both_tiles_are_in_view_without_scrolling_at_1920_by_1080() -> Got<()> {
    // The run is cancelled before it lands, so nothing below the tiles is as wide as the page, as in the picture where
    // the expense tile spilled past its cell (#515 review): the grid takes the width it is given by itself.
    let (_dir, mut model) = quick_shell()?;
    set_rule(&mut model, &planned_path())?;
    model.apply(Intent::Show(View::SpendingRule));
    model.apply(Intent::CancelRun);
    let (mut window, _shell) = window_over(model, View::SpendingRule);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let tree = window.tree();
    let bounds = |name: &str| {
        tree.with_role(Role::Node(AccessRole::Group))
            .into_iter()
            .find(|k| tree.name_of(*k) == Some(name))
            .and_then(|k| tree.bounds_of(k))
    };
    let region = bounds("Spending rule").ok_or("the screen's region")?;
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert!(bounds(TILE).is_none(), "the expense tile is on Expenses, not here");
    let rule = bounds(RULE_TILE).ok_or("the rule tile's panel")?;
    assert!(rule.top() >= region.top() && rule.bottom() <= region.bottom(), "the tile is in view: {rule:?} {region:?}");
    // Each tile stays inside the screen's region across: a grid takes the width it is given, whatever else the hub
    // shows (#515 review).
    assert!(rule.right() <= region.right(), "the rule's tile is not cut at the right: {rule:?} {region:?}");
    // The rule's grid also holds the search's tile (#503), beside the rule's in the same row: each has the same room,
    // so one wider than the other spilled past its cell.
    let search = bounds(SEARCH_TILE).ok_or("the search tile's panel")?;
    assert!(search.right() <= region.right(), "nor the search's: {search:?} {region:?}");
    assert!(search.bottom() <= region.bottom(), "the search's tile is in view: {search:?} {region:?}");
    assert!(search.left() >= rule.right(), "the search's tile sits beside the rule's: {rule:?} {search:?}");
    assert!((search.width() - rule.width()).abs() < 1.0, "the tiles are as wide as each other: {rule:?} {search:?}");
    Ok(())
}
