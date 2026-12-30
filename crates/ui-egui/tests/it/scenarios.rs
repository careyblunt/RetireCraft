//! The Scenarios screen: its view model run headless over the England sample (docs/07 §11.7 C11), the comparison it
//! reads (C2, C3), the what-if sliders (C4), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, sample_shell, tab_to, uk_household, uk_shell};
use crate::outline::reading_order;
use crate::uk::measured_window;
use crate::{RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::Assumption;
use retirecraft_ops::sample;
use retirecraft_ops::{call, scenarios as ops_scenarios};
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::compare::CompareAsk;
use retirecraft_ui::screens::data::{
    Boundary, ConversionData, ConversionRuleData, Growth, PersonPolicyItem, RegionMoveData,
};
use retirecraft_ui::screens::scenarios::{
    Comparison, ManageDraft, MoveDraft, PlanDraft, PlanTaskKind, ScenariosIntent, ScenariosModel,
};
use retirecraft_ui::screens::scenarios_view::ScenariosScreen;
use retirecraft_ui::screens::withdrawals::{WithdrawalsIntent, WithdrawalsModel};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// Opens the task `kind` on `model`, lets `edit` change what its fields hold, and confirms it: what a user does in the
/// task, as the model sees it. The task stays open when the confirm is refused.
pub fn through_task(
    model: &mut ScenariosModel,
    shell: &mut ShellModel,
    kind: PlanTaskKind,
    edit: impl FnOnce(&mut PlanDraft),
) {
    model.apply(shell, ScenariosIntent::OpenTask(kind));
    let opened = model.task().map(|t| t.draft.clone());
    assert!(opened.is_some(), "the task opens");
    let mut draft = opened.unwrap_or_else(|| PlanDraft::Manage(ManageDraft::of("", "", false)));
    edit(&mut draft);
    model.apply(shell, ScenariosIntent::EditTask(draft));
    model.apply(shell, ScenariosIntent::ConfirmTask);
}

/// [`through_task`] for "Copy, rename or delete a plan", copying `from` under `name`.
pub fn copy_through_task(model: &mut ScenariosModel, shell: &mut ShellModel, from: &str, name: &str) {
    let named = model.name_of(from);
    through_task(model, shell, PlanTaskKind::Manage, |draft| {
        let mut copy = ManageDraft::of(from, &named, true);
        copy.name = name.to_owned();
        *draft = PlanDraft::Manage(copy);
    });
}

fn screen(shell: &ShellModel) -> ScenariosModel {
    let mut model = ScenariosModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The comparison of `ask`, run to its end.
fn compared(shell: &mut ShellModel, model: &ScenariosModel, ask: CompareAsk) -> Got<Comparison> {
    let run = shell.compare(ask).ok_or("a comparison of two scenarios runs")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the comparison failed: {} ({})", failure.message, failure.code).into());
    }
    let landed = run.landed().ok_or("the comparison landed")?;
    Ok(model.comparison(landed))
}

fn line<'a>(comparison: &'a Comparison, label: &str) -> Option<&'a retirecraft_ui::screens::scenarios::CompareLine> {
    comparison.assumptions.iter().chain(&comparison.results).find(|l| l.label.contains(label))
}

/// The saved household, as JSON, read on the shell's own session: never the what-if copy.
fn saved(shell: &ShellModel) -> Got<Value> {
    Ok(call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }))?)
}

#[test]
fn the_comparison_reads_as_the_screens_typed_result_says_what_differs_and_never_ranks() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = screen(&shell);
    let ask = model.ask().expect("two scenarios are compared");
    assert_eq!(ask.scenarios.first().map(String::as_str), model.scenario(), "the current scenario comes first");
    let comparison = compared(&mut shell, &model, ask).expect("the comparison runs");
    assert_eq!(comparison.columns.len(), 2);
    assert!(!comparison.results.is_empty(), "the key results are shown");
    let retirement = line(&comparison, "Ellis (sample) retires").expect("each person's retirement is a line");
    assert!(retirement.differs, "retiring at 60 and at 67 differ: {retirement:?}");
    assert!(comparison.results.iter().any(|l| l.differs), "so do some results");
    let words: Vec<String> = comparison
        .results
        .iter()
        .chain(&comparison.assumptions)
        .flat_map(|l| std::iter::once(l.label.clone()).chain(l.cells.iter().cloned()))
        .map(|w| w.to_lowercase())
        .collect();
    for ranking in ["better", "best", "worse", "recommend", "should"] {
        assert!(words.iter().all(|w| !w.contains(ranking)), "R17: no {ranking:?} in {words:?}");
    }
}

#[test]
fn a_copy_compares_the_same_as_the_scenario_it_copies() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let from = model.scenario().expect("a current scenario").to_owned();
    copy_through_task(&mut model, &mut shell, &from, "Copy to try");
    assert_eq!(model.problem(), None);
    assert!(model.task().is_none(), "the task closes");
    let copy = model.scenarios().iter().find(|s| s.name == "Copy to try").map(|s| s.id.clone());
    let copy = copy.expect("the copy is listed");
    let comparison = compared(&mut shell, &model, CompareAsk { scenarios: vec![from, copy], paths: false })
        .expect("the comparison runs");
    let differ: Vec<&str> = comparison
        .results
        .iter()
        .chain(&comparison.assumptions)
        .filter(|l| l.differs)
        .map(|l| l.label.as_str())
        .collect();
    assert_eq!(differ, Vec::<&str>::new(), "a copy differs in nothing");
}

#[test]
fn a_copy_without_a_name_is_not_made_and_the_screen_says_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let count = model.scenarios().len();
    let from = model.scenario().expect("a current scenario").to_owned();
    copy_through_task(&mut model, &mut shell, &from, "  ");
    assert!(model.problem().is_some() && model.task().is_some(), "the task stays open and says why");
    assert!(!model.take_said().is_empty(), "and it is announced");
    assert_eq!(model.scenarios().len(), count);
    assert!(!shell.unsaved());
}

#[test]
fn deleting_a_scenario_previews_first_and_only_the_confirm_deletes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, ScenariosIntent::AskDelete("retire-at-67".to_owned()));
    assert!(model.removal().is_some(), "the question is asked");
    assert!(!shell.unsaved(), "nothing is deleted yet");
    model.apply(&mut shell, ScenariosIntent::CancelDelete);
    assert!(model.removal().is_none() && model.scenarios().iter().any(|s| s.id == "retire-at-67"));
    model.apply(&mut shell, ScenariosIntent::AskDelete("retire-at-67".to_owned()));
    model.apply(&mut shell, ScenariosIntent::ConfirmDelete);
    assert!(model.scenarios().iter().all(|s| s.id != "retire-at-67"), "the confirm deletes it");
    assert!(model.ask().is_none(), "one scenario left has nothing to be compared with");
}

#[test]
fn trying_a_change_turns_the_what_if_mode_on_and_holds_its_change_unsaved() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = model.sliders().expect("the sliders show");
    let ellis = before.ages.iter().find(|a| a.person == "ellis").map(|a| a.age).expect("Ellis retires");
    assert!(!shell.what_if(), "the mode is off to begin with");
    through_task(&mut model, &mut shell, PlanTaskKind::Try, |draft| {
        if let PlanDraft::Try(t) = draft {
            for (person, age) in &mut t.ages {
                if person == "ellis" {
                    *age = ellis + 2;
                }
            }
            t.spending = 1.2;
            t.shift = 0.01;
        }
    });
    assert_eq!(model.problem(), None);
    assert!(model.task().is_none(), "the confirm closed the task");
    assert!(shell.what_if(), "the confirm turned the what-if mode on");
    assert!(!shell.what_if_edits().is_empty(), "the changes are held");
    model.refresh(&shell);
    let after = model.sliders().expect("the sliders show");
    assert!(after.ages.iter().any(|a| a.person == "ellis" && a.age > ellis), "the slider shows the later age");
    assert!(after.spending > 1.0, "spending is above the saved: {}", after.spending);
    assert!(after.return_shift > 0.0, "returns are above the saved: {}", after.return_shift);

    let household = saved(&shell).expect("the saved household reads");
    let original = uk_household().expect("the sample reads");
    let retirement = |h: &Value| h["scenarios"][0]["people"]["ellis"]["retirement"].clone();
    assert_eq!(retirement(&household["household"]), retirement(&original), "the saved household keeps its own");
    assert!(!shell.unsaved(), "nothing is saved");
}

/// Adds a move to Scotland at Ellis's retirement, in the task "Moves between regions".
pub fn add_move(model: &mut ScenariosModel, shell: &mut ShellModel) {
    through_task(model, shell, PlanTaskKind::Moves, |draft| {
        if let PlanDraft::Moves(moves) = draft {
            moves.new = MoveDraft { from: Some(Boundary::AtRetirement("ellis".to_owned())), region: "sct".to_owned() };
        }
    });
}

#[test]
fn a_move_is_placed_on_the_timeline_and_can_be_removed() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    add_move(&mut model, &mut shell);
    assert_eq!(model.problem(), None);
    let moves = model.moves();
    assert_eq!(moves.len(), 1);
    assert!(moves.iter().all(|m| m.month.is_some()), "the timeline places the move: {moves:?}");
    through_task(&mut model, &mut shell, PlanTaskKind::Moves, |draft| {
        if let PlanDraft::Moves(moves) = draft {
            moves.moves.remove(0);
        }
    });
    assert!(model.moves().is_empty());
}

#[test]
fn a_comparison_started_before_an_edit_is_dropped_unseen() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = screen(&shell);
    let ask = model.ask().expect("two scenarios are compared");
    assert!(shell.compare(ask).is_some(), "the comparison starts");
    let rename = json!({ "household": UK, "id": "retire-at-67", "name": "Retire later" });
    shell.command(ops_scenarios::RENAME_SCENARIO, rename).expect("the rename is taken");
    // However soon the run finishes, it read the household before the rename.
    assert!(wait_until(RUN_TIMEOUT, || {
        shell.poll();
        shell.compare_run().is_some_and(|r| !r.working())
    }));
    let run = shell.compare_run().expect("the run is kept");
    assert!(run.landed().is_none() && run.runs() == 0, "its result is never shown");
}

#[test]
fn cancel_stops_a_comparison_and_nothing_lands() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = screen(&shell);
    // The paths make the run long enough to be cancelled while it runs.
    let ask = CompareAsk { paths: true, ..model.ask().expect("two scenarios are compared") };
    assert!(shell.compare(ask).is_some_and(|r| r.working()), "the comparison starts");
    shell.apply(Intent::CancelRun);
    assert!(wait_until(RUN_TIMEOUT, || {
        shell.poll();
        shell.compare_run().is_some_and(|r| !r.working())
    }));
    let run = shell.compare_run().expect("the run is kept");
    assert!(run.cancelled() && run.landed().is_none(), "Cancel stopped it before it landed");
}

/// The codes of the warnings the panel lists under the comparison's own heading.
fn side_by_side(shell: &ShellModel) -> Vec<String> {
    let groups = shell.current_warnings().unwrap_or_default();
    groups
        .iter()
        .filter(|(title, _)| title.starts_with("Scenarios side by side"))
        .flat_map(|(_, warnings)| warnings.iter().map(|w| w.code.clone()))
        .collect()
}

/// Adds a conversion that ends before it starts: the projection sets it aside, with a warning (R15).
pub fn add_backwards_conversion(shell: &mut ShellModel) {
    let backwards = ConversionData {
        from: "ellis-dc".to_owned(),
        to: "ellis-cash".to_owned(),
        rule: ConversionRuleData::Fixed { amount: 5000.0, growth: Growth::Inflation { floor: None, cap: None } },
        start: Boundary::PlanEnd,
        end: Boundary::PlanStart,
        pay_tax_from: None,
    };
    let mut withdrawals = WithdrawalsModel::default();
    withdrawals.refresh(shell);
    withdrawals.apply(shell, WithdrawalsIntent::SetConversions(vec![backwards]));
    assert_eq!(withdrawals.problem(), None);
}

#[test]
fn a_comparisons_warnings_are_kept_said_and_counted_once() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    add_backwards_conversion(&mut shell);
    let model = screen(&shell);
    let ask = CompareAsk { paths: false, ..model.ask().expect("two scenarios are compared") };
    let before = shell.warning_count().unwrap_or_default();
    shell.take_announcements();
    assert!(shell.compare(ask).is_some(), "the comparison starts");
    // Polled as the window polls it, so the run is taken and said as it lands.
    assert!(wait_until(RUN_TIMEOUT, || {
        shell.poll();
        shell.compare_run().is_some_and(|r| r.runs() > 0 && !r.working())
    }));
    let codes = side_by_side(&shell);
    assert!(codes.iter().any(|c| c.starts_with("conversion_")), "the panel lists the comparison's: {codes:?}");
    assert!(shell.warning_count().unwrap_or_default() > before, "and the count has them");
    let said = shell.take_announcements();
    assert!(said.iter().any(|s| s.contains("new warning")), "the update says they are new: {said:?}");

    // The scenario's own run says the same: it is listed and counted under that run alone.
    shell.cash_flow().expect("the Cash flow run starts").wait();
    shell.poll();
    let codes = side_by_side(&shell);
    assert!(codes.iter().all(|c| !c.starts_with("conversion_")), "not again under the comparison: {codes:?}");
}

/// Runs the comparison of `ask` again as the window does after an edit: polled first, so the stale run is dropped,
/// then asked for and polled until it lands. Gives the "N new warnings" toasts and the announcements it made.
fn rerun_compare(shell: &mut ShellModel, ask: &CompareAsk) -> Got<(Vec<String>, Vec<String>)> {
    shell.poll();
    shell.take_toasts();
    shell.take_announcements();
    let runs = shell.compare(ask.clone()).map(|r| r.runs()).ok_or("the comparison runs again")?;
    assert!(wait_until(RUN_TIMEOUT, || {
        shell.poll();
        shell.compare_run().is_some_and(|r| r.runs() > runs && !r.working())
    }));
    let toasts = shell.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).map(|t| t.text).collect();
    Ok((toasts, shell.take_announcements()))
}

/// Renames the second scenario: an edit that changes no warning.
pub fn rename(shell: &mut ShellModel, name: &str) -> Got<()> {
    let args = json!({ "household": UK, "id": "retire-at-67", "name": name });
    shell.command(ops_scenarios::RENAME_SCENARIO, args)?;
    Ok(())
}

#[test]
fn an_edit_that_changes_no_warning_does_not_say_the_comparisons_again() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_backwards_conversion(&mut shell);
    let ask = CompareAsk { paths: false, ..screen(&shell).ask().ok_or("two scenarios are compared")? };
    let (toasts, _) = rerun_compare(&mut shell, &ask)?;
    assert!(!toasts.is_empty(), "the first comparison's warnings are new");
    for name in ["Retire later", "Retire later still"] {
        rename(&mut shell, name)?;
        let (toasts, said) = rerun_compare(&mut shell, &ask)?;
        assert!(toasts.is_empty(), "after renaming to {name}, nothing is toasted: {toasts:?}");
        assert!(said.iter().all(|s| !s.contains("new warning")), "nor announced as new: {said:?}");
    }
    Ok(())
}

#[test]
fn a_warning_an_edit_brings_is_still_said_by_the_next_comparison() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let ask = CompareAsk { paths: false, ..screen(&shell).ask().ok_or("two scenarios are compared")? };
    rerun_compare(&mut shell, &ask)?;
    add_backwards_conversion(&mut shell);
    let (toasts, said) = rerun_compare(&mut shell, &ask)?;
    assert!(!toasts.is_empty(), "the conversion's warning is toasted");
    assert!(said.iter().any(|s| s.contains("new warning")), "and announced as new: {said:?}");
    Ok(())
}

/// The heading of a task's screen: the hub's name, then the task in lower case.
fn task_heading(kind: PlanTaskKind) -> &'static str {
    match kind {
        PlanTaskKind::Manage => "Your plans: copy, rename or delete a plan",
        PlanTaskKind::Dates => "Your plans: retirement and life expectancy",
        PlanTaskKind::Figures => "Your plans: inflation and returns",
        PlanTaskKind::Rules => "Your plans: country rules for this plan",
        PlanTaskKind::Moves => "Your plans: moves between regions",
        PlanTaskKind::Try => "Your plans: try a change",
    }
}

/// The bounds of the Plans screen's region, where its content is drawn.
fn plans_region(window: &Fixture) -> Option<craft::egui::Rect> {
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some(View::Scenarios.title()));
    region.and_then(|k| tree.bounds_of(k))
}

/// Clicks the control named `label`, with the pointer. One out of the Plans screen's region is first brought into view,
/// as a user scrolls to it: it is given the focus through its AccessKit node, which scrolls the region to it. A control
/// that is still not in the region after that is refused, not pressed: a layout that hides it is a bug.
pub fn press(window: &mut Fixture, label: &str) -> Got<()> {
    let mut found =
        window.by_label(label).ok_or_else(|| format!("{label} is on the screen: {:?}", control_names(window)))?;
    // Always brought into view first: a control at the very foot of a long task sits under the notice bar.
    if plans_region(window).is_some() {
        window.access(craft::ui::testing::focus::AccessActionKind::Focus, &found).idle(4);
        found = window.by_label(label).ok_or_else(|| format!("{label} is still on the screen"))?;
        let region = plans_region(window);
        if region.is_some_and(|region| !region.contains(found.rect.center())) {
            return Err(format!("{label} is not brought into view: {:?} out of {region:?}", found.rect).into());
        }
    }
    window.click(&found).idle(4);
    Ok(())
}

/// Opens the task `kind` by its tile, with the pointer.
pub fn open_task(window: &mut Fixture, kind: PlanTaskKind) -> Got<()> {
    press(window, kind.title())?;
    if window.by_label(task_heading(kind)).is_none() {
        let seen: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
        return Err(format!("{} opens its task: {seen:?} {:?}", kind.title(), control_names(window)).into());
    }
    Ok(())
}

/// Confirms the open task with its button, which says `label`: the task closes when its commands were taken.
pub fn confirm(window: &mut Fixture, label: &str) -> Got<()> {
    press(window, label)
}

/// The shell over the England sample, showing the Scenarios screen, drawn until the comparison has landed.
fn window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_after(|_| {})
}

/// [`window`], after `setup` has changed the shell first.
fn window_after(setup: impl FnOnce(&mut ShellModel)) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    setup(&mut model);
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 1080.0)).idle(4);
    let landed = wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        shell.borrow().model.compare_run().is_some_and(|r| r.landed().is_some())
    });
    if !landed {
        return Err("the comparison did not land".into());
    }
    fixture.idle(3);
    Ok((dir, fixture, shell))
}

/// The names of the buttons, toggles, fields (number fields among them) and sliders the window shows.
fn control_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let roles = [
        AccessRole::Button,
        AccessRole::TextInput,
        AccessRole::SpinButton,
        AccessRole::ComboBox,
        AccessRole::Slider,
        AccessRole::CheckBox,
    ];
    roles
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// The names more than one control in `names` has, but for "Pick a date": the name craft's date picker gives its
/// calendar button whatever its field is, held for the project lead as a craft-libs finding, as the Income screen's
/// test holds it ([`crate::income::shared_names`]). Each person's retirement month is a date field (#457).
fn duplicates(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    names.iter().filter(|n| *n != "Pick a date" && !seen.insert(n.as_str())).cloned().collect()
}

/// The tasks of the hub, each with the controls its screen is reached by (rule 21), in the tiles' order.
const TASKS: [(PlanTaskKind, &[&str]); 6] = [
    (PlanTaskKind::Manage, &["What to do with it", "New name", "Delete Retire at 60"]),
    (PlanTaskKind::Dates, &["Retirement month: Ellis", "Life expectancy: Ellis"]),
    (PlanTaskKind::Figures, &["Inflation", "Mean yearly return, moderate allocation"]),
    (PlanTaskKind::Rules, &["Marriage Allowance: who transfers it"]),
    (PlanTaskKind::Moves, &["Region moved to"]),
    (PlanTaskKind::Try, &["Retirement age: Ellis", "Spending level", "Return"]),
];

#[test]
fn the_plans_hub_and_each_of_its_tasks_name_their_controls_once_each_and_the_runtime_finds_nothing_wrong() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert_eq!(duplicates(&names), Vec::<String>::new(), "no two controls share a name");
    for (kind, _) in TASKS {
        assert!(names.iter().any(|n| n == kind.title()), "{} is reached by name: {names:?}", kind.title());
    }
    assert!(names.iter().any(|n| n.starts_with("Run simulated paths too")), "{names:?}");
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.starts_with("Key results")), "the comparison is shown: {texts:?}");
    assert!(texts.iter().all(|t| !t.contains("is not built yet")), "the placeholder is gone");
    for (kind, wanted) in TASKS {
        open_task(&mut window, kind).expect("the tile opens its task");
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "{}", kind.title());
        let names = control_names(&window);
        assert_eq!(duplicates(&names), Vec::<String>::new(), "{}: no two controls share a name", kind.title());
        for wanted in wanted {
            assert!(names.iter().any(|n| n.starts_with(wanted)), "{wanted} is reached by name: {names:?}");
        }
        press(&mut window, "Cancel").expect("Cancel closes the task");
    }
}

#[test]
fn the_keyboard_opens_each_task_and_cancel_gives_the_focus_back_to_its_tile() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    for (kind, _) in TASKS {
        let tile = kind.title();
        let heading = task_heading(kind);
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_some(), "Enter opens its task");
        assert_eq!(focused_name(&window), heading, "the focus goes to its heading");
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_none(), "Cancel closes the task");
        assert!(focused_name(&window).starts_with(tile), "the focus goes back to {tile}: {}", focused_name(&window));
    }
}

#[test]
fn a_task_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = ScenariosScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    for (kind, _) in TASKS {
        add_form_takes_the_focus(&mut window, kind.title(), task_heading(kind));
        window.key(Key::Escape, Modifiers::NONE).idle(4);
        assert!(focused_name(&window).starts_with(kind.title()), "back on its tile: {}", focused_name(&window));
    }
    Ok(())
}

#[test]
fn the_deletion_question_keeps_the_plan_on_escape_and_gives_the_focus_back() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    open_task(&mut window, PlanTaskKind::Manage).expect("the task opens");
    let reached = tab_to(&mut window, "Delete Retire at 60");
    assert!(focused_name(&window).starts_with("Delete Retire at 60"), "Tab reaches Delete: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape closes the question");
    assert!(focused_name(&window).starts_with("Delete Retire at 60"), "after Escape: {}", focused_name(&window));
    assert!(window.by_label(task_heading(PlanTaskKind::Manage)).is_some(), "the task is still open");
    assert!(!shell.borrow().model.unsaved(), "nothing was deleted");
}

#[test]
fn a_copy_with_no_name_is_announced_as_well_as_shown() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PlanTaskKind::Manage).expect("the task opens");
    crate::events::pick(&mut window, "What to do with it", "Make a copy of it").expect("the copy is chosen");
    tab_to(&mut window, "Name of the copy");
    // The name field has the focus: empty it.
    window.key(Key::A, Modifiers::COMMAND).key(Key::Delete, Modifiers::NONE).key(Key::Enter, Modifiers::NONE).idle(3);
    let reached = tab_to(&mut window, "Make the copy");
    assert!(focused_name(&window).starts_with("Make the copy"), "Tab reaches Make the copy: {reached:?}");
    take_output(window.ctx());
    window.key(Key::Enter, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(window.by_label("Make the copy").is_some(), "the task stays open");
    assert!(said.iter().any(|s| s.contains("Give the new plan a name")), "the problem is announced: {said:?}");
}

#[test]
fn a_confirmed_delete_closes_the_task_and_gives_the_focus_to_its_tile() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PlanTaskKind::Manage).expect("the task opens");
    let other = window.by_label("Retire at 67").expect("the plan is a choice of the first question");
    window.click(&other).idle(3);
    tab_to(&mut window, "Delete Retire at 67");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let delete = window.by_label("Delete");
    assert!(delete.is_some(), "the question's button says Delete");
    if let Some(delete) = delete {
        window.click(&delete).idle(4);
    }
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.starts_with("Delete Retire at 67")), "the plan is gone: {names:?}");
    assert!(window.by_label(task_heading(PlanTaskKind::Manage)).is_none(), "and the task with it");
    assert!(
        focused_name(&window).starts_with(PlanTaskKind::Manage.title()),
        "the focus is on its tile: {}",
        focused_name(&window)
    );
}

#[test]
fn removing_a_move_in_its_task_gives_the_focus_to_the_new_move_s_first_field() {
    let (_dir, mut window, _shell) = window_after(|shell| {
        let mut model = screen(shell);
        add_move(&mut model, shell);
    })
    .expect("the window opens");
    open_task(&mut window, PlanTaskKind::Moves).expect("the task opens");
    let reached = tab_to(&mut window, "Remove the move");
    assert!(focused_name(&window).starts_with("Remove the move"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.starts_with("Remove the move")), "the move is gone: {names:?}");
    assert!(focused_name(&window).starts_with("Region moved to"), "the focus: {}", focused_name(&window));
}

#[test]
fn in_the_what_if_mode_the_task_says_what_it_cannot_do_and_those_buttons_are_off() {
    let (_dir, mut window, shell) =
        window_after(|shell| shell.apply(Intent::SetWhatIf(true))).expect("the window opens");
    open_task(&mut window, PlanTaskKind::Manage).expect("the task opens");
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("no plan can be deleted")), "the task says so: {texts:?}");
    let tree = window.tree();
    let off = |start: &str| {
        tree.with_role(Role::Node(AccessRole::Button))
            .into_iter()
            .find(|k| tree.name_of(*k).is_some_and(|n| n.starts_with(start)))
            .map(|k| tree.is_disabled_key(k))
    };
    assert_eq!(off("Delete Retire at 60"), Some(true), "no plan is deleted in the mode");
    // Another plan is not copied or renamed either: the confirm is refused and says why.
    let limits = |window: &Fixture| window.texts().iter().filter(|t| t.text.contains("no plan can be deleted")).count();
    let shown_before = limits(&window);
    let other = window.by_label("Retire at 67").expect("the plan is a choice of the first question");
    window.click(&other).idle(3);
    press(&mut window, "Rename the plan").expect("the confirm is on the screen");
    assert!(window.by_label(task_heading(PlanTaskKind::Manage)).is_some(), "the task stays open");
    assert!(limits(&window) > shown_before, "the refusal is said on the screen, beside the note the task always has");
    let model = screen(&shell.borrow().model);
    assert!(!model.can_rename_or_copy("retire-at-67"), "nor another plan renamed or copied");
    assert!(model.can_rename_or_copy("retire-at-60"), "the plan being tried is");
}

/// Each heading node's name and outline level, in the window's tree.
fn headings(window: &Fixture) -> Vec<(String, Option<usize>)> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Heading))
        .into_iter()
        .map(|k| (tree.name_of(k).unwrap_or_default().to_owned(), tree.level_of(k)))
        .collect()
}

#[test]
fn a_screen_reader_moves_by_heading_through_the_hub_and_a_task_and_its_sections_sit_under_its_title() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    let found = headings(&window);
    assert!(found.iter().all(|(name, _)| !name.trim().is_empty()), "every heading has a name: {found:?}");
    let level = |name: &str| found.iter().find(|(n, _)| n.starts_with(name)).and_then(|(_, level)| *level);
    let title = found.iter().find(|(n, _)| n == View::Scenarios.title()).and_then(|(_, level)| *level);
    let title = title.expect("the screen's title is a heading with a level");
    let section = "Your plans side by side";
    let at = level(section);
    assert!(at.is_some_and(|at| at > title), "{section} is a heading below the title: {found:?}");
    assert!(found.iter().all(|(_, level)| level.is_some()), "every heading has a level: {found:?}");
    // A heading inside a section sits a level below the section's: a table of the comparison.
    let side_by_side = level("Your plans side by side");
    let key_results = level("Key results");
    assert!(key_results > side_by_side && side_by_side.is_some(), "a table of the comparison: {found:?}");
    // In reading order, the output comes before the tiles it heads.
    let order = reading_order(&window);
    let at = |name: &str| order.iter().position(|n| n.starts_with(name));
    let ordered = [at("Your plans side by side"), at("Key results"), at(PlanTaskKind::Manage.title())];
    assert!(ordered.iter().all(Option::is_some), "all in the tree: {ordered:?}");
    assert!(ordered.windows(2).all(|w| w[0] < w[1]), "the headings sit in reading order: {ordered:?}");
    // A task's form sits under its heading, in reading order.
    open_task(&mut window, PlanTaskKind::Try).expect("the task opens");
    let found = headings(&window);
    assert!(found.iter().all(|(_, level)| level.is_some()), "every heading has a level: {found:?}");
    let level = |name: &str| found.iter().find(|(n, _)| n.starts_with(name)).and_then(|(_, level)| *level);
    assert!(level("What to try") > level(task_heading(PlanTaskKind::Try)), "the form is under the task: {found:?}");
    let order = reading_order(&window);
    let at = |name: &str| order.iter().position(|n| n.starts_with(name));
    let ordered = [at(task_heading(PlanTaskKind::Try)), at("What to try"), at("Retirement age: Ellis")];
    assert!(ordered.iter().all(Option::is_some), "all in the tree: {ordered:?}");
    assert!(ordered.windows(2).all(|w| w[0] < w[1]), "the headings sit in reading order: {ordered:?}");
}

#[test]
fn each_try_a_change_slider_shows_its_value_with_its_unit_and_reports_it_in_the_tree() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PlanTaskKind::Try).expect("the task opens");
    let tree = window.tree();
    let sliders = tree.with_role(Role::Node(AccessRole::Slider));
    let names: Vec<&str> = sliders.iter().filter_map(|k| tree.name_of(*k)).collect();
    for wanted in ["Retirement age: Ellis", "Spending level", "Return"] {
        assert!(names.iter().any(|n| n.starts_with(wanted)), "{wanted} is a slider: {names:?}");
    }
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    for key in &sliders {
        let name = tree.name_of(*key).unwrap_or_default();
        let numeric = tree.numeric_of(*key);
        assert!(numeric.as_ref().is_some_and(|n| n.value.is_some()), "{name} reports its number: {numeric:?}");
        let value = tree.value_of(*key).unwrap_or_default();
        assert!(value.chars().any(char::is_alphabetic), "{name} words its value with its unit: {value:?}");
        assert!(texts.contains(&value), "{name}'s value {value:?} is shown on screen: {texts:?}");
    }
}

/// The UK pack's survivor share, 0.67 from DWP's HBAI before-housing-costs scale (uk.md §21.7, the lead's decision)
/// [S170].
const UK_SURVIVOR: f64 = 0.67;

/// The current scenario's survivor share and its source, as the household is saved.
fn saved_share(shell: &ShellModel) -> Got<(Value, Value)> {
    let open = shell.household().ok_or("a household is open")?;
    let household = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": open }))?;
    let scenario = shell.scenario().ok_or("a scenario")?;
    let found = household
        .pointer("/household/scenarios")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(scenario)))
        .ok_or("the scenario is saved")?;
    let share = found.pointer("/assumptions/survivor_expense_factor").cloned().unwrap_or(Value::Null);
    let source = found.pointer("/assumptions/sources/survivor_expense_factor").cloned().unwrap_or(Value::Null);
    Ok((share, source))
}

#[test]
fn the_plans_screen_changes_the_survivor_share_and_the_default_typed_back_is_cited_again() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let shown = model.plan_assumptions();
    let share = shown.first().ok_or("a couple's plan shows its survivor share")?;
    let default = share.default.as_ref().ok_or("the pack's cited share is shown beside it")?;
    assert_eq!((default.value, default.source.id.as_str()), (UK_SURVIVOR, "S170"));

    model.apply(&mut shell, ScenariosIntent::SurvivorShare(Some(0.5)));
    assert_eq!(saved_share(&shell)?, (json!(0.5), json!("Entered")), "the user's own figure");
    let shown = model.plan_assumptions();
    assert_eq!(shown.first().map(|s| s.value), Some(Some(0.5)), "the screen shows the change");

    model.apply(&mut shell, ScenariosIntent::SurvivorShare(Some(UK_SURVIVOR)));
    let (value, source) = saved_share(&shell)?;
    assert_eq!(value, json!(UK_SURVIVOR));
    assert_eq!(source["Cited"]["source"], "S170", "the default typed back is cited again: {source}");
    Ok(())
}

#[test]
fn the_survivor_share_is_reached_by_keyboard_named_by_its_label_and_says_its_source() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PlanTaskKind::Dates)?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let label = "Spending that continues after the first death";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches the share: {reached:?}");
    // The line under the field is short; the full reference is the field's accessible description (and the line's
    // tooltip), so a screen reader reaches it from the field.
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Your own figure. Figure from DWP: 67%"), "{texts:?}");
    assert!(texts.iter().all(|t| !t.contains("S170")), "the full reference is not on the line: {texts:?}");
    let tree = window.tree();
    let field = tree
        .with_role(Role::Node(AccessRole::SpinButton))
        .into_iter()
        .find(|k| tree.name_of(*k).is_some_and(|n| n.starts_with(label)))
        .ok_or("the share is a spin button")?;
    let full = tree.description_of(field).unwrap_or_default().to_owned();
    assert!(full.contains("S170") && full.contains("Table 4"), "the description holds the full reference: {full}");
    window.key(Key::A, Modifiers::COMMAND).type_text("67").key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(saved_share(&shell.borrow().model)?.1, json!("Entered"), "nothing is saved before the confirm");
    confirm(&mut window, "Save the changes")?;
    let (value, source) = saved_share(&shell.borrow().model)?;
    assert!(value.as_f64().is_some_and(|v| (v - UK_SURVIVOR).abs() < 1e-12), "{value}");
    assert_eq!(source["Cited"]["source"], "S170", "typed by keyboard, the default is cited again: {source}");
    window.idle(4);
    open_task(&mut window, PlanTaskKind::Dates)?;
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Figure from DWP: 67%"), "cited again, in short: {texts:?}");
    Ok(())
}

#[test]
fn a_typed_share_is_said_as_typed_not_rounded_down() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    model.take_said();
    model.apply(&mut shell, ScenariosIntent::SurvivorShare(Some(0.58)));
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("58%")), "58% is said as 58%: {said:?}");
    Ok(())
}

#[test]
fn the_published_share_typed_over_an_equal_share_of_ones_own_is_cited() -> Got<()> {
    // The England sample with its plans' share at 0.67 as the user's own figure, as a file can hold it.
    retirecraft_ui::i18n::set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let found = retirecraft_ops::sample::SAMPLES.iter().find(|s| s.id == UK).ok_or("the England sample")?;
    let mut household = found.household()?;
    for scenario in &mut household.scenarios {
        scenario.assumptions.survivor_expense_factor = Some(UK_SURVIVOR);
    }
    retirecraft_store::Store::new(dir.path()).save(&household, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || retirecraft_ops::Session::new(retirecraft_store::Store::new(root.clone())));
    shell.apply(Intent::Open(retirecraft_ui::shell::Source::Stored(UK.to_owned())));
    assert_eq!(saved_share(&shell)?.1, json!("Entered"), "the user's own to start with");
    let mut model = screen(&shell);
    model.apply(&mut shell, ScenariosIntent::SurvivorShare(Some(UK_SURVIVOR)));
    let (value, source) = saved_share(&shell)?;
    assert_eq!(value, json!(UK_SURVIVOR));
    assert_eq!(source["Cited"]["source"], "S170", "typing the published figure cites it: {source}");
    Ok(())
}

#[test]
fn a_couple_under_a_pack_without_a_published_share_is_told_it_is_not_entered_and_then_that_it_is_their_own() -> Got<()>
{
    // The flat pack, like the US pack before #593, publishes no survivor share, so the flat sample with a second person
    // stands in for a couple under such a pack.
    retirecraft_ui::i18n::set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let id = retirecraft_ops::sample::ID;
    let found = retirecraft_ops::sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the flat sample")?;
    // The flat sample's single person holds a share of 0.7; cleared, a second person gets the pack's default: none.
    let mut household = found.household()?;
    for scenario in &mut household.scenarios {
        scenario.assumptions.survivor_expense_factor = None;
    }
    retirecraft_store::Store::new(dir.path()).save(&household, None)?;
    let session = retirecraft_ops::Session::new(retirecraft_store::Store::new(dir.path()));
    let person = json!({"id": "sam", "name": "Sam", "birth": {"year": 1968, "month": 2, "day": 3}, "pack": {}});
    let policy = json!({"retirement": {"year": 2034, "month": 2}, "life_expectancy_age": 90});
    call(&session, "add_person", json!({"household": id, "person": person, "policy": policy}))?;
    session.save(Some(id))?;
    drop(session);
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || retirecraft_ops::Session::new(retirecraft_store::Store::new(root.clone())));
    model.apply(Intent::Open(retirecraft_ui::shell::Source::Stored(id.to_owned())));
    assert_eq!(saved_share(&model)?, (Value::Null, json!("NotEntered")), "the couple's share starts not entered");
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 1400.0)).idle(4);
    open_task(&mut window, PlanTaskKind::Dates)?;

    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Not entered: the plan can't be projected."), "{texts:?}");
    assert!(texts.iter().all(|t| !t.contains("Figure from")), "there is no published figure to name: {texts:?}");

    let label = "Spending that continues after the first death";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches the share: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("60").key(Key::Enter, Modifiers::NONE).idle(4);
    confirm(&mut window, "Save the changes")?;
    assert_eq!(saved_share(&shell.borrow().model)?.1, json!("Entered"), "the typed share is the user's own");
    window.idle(4);
    open_task(&mut window, PlanTaskKind::Dates)?;
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Your own figure."), "{texts:?}");
    assert!(texts.iter().all(|t| !t.contains("Figure from")), "there is no published figure to name: {texts:?}");
    Ok(())
}

/// The current scenario as the session holds it, saved or not, as JSON.
pub fn current_scenario(shell: &ShellModel) -> Got<Value> {
    let open = shell.household().ok_or("a household is open")?;
    let household = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": open }))?;
    let scenario = shell.scenario().ok_or("a scenario")?;
    let found = household
        .pointer("/household/scenarios")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(scenario)))
        .ok_or("the scenario is held")?;
    Ok(found.clone())
}

/// An assumption's value and source in the current scenario, by its path (`inflation`, `volatility/moderate`).
fn saved_figure(shell: &ShellModel, path: &str) -> Got<(Value, Value)> {
    let scenario = current_scenario(shell)?;
    let value = scenario.pointer(&format!("/assumptions/{path}")).cloned().unwrap_or(Value::Null);
    let source = scenario.pointer(&format!("/assumptions/sources/{path}")).cloned().unwrap_or(Value::Null);
    Ok((value, source))
}

#[test]
fn an_assumption_changed_on_plans_reaches_the_plan_and_the_published_figure_typed_back_is_cited_again() -> Got<()> {
    use retirecraft_ops::{Assumption, Tier};
    use retirecraft_ui::shell::model::create::{Figure, Figures as _};
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let figures = model.figures().ok_or("the plan's figures are shown")?;
    assert!(matches!(figures.figure(Assumption::Inflation), Figure::Entered(_)), "the sample's own inflation");
    let cited = figures.default_of(Assumption::Inflation).cloned().ok_or("the pack's cited inflation is beside it")?;

    model.apply(&mut shell, ScenariosIntent::Figure(Assumption::Inflation, Some(0.031)));
    assert_eq!(saved_figure(&shell, "inflation")?, (json!(0.031), json!("Entered")), "the user's own figure");
    let figures = model.figures().ok_or("the plan's figures are shown")?;
    assert_eq!(figures.figure(Assumption::Inflation), Figure::Entered(0.031), "the screen shows the change");

    model.apply(&mut shell, ScenariosIntent::Figure(Assumption::Inflation, Some(cited.value)));
    let (value, source) = saved_figure(&shell, "inflation")?;
    assert_eq!(value, json!(cited.value));
    assert_eq!(source["Cited"]["source"], json!(cited.source.id), "the default typed back is cited again: {source}");

    // One allocation's spread emptied is not entered, and the others keep theirs.
    let others = saved_figure(&shell, "volatility/aggressive")?;
    model.apply(&mut shell, ScenariosIntent::Figure(Assumption::Volatility(Tier::Moderate), None));
    assert_eq!(saved_figure(&shell, "volatility/moderate")?, (Value::Null, json!("NotEntered")));
    assert_eq!(saved_figure(&shell, "volatility/aggressive")?, others, "only the spread emptied changed");
    assert_ne!(saved_figure(&shell, "returns/moderate")?.0, Value::Null, "the return is not the spread");
    Ok(())
}

/// The shell over the England sample with each of `figures` (a path in the assumptions and its value) set in the
/// current plan through `set_assumptions`, showing the Plans screen in a window tall enough to show its tasks, with the
/// task `task` open.
fn window_with(task: PlanTaskKind, figures: &[(&str, Value)]) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    let mut assumptions = current_scenario(&model)?.get("assumptions").cloned().ok_or("the plan's assumptions")?;
    for (path, value) in figures {
        *assumptions.pointer_mut(path).ok_or("the figure is in the assumptions")? = value.clone();
    }
    let scenario = model.scenario().ok_or("a scenario")?.to_owned();
    let args = json!({ "household": UK, "scenario": scenario, "assumptions": assumptions });
    model.command(ops_scenarios::SET_ASSUMPTIONS, args)?;
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 2400.0)).idle(4);
    open_task(&mut window, task)?;
    Ok((dir, window, shell))
}

/// [`window_with`] the current plan's moderate spread and correlation not entered, on "Inflation and returns".
fn window_missing_figures() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_with(PlanTaskKind::Figures, &[("/volatility/moderate", Value::Null), ("/correlation", Value::Null)])
}

#[test]
fn figures_not_entered_are_named_with_what_they_keep_from_running_and_one_is_entered_by_keyboard() -> Got<()> {
    let (_dir, mut window, shell) = window_missing_figures()?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let summary = texts.iter().find(|t| t.contains("Figures not entered")).ok_or(format!("a summary: {texts:?}"))?;
    assert!(summary.contains("(2 of 12): the moderate spread and the correlation."), "{summary}");
    assert!(
        summary.contains("the simulated paths can't run; the single projection runs."),
        "what it blocks: {summary}"
    );
    // The rest are the user's own, so the fold is open, and each figure not entered says what it blocks.
    let blocks = "Not entered: the simulated paths can't run for accounts in this allocation until it is.";
    // The field also names the published figure the pack gives for it (#614), after what it blocks.
    assert!(texts.iter().any(|t| t.starts_with(blocks)), "the spread's field says what it blocks: {texts:?}");

    let label = "Yearly spread, moderate allocation";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches the spread: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("12").key(Key::Enter, Modifiers::NONE).idle(4);
    window.idle(4);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let summary = texts.iter().find(|t| t.contains("Figures not entered")).ok_or(format!("a summary: {texts:?}"))?;
    assert!(summary.contains("(1 of 12): the correlation."), "the spread is entered now: {summary}");
    assert_eq!(
        saved_figure(&shell.borrow().model, "volatility/moderate")?.0,
        Value::Null,
        "not saved before the confirm"
    );
    confirm(&mut window, "Save the changes")?;
    let (value, source) = saved_figure(&shell.borrow().model, "volatility/moderate")?;
    assert!(value.as_f64().is_some_and(|v| (v - 0.12).abs() < 1e-12), "{value}");
    assert_eq!(source, json!("Entered"), "typed by keyboard, the figure is the user's own");
    Ok(())
}

#[test]
fn a_pack_decision_is_changed_on_plans_and_emptied_again() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let (fields, _) = model.decisions().ok_or("the UK pack's plan decisions are shown")?;
    assert!(fields.fields.iter().any(|f| f.name == "after_freeze"), "the threshold freeze's end is one");
    model.apply(&mut shell, ScenariosIntent::Decisions(vec![("after_freeze".to_owned(), json!("held"))]));
    assert_eq!(current_scenario(&shell)?.pointer("/pack/after_freeze"), Some(&json!("held")));
    let (_, values) = model.decisions().ok_or("the decisions are still shown")?;
    assert_eq!(values.get("after_freeze"), Some(&json!("held")), "the screen shows the change");
    model.apply(&mut shell, ScenariosIntent::Decisions(vec![("after_freeze".to_owned(), Value::Null)]));
    assert_eq!(current_scenario(&shell)?.pointer("/pack/after_freeze"), None, "emptied, the field is taken out");
    Ok(())
}

/// The pack's choices for a plan are made on Plans, which Overview no longer repeats (#561): a US household's filing status
/// is offered there, and a change goes through the same command the CLI and MCP use.
#[test]
fn a_us_household_s_filing_status_is_a_decision_on_plans() -> Got<()> {
    let (_dir, mut shell) = crate::accounts::sample_shell(retirecraft_ops::sample::US_ILLINOIS_COUPLE)?;
    let mut model = screen(&shell);
    let (fields, _) = model.decisions().ok_or("the US pack's plan decisions are shown")?;
    assert!(fields.fields.iter().any(|f| f.name == "filing_status"), "the filing status is one");
    let chosen = fields
        .fields
        .iter()
        .find(|f| f.name == "filing_status")
        .and_then(|f| match &f.ty {
            retirecraft_ui::screens::data::FieldType::Choice(choices) => choices.first().map(|c| c.code.clone()),
            _ => None,
        })
        .ok_or("the filing status offers choices")?;
    model.apply(&mut shell, ScenariosIntent::Decisions(vec![("filing_status".to_owned(), json!(chosen))]));
    let (_, values) = model.decisions().ok_or("the decisions are still shown")?;
    assert_eq!(values.get("filing_status"), Some(&json!(chosen)), "the screen shows the change");
    Ok(())
}

/// The filing status's help says that the other statuses are not modelled yet, so a person who looks for one is told
/// rather than left to think it is missing (AGENTS rule 15). Moved from the Overview with the choice itself (#561).
#[test]
fn the_filing_status_help_on_plans_says_the_other_statuses_are_not_modelled_yet() -> Got<()> {
    let _region = crate::RegionGuard::set("en-US");
    let (_dir, mut model) = sample_shell(sample::US_ILLINOIS_COUPLE)?;
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 2400.0)).idle(6);
    open_task(&mut window, PlanTaskKind::Rules)?;
    assert!(window.by_label("Filing status").is_some(), "the choice is drawn on Plans");
    let said: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(
        said.iter().any(|t| t.contains("are not modelled yet")),
        "the other statuses are said not to exist: {said:?}"
    );
    Ok(())
}

/// The state rate's help line, which says which states it is for, is drawn on Plans, where the choice is made (#594, #561).
#[test]
fn the_state_rate_s_help_line_is_drawn_on_plans() -> Got<()> {
    let _region = crate::RegionGuard::set("en-US");
    // The rate is asked only of a state the plan does not work out, so the household lives in Ohio.
    let mut household = retirecraft_ops::sample::household_of(retirecraft_ops::sample::US_ILLINOIS_COUPLE)?;
    household.jurisdiction.region = Some("oh".to_owned());
    let dir = tempfile::tempdir()?;
    retirecraft_store::Store::new(dir.path()).save(&household, None)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || retirecraft_ops::Session::new(retirecraft_store::Store::new(root.clone())));
    model.apply(Intent::Open(retirecraft_ui::shell::Source::Stored(
        retirecraft_ops::sample::US_ILLINOIS_COUPLE.to_owned(),
    )));
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 2400.0)).idle(4);
    open_task(&mut window, PlanTaskKind::Rules)?;
    crate::overview::open_fold(&mut window, "Advanced: the country's rules for this plan");
    let said: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(said.iter().any(|t| t.starts_with("For a state the plan does not work out")), "the rate's help: {said:?}");
    Ok(())
}

#[test]
fn the_plans_advanced_decision_folds_away_and_the_keyboard_opens_it() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    open_task(&mut window, PlanTaskKind::Rules)?;
    let names = control_names(&window);
    assert!(names.iter().any(|n| n.starts_with("Marriage Allowance: who transfers it")), "unfolded: {names:?}");
    let freeze = "When the threshold freeze ends";
    assert!(names.iter().all(|n| !n.starts_with(freeze)), "the advanced decision starts folded away: {names:?}");
    let fold = "Advanced: the country's rules for this plan";
    let reached = tab_to(&mut window, fold);
    assert!(focused_name(&window).starts_with(fold), "Tab reaches the fold: {reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    let names = control_names(&window);
    assert!(names.iter().any(|n| n.starts_with(freeze)), "opened, it shows the freeze's end: {names:?}");
    assert_eq!(duplicates(&names), Vec::<String>::new(), "no two controls share a name");
    Ok(())
}

#[test]
fn a_correlation_for_each_pair_is_kept_when_its_empty_field_is_typed_in_and_cleared() -> Got<()> {
    // Five allocations, each pair at 0.5: a correlation only a household's file can give.
    let pairs: Vec<Vec<f64>> = (0..5).map(|i| (0..5).map(|j| if i == j { 1.0 } else { 0.5 }).collect()).collect();
    let (_dir, mut window, shell) =
        window_with(PlanTaskKind::Figures, &[("/correlation", json!({ "Matrix": pairs }))])?;
    let label = "Correlation between allocations";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches the correlation: {reached:?}");
    window.type_text("5").key(Key::Backspace, Modifiers::NONE).key(Key::Enter, Modifiers::NONE).idle(4);
    confirm(&mut window, "Save the changes")?;
    let (value, _) = saved_figure(&shell.borrow().model, "correlation")?;
    assert_eq!(value, json!({ "Matrix": pairs }), "the pairs are kept");
    Ok(())
}

/// Whether the window shows the fold's spread field for the very aggressive allocation: the fold is open. Inflation and
/// the moderate return are asked above the fold (#558).
fn spread_shown(window: &Fixture) -> bool {
    let tree = window.tree();
    let fields = tree.with_role(Role::Node(AccessRole::SpinButton));
    fields.into_iter().any(|k| tree.name_of(k).is_some_and(|n| n.starts_with("Yearly spread, very aggressive")))
}

#[test]
fn the_plans_assumptions_fold_opens_on_a_published_figure_left_not_entered_as_creates_does() -> Got<()> {
    // Every figure the UK pack publishes at it (uk.md §21.3, §24.6): each tier's return and spread, the correlation
    // and, below, inflation.
    let tiers = ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"];
    let mut figures = vec![("/correlation".to_owned(), json!({ "Uniform": 0.82 }))];
    for (tier, (ret, spread)) in
        tiers.iter().zip([(0.065, 0.193), (0.058, 0.165), (0.05, 0.14), (0.039, 0.113), (0.028, 0.104)])
    {
        figures.push((format!("/returns/{tier}"), json!(ret)));
        figures.push((format!("/volatility/{tier}"), json!(spread)));
    }
    let with = |spread: Value| {
        let mut all: Vec<(&str, Value)> = figures.iter().map(|(p, v)| (p.as_str(), v.clone())).collect();
        all.push(("/inflation", json!(0.02)));
        all.push(("/volatility/aggressive", spread));
        window_with(PlanTaskKind::Figures, &all)
    };
    let (_dir, window, _shell) = with(json!(0.165))?;
    assert!(!spread_shown(&window), "nothing of the user's own or emptied: the fold stays closed");
    // A published spread emptied is held as Create holds it: the fold opens, so the change is not hidden.
    let (_dir, window, _shell) = with(Value::Null)?;
    assert!(spread_shown(&window), "a published figure left not entered opens the fold");
    Ok(())
}

#[test]
fn marriage_allowance_on_plans_offers_the_people_by_name_and_stores_the_chosen_id() -> Got<()> {
    let label = "Marriage Allowance: who transfers it";
    let (_dir, mut window, shell) = window_with(PlanTaskKind::Rules, &[])?;
    let offered = crate::events::offered_by(&mut window, label)?;
    assert!(offered.iter().any(|o| o == "Morgan (sample)"), "the people by name: {offered:?}");
    assert!(!offered.iter().any(|o| o == "morgan" || o == "ellis"), "no id is offered: {offered:?}");
    crate::events::pick(&mut window, label, "Morgan (sample)")?;
    window.idle(4);
    confirm(&mut window, "Save the changes")?;
    let pack = current_scenario(&shell.borrow().model)?.get("pack").cloned().unwrap_or(Value::Null);
    assert_eq!(pack.get("marriage_allowance_from"), Some(&json!("morgan")), "the id is stored: {pack}");
    Ok(())
}

/// Person `who`'s retirement month and life expectancy in each plan but the one shown, by the plan's id.
fn other_plans_dates(shell: &ShellModel, who: &str) -> Got<Vec<(String, Option<PersonPolicyItem>)>> {
    let shown = shell.scenario().map(str::to_owned);
    let reading = read_household(shell)?;
    Ok(reading
        .household
        .scenarios
        .iter()
        .filter(|s| Some(&s.id) != shown.as_ref())
        .map(|s| (s.id.clone(), s.people.get(who).copied()))
        .collect())
}

#[test]
fn a_person_s_dates_changed_on_plans_change_that_plan_only() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let person = model.dates().first().cloned().ok_or("a person")?;
    let before = person.dates.ok_or("their dates in the plan")?;
    let others = other_plans_dates(&shell, &person.person)?;
    assert!(!others.is_empty(), "the household has another plan");
    let later = PersonPolicyItem {
        retirement: Month { year: before.retirement.year + 2, month: before.retirement.month },
        life_expectancy_age: before.life_expectancy_age + 3,
    };
    model.apply(&mut shell, ScenariosIntent::Dates { person: person.person.clone(), dates: later });
    assert!(model.problem().is_none(), "{:?}", model.problem());
    let now = model.dates().into_iter().find(|p| p.person == person.person).and_then(|p| p.dates);
    let now = now.ok_or("still set")?;
    assert!(now.retirement > before.retirement, "the retirement moved later in this plan: {before:?} then {now:?}");
    assert!(now.life_expectancy_age > before.life_expectancy_age, "and the life expectancy: {now:?}");
    assert_eq!(other_plans_dates(&shell, &person.person)?, others, "every other plan keeps its own");
    assert!(shell.unsaved(), "the change was made");
    Ok(())
}

#[test]
fn a_retirement_month_typed_on_plans_is_saved_in_that_plan() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PlanTaskKind::Dates)?;
    let model = screen(&shell.borrow().model);
    let ellis = model.dates().into_iter().find(|p| p.name.starts_with("Ellis")).ok_or("Ellis")?;
    let before = ellis.dates.ok_or("Ellis's dates")?;
    let label = "Retirement month: Ellis";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches it: {reached:?}");
    let typed = Month { year: before.retirement.year + 1, month: before.retirement.month };
    window.key(Key::A, Modifiers::COMMAND).type_text(&typed.iso()).key(Key::Enter, Modifiers::NONE).idle(4);
    confirm(&mut window, "Save the changes")?;
    let after = screen(&shell.borrow().model).dates().into_iter().find(|p| p.person == ellis.person);
    let after = after.and_then(|p| p.dates).ok_or("still set")?;
    assert!(after.retirement > before.retirement, "{before:?} then {after:?}");
    assert_eq!(after.life_expectancy_age, before.life_expectancy_age, "the life expectancy is kept");
    Ok(())
}

#[test]
fn an_emptied_life_expectancy_commits_nothing_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PlanTaskKind::Dates)?;
    let generation = shell.borrow().model.generation();
    let reached = tab_to(&mut window, "Life expectancy");
    assert!(focused_name(&window).starts_with("Life expectancy"), "Tab reaches it: {reached:?}");
    window
        .key(Key::A, Modifiers::COMMAND)
        .key(Key::Backspace, Modifiers::NONE)
        .key(Key::Enter, Modifiers::NONE)
        .idle(4);
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    assert!(!shell.borrow().model.unsaved());
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    let why = texts.iter().any(|t| t.starts_with("Life expectancy") && t.contains("needs a value"));
    assert!(why, "the field says why: {texts:?}");
    Ok(())
}

/// A drag on a number field of a Plans task takes its value into the task on release, and the one confirm commits it, so
/// Undo takes it back in one step. (That the field itself commits once on release is tested in choices.rs.)
#[test]
fn a_drag_on_the_rate_in_a_task_is_held_until_the_confirm_and_is_one_undo_step() -> Got<()> {
    let (_dir, mut model) = sample_shell(sample::ID)?;
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 2400.0)).idle(6);
    open_task(&mut window, PlanTaskKind::Rules)?;
    let field = window.by_label("Flat tax rate").ok_or("Plans has the rate field")?;
    let at = field.rect.center();
    window.drag_hold_at(at, vec2(30.0, 0.0)).idle(2);
    assert_eq!(shell.borrow().model.session().can_undo_redo(), (false, false), "nothing is committed mid-drag");
    window.release_at(at + vec2(30.0, 0.0)).idle(3);
    // The release takes the value into the task; the one confirm commits it, so Undo takes it back in one step.
    assert_eq!(shell.borrow().model.session().can_undo_redo(), (false, false), "the task holds it until the confirm");
    confirm(&mut window, "Save the changes")?;
    assert_eq!(shell.borrow().model.session().can_undo_redo(), (true, false), "the confirm commits it once");
    Ok(())
}

/// The title of the output's panel, and every tile's title in the order the hub offers them (#558).
const OUTPUT: &str = "Your plans side by side";

fn tile_titles() -> Vec<&'static str> {
    TASKS.iter().map(|(kind, _)| kind.title()).collect()
}

/// [`window`], at the reference window size, 1920×1080 (#548).
fn window_at_1920() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut window, shell) = window()?;
    window.window(vec2(1920.0, 1080.0)).idle(6);
    Ok((dir, window, shell))
}

/// The hub holds its output and its tiles, read from the tree's parentage: the screen's own heading, its notices (text
/// alone), the output's panel and the six tiles in the order the hub offers them, and nothing else (#558).
#[test]
fn the_hub_holds_its_output_then_its_tiles_in_order_and_nothing_else() -> Got<()> {
    let (_dir, window, _shell) = window_at_1920()?;
    let title = View::Scenarios.title();
    let parts = crate::hub::screen_parts(&window, title)?;
    let label = Some(Role::Node(AccessRole::Label));
    let heading = Some(Role::Node(AccessRole::Heading));
    let tabs = Some(Role::Node(AccessRole::TabList));
    // Only the frame (the screen's heading and its tabs) and its labels come before the output, then the tiles.
    let mut rest = parts.iter().skip_while(|(role, name)| *role == heading && name == title);
    let after: Vec<String> = rest
        .by_ref()
        .skip_while(|(role, _)| *role == tabs)
        .skip_while(|(role, _)| *role == label)
        .map(|(_, name)| name.clone())
        .collect();
    assert_eq!(after.len(), 1 + tile_titles().len(), "the output and the tiles: {after:?}");
    assert!(after[0].starts_with(OUTPUT), "the output comes first: {after:?}");
    assert_eq!(after[1..], tile_titles(), "then the tiles, in order, and nothing else");
    Ok(())
}

/// The output and every tile are inside the screen's region at 1920×1080: above the status bar, not cut on the right,
/// each tile under the output and as wide as the grid promises, in reading order (#548).
#[test]
fn the_output_and_every_tile_are_in_view_at_1920_by_1080() -> Got<()> {
    let (_dir, window, _shell) = window_at_1920()?;
    let region = plans_region(&window).ok_or("the screen's region")?;
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    let (output, tiles) = crate::hub::hub_parts_of(&window, OUTPUT, &tile_titles())?;
    assert_eq!(tiles.len(), tile_titles().len(), "every tile is drawn: {tiles:?}");
    assert!(output.bottom() <= region.bottom() && output.top() >= region.top(), "the output {output:?} in {region:?}");
    for (title, tile) in &tiles {
        assert!(tile.top() >= output.bottom(), "{title} is under the output: {tile:?} {output:?}");
        assert!(tile.bottom() <= region.bottom(), "{title} is in view: {tile:?} {region:?}");
        // The real app's status bar is two lines, about sixty points taller than this window's: a tile is in view there too.
        assert!(tile.bottom() <= region.bottom() - 60.0, "{title} is in view of the real app: {tile:?} {region:?}");
        assert!(tile.right() <= region.right(), "{title} is not cut on the right: {tile:?} {region:?}");
    }
    crate::hub::tiles_at_least_the_grid_s_width(&window, &tiles);
    let mut sorted: Vec<&(String, craft::egui::Rect)> = tiles.iter().collect();
    sorted.sort_by(|a, b| a.1.top().round().total_cmp(&b.1.top().round()).then(a.1.left().total_cmp(&b.1.left())));
    let order: Vec<&str> = sorted.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(order, tile_titles(), "the tiles in reading order");
    Ok(())
}

/// Tab runs through the output, its fold, and then the tiles in order (#558).
#[test]
fn the_keyboard_goes_through_the_output_and_its_fold_then_the_tiles_in_order() -> Got<()> {
    let (_dir, mut window, _shell) = window_at_1920()?;
    let mut landed: Vec<String> = Vec::new();
    for _ in 0..80 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let name = focused_name(&window);
        if landed.contains(&name) {
            break;
        }
        landed.push(name);
    }
    let at = |start: &str| landed.iter().position(|n| n.starts_with(start));
    let paths = at("Run simulated paths too").ok_or(format!("Tab reaches the output's toggle: {landed:?}"))?;
    let fold = at("Assumptions and decisions side by side").ok_or(format!("Tab reaches the fold: {landed:?}"))?;
    let tiles: Vec<usize> = tile_titles().into_iter().filter_map(at).collect();
    assert_eq!(tiles.len(), tile_titles().len(), "Tab reaches each tile: {landed:?}");
    assert!(paths < fold, "the output's own controls, then its fold: {landed:?}");
    assert!(tiles.first().is_some_and(|first| fold < *first), "then the tiles: {landed:?}");
    assert!(tiles.windows(2).all(|pair| pair[0] < pair[1]), "in their order: {landed:?}");
    Ok(())
}

/// No user-visible word on the hub or in a task says "scenario" (#558, the lead's word is plan). The shell's own plan
/// chooser, drawn above every screen and outside this screen's files, is not this screen's.
#[test]
fn no_user_visible_word_on_the_hub_or_in_a_task_says_scenario() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    // What the live region said while the screen opened and its comparison landed, and in each task: also plan words.
    let mut announced: Vec<String> = take_output(window.ctx()).announcements;
    let said = |window: &Fixture| -> Vec<String> {
        let mut words: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
        words.extend(control_names(window));
        let tree = window.tree();
        words.extend(
            tree.with_role(Role::Node(AccessRole::Group))
                .into_iter()
                .filter_map(|k| tree.name_of(k).map(str::to_owned)),
        );
        words.retain(|w| w != "Scenario");
        words.into_iter().filter(|w| w.to_lowercase().contains("scenario")).collect()
    };
    assert_eq!(said(&window), Vec::<String>::new(), "the hub");
    for (kind, _) in TASKS {
        open_task(&mut window, kind)?;
        assert_eq!(said(&window), Vec::<String>::new(), "{}", kind.title());
        press(&mut window, "Cancel")?;
        announced.extend(take_output(window.ctx()).announcements);
    }
    assert!(!announced.is_empty(), "something was announced");
    let scenario: Vec<&String> = announced.iter().filter(|a| a.to_lowercase().contains("scenario")).collect();
    assert!(scenario.is_empty(), "no announcement says scenario: {announced:?}");
    Ok(())
}

/// A confirmed task returns to the hub with the focus on its tile's button and says what changed, and Cancel after
/// typing asks first and loses nothing already saved (#558).
#[test]
fn a_confirmed_copy_closes_its_task_announces_and_focuses_its_tile_and_cancel_keeps_what_was_saved() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    let before = screen(&shell.borrow().model).scenarios().len();
    let tile = PlanTaskKind::Manage.title();
    open_task(&mut window, PlanTaskKind::Manage)?;
    crate::events::pick(&mut window, "What to do with it", "Make a copy of it")?;
    tab_to(&mut window, "Name of the copy");
    window.key(Key::A, Modifiers::COMMAND).type_text("Spare").idle(2);
    // Cancel after typing asks first; keeping on editing loses nothing, and nothing was saved by asking.
    press(&mut window, "Cancel")?;
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    assert_eq!(screen(&shell.borrow().model).scenarios().len(), before, "nothing saved by cancelling");
    press(&mut window, "Keep editing")?;
    take_output(window.ctx());
    confirm(&mut window, "Make the copy")?;
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(window.by_label(task_heading(PlanTaskKind::Manage)).is_none(), "the task closed");
    assert_eq!(screen(&shell.borrow().model).scenarios().len(), before + 1, "the copy was made");
    assert!(said.iter().any(|s| s.contains("Spare")), "what changed is announced: {said:?}");
    assert!(focused_name(&window).starts_with(tile), "the focus is on the tile: {}", focused_name(&window));
    Ok(())
}

/// The edit `draft` gets so a task has something typed: its fields are changed, whatever they hold.
fn typed_into(model: &mut ScenariosModel, shell: &mut ShellModel, kind: PlanTaskKind) {
    model.apply(shell, ScenariosIntent::OpenTask(kind));
    let Some(mut draft) = model.task().map(|t| t.draft.clone()) else { return };
    match &mut draft {
        PlanDraft::Manage(m) => m.name = "Typed name".to_owned(),
        PlanDraft::Dates(d) => d.survivor = Some(Some(0.55)),
        PlanDraft::Figures(a) => {
            if let Some(changed) = model.with_figure(a, Assumption::Inflation, Some(0.05)) {
                **a = changed;
            }
        }
        PlanDraft::Rules(v) => *v = json!({ "marriage_allowance_from": "morgan" }),
        PlanDraft::Moves(m) => {
            m.new = MoveDraft { from: Some(Boundary::AtRetirement("ellis".to_owned())), region: "sct".to_owned() }
        }
        PlanDraft::Try(t) => t.spending = 1.3,
    }
    model.apply(shell, ScenariosIntent::EditTask(draft));
}

/// A task whose plan data was changed elsewhere, by a command or by Undo, closes, says so, and confirming it saves
/// nothing over the change (as on the other hubs).
#[test]
fn a_task_whose_plan_was_changed_elsewhere_closes_says_so_and_overwrites_nothing() -> Got<()> {
    type Change = fn(&mut ScenariosModel, &mut ShellModel);
    let changes: [(PlanTaskKind, Change); 5] = [
        (PlanTaskKind::Manage, |m, s| {
            m.apply(s, ScenariosIntent::Rename { id: "retire-at-60".into(), name: "Elsewhere".into() })
        }),
        (PlanTaskKind::Dates, |m, s| m.apply(s, ScenariosIntent::SurvivorShare(Some(0.5)))),
        (PlanTaskKind::Figures, |m, s| m.apply(s, ScenariosIntent::Figure(Assumption::Inflation, Some(0.031)))),
        (PlanTaskKind::Rules, |m, s| {
            m.apply(s, ScenariosIntent::Decisions(vec![("marriage_allowance_from".to_owned(), json!("ellis"))]));
        }),
        (PlanTaskKind::Moves, |m, s| add_move(m, s)),
    ];
    for (kind, change) in changes {
        let (_dir, mut shell) = uk_shell()?;
        let mut model = screen(&shell);
        let mut other = screen(&shell);
        typed_into(&mut model, &mut shell, kind);
        assert!(model.task().is_some_and(|t| t.typed()), "{kind:?}: something is typed");
        change(&mut other, &mut shell);
        let after = saved(&shell)?;
        model.refresh(&shell);
        assert!(model.task().is_none(), "{kind:?}: the task closes");
        let said = model.take_said();
        assert!(said.iter().any(|s| s.contains("was changed elsewhere, so its task was closed")), "{kind:?}: {said:?}");
        // The confirm of a task that is gone, or one asked straight after, writes nothing.
        model.apply(&mut shell, ScenariosIntent::ConfirmTask);
        assert_eq!(saved(&shell)?, after, "{kind:?}: nothing was overwritten");
    }
    Ok(())
}

/// Undo takes a change back while a task holds a draft over it: the task closes, and its confirm saves nothing.
#[test]
fn a_task_open_over_a_change_closes_when_undo_takes_the_change_back() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    model.apply(&mut shell, ScenariosIntent::Figure(Assumption::Inflation, Some(0.031)));
    typed_into(&mut model, &mut shell, PlanTaskKind::Figures);
    shell.apply(Intent::Undo);
    let after = saved(&shell)?;
    model.apply(&mut shell, ScenariosIntent::ConfirmTask);
    assert!(model.task().is_none(), "the task closed");
    assert!(model.take_said().iter().any(|s| s.contains("was changed elsewhere")), "and said why");
    assert_eq!(saved(&shell)?, after, "Undo's result is not overwritten by the stale draft");
    Ok(())
}

/// A task belongs to the plan and the what-if mode it was opened in: it closes when either changes.
#[test]
fn a_task_closes_when_its_plan_or_the_what_if_mode_changes() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    typed_into(&mut model, &mut shell, PlanTaskKind::Figures);
    shell.apply(Intent::SetWhatIf(true));
    model.refresh(&shell);
    assert!(model.task().is_none(), "the what-if mode changed");
    assert!(model.take_said().iter().any(|s| !s.is_empty()), "and it says so");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&shell);
    typed_into(&mut model, &mut shell, PlanTaskKind::Figures);
    assert!(model.task().is_some());
    shell.apply(Intent::SelectScenario("retire-at-67".to_owned()));
    model.refresh(&shell);
    assert!(model.task().is_none(), "the plan changed");
    Ok(())
}

/// Removing another move does not make a move read as unplaceable: it is found by the move, not by its place in the
/// list. (The line for a move with no month is tested in the next test.)
#[test]
fn a_move_is_found_by_the_move_not_by_its_place_in_the_list() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    add_move(&mut model, &mut shell);
    let first = model.current().and_then(|p| p.moves.first().cloned()).ok_or("the move is saved")?;
    assert!(model.move_month(&first).is_some(), "the timeline places it");
    // A second move, then the first taken out of the list: the second is still the one the timeline placed.
    through_task(&mut model, &mut shell, PlanTaskKind::Moves, |draft| {
        if let PlanDraft::Moves(m) = draft {
            m.new = MoveDraft { from: Some(Boundary::AtRetirement("morgan".to_owned())), region: "eng".to_owned() };
        }
    });
    let moves = model.current().map(|p| p.moves.clone()).ok_or("the plan")?;
    assert_eq!(moves.len(), 2);
    model.apply(&mut shell, ScenariosIntent::OpenTask(PlanTaskKind::Moves));
    let Some(PlanDraft::Moves(mut draft)) = model.task().map(|t| t.draft.clone()) else { return Err("task".into()) };
    draft.moves.remove(0);
    model.apply(&mut shell, ScenariosIntent::EditTask(PlanDraft::Moves(draft)));
    assert!(model.move_month(&moves[1]).is_some(), "the second move is still placed after the first is taken out");
    let unknown = RegionMoveData { from: Boundary::AtRetirement("ellis".to_owned()), region: "zzz".to_owned() };
    assert!(model.move_month(&unknown).is_none(), "a move not among the plan's has no month");
    Ok(())
}

/// A move the timeline has no month for is drawn with the line that says the projection sets it aside; a placed move is
/// not. (No move made through the commands is left unplaced by the timeline, so the unplaced one is a draft's own.)
#[test]
fn a_move_the_timeline_has_no_month_for_says_the_projection_sets_it_aside() -> Got<()> {
    let aside = "The projection sets this move aside, so it does not change where tax is worked out.";
    let (_dir, mut shell) = uk_shell()?;
    let mut setup = screen(&shell);
    add_move(&mut setup, &mut shell);
    let screen_of = Rc::new(RefCell::new(ScenariosScreen::default()));
    let shown = screen_of.clone();
    let pending: Rc<RefCell<Option<PlanDraft>>> = Rc::new(RefCell::new(None));
    let edits = pending.clone();
    let mut window = measured_window(shell, move |ui, shell| {
        if let Some(draft) = edits.borrow_mut().take() {
            shown.borrow_mut().model.apply(shell, ScenariosIntent::EditTask(draft));
        }
        shown.borrow_mut().show(ui, shell);
    });
    window.window(vec2(1280.0, 1400.0)).idle(4);
    open_task(&mut window, PlanTaskKind::Moves)?;
    let texts = |window: &Fixture| window.texts().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    assert!(!texts(&window).iter().any(|t| t == aside), "a placed move has no such line");
    // A move among the draft's that the plan does not hold has no month on the timeline.
    let Some(PlanDraft::Moves(mut draft)) = screen_of.borrow().model.task().map(|t| t.draft.clone()) else {
        return Err("the moves task is open".into());
    };
    draft.moves.push(RegionMoveData { from: Boundary::AtRetirement("morgan".to_owned()), region: "eng".to_owned() });
    *pending.borrow_mut() = Some(PlanDraft::Moves(draft));
    window.idle(4);
    assert!(texts(&window).iter().any(|t| t == aside), "a move with no month says so");
    Ok(())
}

/// Only the Moves tile of a plan with regions or moves is offered.
#[test]
fn the_moves_tile_is_offered_only_with_regions_or_moves() -> Got<()> {
    // The England pack has regions: offered.
    let (_dir, shell) = uk_shell()?;
    assert!(screen(&shell).tile_status(PlanTaskKind::Moves).is_some(), "regions: offered");
    // The sample's pack has none: not offered, until the plan holds a move.
    let (_dir, mut shell) = sample_shell(sample::ID)?;
    let mut model = screen(&shell);
    assert!(model.regions().is_empty(), "the sample has no regions");
    assert!(model.tile_status(PlanTaskKind::Moves).is_none(), "no regions and no moves: not offered");
    let args = json!({ "household": sample::ID, "scenario": shell.scenario().ok_or("a plan")?, "moves": [
        { "from": "PlanStart", "region": "x" } ] });
    shell.command(ops_scenarios::SET_MOVES, args)?;
    model.refresh(&shell);
    assert!(model.tile_status(PlanTaskKind::Moves).is_some(), "a saved move: offered");
    Ok(())
}

/// Try's confirm, with the mode off: it turns What-if on, holds the edits, saves nothing, closes the task and gives the
/// focus to the tile; Cancel after moving a slider asks first.
#[test]
fn try_a_change_confirms_into_the_what_if_mode_and_cancel_asks_first() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    assert!(!shell.borrow().model.what_if(), "the mode is off");
    open_task(&mut window, PlanTaskKind::Try)?;
    for slider in ["Retirement age: Ellis", "Spending level"] {
        tab_to(&mut window, slider);
        window.key(Key::ArrowRight, Modifiers::NONE).key(Key::ArrowRight, Modifiers::NONE).idle(3);
    }
    // Cancel after moving a slider asks first, and keeping on editing loses nothing.
    press(&mut window, "Cancel")?;
    assert!(window.by_label("Keep editing").is_some(), "Cancel after a slider moved asks first");
    press(&mut window, "Keep editing")?;
    assert!(!shell.borrow().model.what_if(), "nothing was tried by asking");
    confirm(&mut window, "Try these changes")?;
    assert!(window.by_label(task_heading(PlanTaskKind::Try)).is_none(), "the task closed");
    let held = shell.borrow().model.what_if() && !shell.borrow().model.what_if_edits().is_empty();
    assert!(held, "the what-if mode is on and holds the edits");
    assert!(!shell.borrow().model.unsaved(), "nothing is saved");
    assert!(
        focused_name(&window).starts_with(PlanTaskKind::Try.title()),
        "the focus is on the tile: {}",
        focused_name(&window)
    );
    Ok(())
}

/// Another plan chosen with a name typed asks first, so the name does not carry over silently.
#[test]
fn another_plan_chosen_over_a_typed_name_asks_first() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    open_task(&mut window, PlanTaskKind::Manage)?;
    tab_to(&mut window, "New name");
    window.key(Key::A, Modifiers::COMMAND).type_text("Typed name").idle(3);
    let other = window.by_label("Retire at 67").ok_or("the other plan is a choice")?;
    window.click(&other).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "choosing another plan with a name typed asks first");
    press(&mut window, "Keep editing")?;
    assert!(window.by_label(task_heading(PlanTaskKind::Manage)).is_some(), "the task stays");
    // Discard: the plan chosen shows its own name, not the one typed for the other.
    let other = window.by_label("Retire at 67").ok_or("the other plan is a choice")?;
    window.click(&other).idle(4);
    press(&mut window, "Discard")?;
    window.idle(4);
    let tree = window.tree();
    let field = tree
        .with_role(Role::Node(AccessRole::TextInput))
        .into_iter()
        .find(|k| tree.name_of(*k).is_some_and(|n| n.starts_with("New name")))
        .ok_or("the name field")?;
    assert_eq!(tree.value_of(field).unwrap_or_default(), "Retire at 67", "the field holds the plan's own name");
    Ok(())
}

/// The inflation typed in "Inflation and returns", above the Advanced fold, does not open the fold or announce it.
#[test]
fn typing_inflation_leaves_the_advanced_fold_closed_and_announces_nothing() -> Got<()> {
    // Every figure the pack publishes, so nothing is the user's own and the fold starts closed.
    let tiers = ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"];
    let mut figures =
        vec![("/correlation".to_owned(), json!({ "Uniform": 0.82 })), ("/inflation".to_owned(), json!(0.02))];
    for (tier, (ret, spread)) in
        tiers.iter().zip([(0.065, 0.193), (0.058, 0.165), (0.05, 0.14), (0.039, 0.113), (0.028, 0.104)])
    {
        figures.push((format!("/returns/{tier}"), json!(ret)));
        figures.push((format!("/volatility/{tier}"), json!(spread)));
    }
    let all: Vec<(&str, Value)> = figures.iter().map(|(p, v)| (p.as_str(), v.clone())).collect();
    let (_dir, mut window, _shell) = window_with(PlanTaskKind::Figures, &all)?;
    let shown = |window: &Fixture| window.by_label("Mean yearly return, very aggressive allocation").is_some();
    let before = shown(&window);
    assert!(!before, "the fold starts closed over published figures");
    tab_to(&mut window, "Inflation");
    window.key(Key::A, Modifiers::COMMAND).type_text("3.1");
    take_output(window.ctx());
    window.key(Key::Tab, Modifiers::NONE).idle(2);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(!shown(&window), "the fold stayed closed");
    assert!(said.iter().all(|s| !s.contains("is open")), "no fold is announced as open: {said:?}");
    Ok(())
}

/// Turning "Run simulated paths too" on brings the two share rows into the rows the table shows at once.
#[test]
fn turning_the_simulated_paths_on_brings_their_share_rows_into_view() -> Got<()> {
    use retirecraft_ui::screens::compare::result_name;
    let (_dir, mut window, shell) = window()?;
    let shares = [result_name("success_rate"), result_name("cut_share")];
    let shown = |window: &Fixture| window.texts().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    assert!(shares.iter().all(|s| !shown(&window).contains(s)), "no share row without the paths");
    press(&mut window, "Run simulated paths too")?;
    let landed = wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        shell.borrow().model.compare_run().is_some_and(|r| r.landed().is_some_and(|l| l.ask.paths))
    });
    assert!(landed, "the comparison with paths landed");
    window.idle(3);
    let texts = shown(&window);
    for share in &shares {
        assert!(texts.contains(share), "{share} is among the rows shown: {texts:?}");
    }
    Ok(())
}

/// A confirm refused partway keeps the task open with its refusal and the rest of its draft: the commits its earlier
/// steps made are its own, not a change made elsewhere.
#[test]
fn a_confirm_refused_partway_keeps_the_task_open_its_reason_and_the_rest_of_its_draft() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = current_scenario(&shell)?;
    let id = scenario.get("id").and_then(Value::as_str).ok_or("the plan's id")?.to_owned();
    let expenses: Vec<String> = scenario
        .get("streams")
        .and_then(Value::as_array)
        .map(|all| {
            all.iter()
                .filter(|s| s.get("direction").and_then(Value::as_str) == Some("Expense"))
                .filter_map(|s| s.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for stream in &expenses {
        shell.command(
            ops_scenarios::REMOVE_STREAM,
            json!({ "household": UK, "scenario": id, "id": stream, "confirm": true }),
        )?;
    }
    let mut model = screen(&shell);
    // The age is taken first; the spending slider has nothing to scale, so the confirm is refused after it.
    through_task(&mut model, &mut shell, PlanTaskKind::Try, |draft| {
        if let PlanDraft::Try(t) = draft {
            for (_, age) in &mut t.ages {
                *age += 1;
            }
            t.spending = 1.2;
        }
    });
    model.refresh(&shell);
    assert!(model.task().is_some(), "the task stays open: {:?} {:?}", model.take_said(), model.problem());
    assert!(model.problem().is_some_and(|p| p.contains("no spending")), "its reason is shown: {:?}", model.problem());
    assert!(model.take_said().iter().all(|s| !s.contains("changed elsewhere")), "it is not called a change elsewhere");
    let Some(PlanDraft::Try(t)) = model.task().map(|t| t.draft.clone()) else { return Err("the draft".into()) };
    assert!(t.spending > 1.0, "the rest of the draft is kept");
    Ok(())
}
