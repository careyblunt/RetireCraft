//! The Withdrawals screen: its view model run headless over the England sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), what the Cash flow run says was drawn and converted, and what a keyboard and a screen reader reach in it
//! (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_household, uk_shell};
use crate::uk::measured_window;
use crate::{RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ui::screens::data::{Boundary, ConversionData, DrawdownData, PhaseStartData};
use retirecraft_ui::screens::withdrawals::{
    ConversionDraft, DrawnModel, PhaseDraft, WithdrawalsIntent, WithdrawalsModel,
};
use retirecraft_ui::screens::withdrawals_view::WithdrawalsScreen;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use std::cell::RefCell;
use std::rc::Rc;

fn screen(shell: &ShellModel) -> WithdrawalsModel {
    let mut model = WithdrawalsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    assert!(model.lists_error().is_none(), "{:?}", model.lists_error());
    model
}

fn phases(model: &WithdrawalsModel) -> usize {
    match model.current().map(|s| &s.drawdown) {
        Some(DrawdownData::Phased(phases)) => phases.len(),
        _ => 0,
    }
}

/// What the shell's Cash flow run, run to its end, says was drawn and converted.
fn drawn(shell: &mut ShellModel) -> Got<DrawnModel> {
    let run = shell.cash_flow().ok_or("the Cash flow run starts")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the run failed: {} ({})", failure.message, failure.code).into());
    }
    let landed = run.landed().ok_or("the run landed")?;
    Ok(DrawnModel::of(landed, run))
}

#[test]
fn the_drawdown_and_what_the_pack_offers_read_as_the_screens_typed_results() {
    let (_dir, shell) = uk_shell().expect("the UK household opens");
    let model = screen(&shell);
    assert_eq!(phases(&model), 2, "the sample's scenario draws in two phases");
    assert!(!model.kinds().is_empty() && !model.targets().is_empty());
    // The UK plan allows tax-free cash to be taken from a pension, so the conversion editor is shown.
    assert!(!model.pairs().is_empty(), "the UK plan has conversion pairs");
    assert!(!model.conversion_sources().is_empty());
    // The typed policy is the household's, every field of it: a set_drawdown of it would change nothing.
    let original = uk_household().expect("the sample reads");
    let policy = serde_json::to_value(&model.current().expect("a current scenario").drawdown).expect("it writes");
    assert_eq!(policy, original["scenarios"][0]["drawdown"]);
}

#[test]
fn a_phase_without_a_start_is_not_added_and_the_screen_says_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::OpenPhase);
    let draft = model.new_phase().cloned().expect("the form opens");
    assert_eq!(draft.start, None, "a later phase's start is chosen, not assumed");
    model.apply(&mut shell, WithdrawalsIntent::EditPhase(PhaseDraft { name: "Later".to_owned(), start: None }));
    model.apply(&mut shell, WithdrawalsIntent::AddPhase);
    assert!(model.problem().is_some() && model.new_phase().is_some(), "the form stays open and says why");
    assert!(!model.take_said().is_empty(), "and it is announced");
    assert_eq!(phases(&model), 2);
    assert!(!shell.unsaved());
}

#[test]
fn a_phase_added_from_a_later_point_joins_the_policy() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::OpenPhase);
    let start = Some(PhaseStartData::Boundary(Boundary::AtDeath("ellis".to_owned())));
    model.apply(&mut shell, WithdrawalsIntent::EditPhase(PhaseDraft { name: "After Ellis".to_owned(), start }));
    model.apply(&mut shell, WithdrawalsIntent::AddPhase);
    assert_eq!(model.problem(), None);
    assert!(model.new_phase().is_none(), "the form closes");
    assert_eq!(phases(&model), 3);
    assert!(shell.unsaved());
}

#[test]
fn the_first_phase_of_a_proportional_policy_starts_at_the_plan_start() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Proportional));
    assert_eq!(model.current().map(|s| &s.drawdown), Some(&DrawdownData::Proportional));
    model.apply(&mut shell, WithdrawalsIntent::OpenPhase);
    let draft = model.new_phase().cloned().expect("the form opens");
    assert_eq!(draft.start, Some(PhaseStartData::Boundary(Boundary::PlanStart)), "as core requires");
    model.apply(&mut shell, WithdrawalsIntent::EditPhase(PhaseDraft { name: "Only".to_owned(), ..draft }));
    model.apply(&mut shell, WithdrawalsIntent::AddPhase);
    assert_eq!(model.problem(), None);
    assert_eq!(phases(&model), 1);
}

#[test]
fn a_conversion_into_an_account_the_plan_does_not_allow_is_not_added() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::OpenConversion);
    let draft =
        ConversionDraft { from: Some("ellis-dc".to_owned()), to: Some("ellis-isa".to_owned()), amount: Some(5000.0) };
    model.apply(&mut shell, WithdrawalsIntent::EditConversion(draft));
    model.apply(&mut shell, WithdrawalsIntent::AddConversion);
    assert!(model.problem().is_some() && model.new_conversion().is_some(), "the form stays open and says why");
    assert!(model.current().is_some_and(|s| s.conversions.is_empty()));
}

#[test]
fn a_conversion_added_is_converted_on_the_cash_flow_run() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = drawn(&mut shell).expect("the run lands");
    model.apply(&mut shell, WithdrawalsIntent::OpenConversion);
    let targets = model.conversion_targets("ellis-dc");
    assert!(targets.iter().any(|(id, _)| id == "ellis-cash"), "tax-free cash goes into cash: {targets:?}");
    let draft =
        ConversionDraft { from: Some("ellis-dc".to_owned()), to: Some("ellis-cash".to_owned()), amount: Some(5000.0) };
    model.apply(&mut shell, WithdrawalsIntent::EditConversion(draft));
    model.apply(&mut shell, WithdrawalsIntent::AddConversion);
    assert_eq!(model.problem(), None);
    assert!(model.current().is_some_and(|s| s.conversions.len() == 1));
    let after = drawn(&mut shell).expect("the run lands again");
    assert!(after.converted_total() > before.converted_total(), "the conversion moves money");
}

#[test]
fn a_conversion_the_projection_sets_aside_is_said_to_be_set_aside() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    // It ends before it starts: the projection sets it aside, with a warning (R15).
    let backwards = ConversionData {
        from: "ellis-dc".to_owned(),
        to: "ellis-cash".to_owned(),
        rule: retirecraft_ui::screens::data::ConversionRuleData::Fixed {
            amount: 5000.0,
            growth: retirecraft_ui::screens::data::Growth::Inflation { floor: None, cap: None },
        },
        start: Boundary::PlanEnd,
        end: Boundary::PlanStart,
        pay_tax_from: None,
    };
    model.apply(&mut shell, WithdrawalsIntent::SetConversions(vec![backwards]));
    assert_eq!(model.problem(), None);
    let drawn = drawn(&mut shell).expect("the run lands");
    let codes = drawn.set_aside.get(&1).cloned().unwrap_or_default();
    assert!(
        codes.iter().any(|c| c.starts_with("conversion_")),
        "conversion 1 is set aside, by code: {:?}",
        drawn.set_aside
    );
}

#[test]
fn the_accounts_drawn_add_up_to_each_years_withdrawals() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let drawn = drawn(&mut shell).expect("the run lands");
    assert!(!drawn.accounts.is_empty(), "the plan draws on some account");
    let run = shell.cash_flow().expect("the run is kept");
    let landed = run.landed().expect("it landed");
    for (year, out) in drawn.years.iter().zip(&landed.years) {
        let sum: f64 = year.by_account.iter().sum();
        // Each amount is rounded where the run gives it, so the parts can be a penny or two off the total.
        assert!((sum - out.withdrawals.total).abs() < 0.05, "{}: {sum} against {}", year.label, out.withdrawals.total);
    }
}

/// The shell over the England sample, showing the Withdrawals screen, drawn until the Cash flow run has landed.
fn window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_after(|_| {})
}

/// [`window`], after `setup` has changed the shell first.
fn window_after(setup: impl FnOnce(&mut ShellModel)) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    setup(&mut model);
    model.apply(Intent::Show(View::Withdrawals));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let landed = wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        shell.borrow_mut().model.cash_flow().is_some_and(|r| r.landed().is_some() && !r.running())
    });
    if !landed {
        return Err("the Cash flow run did not land".into());
    }
    fixture.idle(3);
    Ok((dir, fixture, shell))
}

fn control_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let titles: Vec<&str> = View::ALL.iter().map(|v| v.title()).collect();
    let roles = [AccessRole::Button, AccessRole::TextInput, AccessRole::ComboBox, AccessRole::Slider];
    roles
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .filter(|name| !titles.contains(&name.as_str()))
        .collect()
}

fn duplicates(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    names.iter().filter(|n| !seen.insert(n.as_str())).cloned().collect()
}

#[test]
fn the_withdrawals_screen_names_its_controls_once_each_and_the_runtime_finds_nothing_wrong() {
    let (_dir, window, _shell) = window().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert_eq!(duplicates(&names), Vec::<String>::new(), "no two controls share a name");
    for wanted in ["Drawdown policy", "Name of phase 1", "Phase 2 starts at", "Add a phase", "Add a conversion"] {
        assert!(names.iter().any(|n| n.starts_with(wanted)), "{wanted} is reached by name: {names:?}");
    }
    let tree = window.tree();
    let images: Vec<String> = tree
        .with_role(Role::Node(AccessRole::Image))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect();
    assert!(images.iter().any(|n| n.starts_with("Withdrawals by account")), "the chart is named: {images:?}");
}

#[test]
fn the_keyboard_opens_the_phase_form_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Add a phase");
    assert!(focused_name(&window).starts_with("Add a phase"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the phase").is_some(), "Enter opens the form");
    assert!(focused_name(&window).starts_with("Phase name"), "the focus is on its name: {}", focused_name(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open form too");
    let reached = tab_to(&mut window, "Cancel adding the phase");
    assert!(focused_name(&window).starts_with("Cancel adding"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the phase").is_none(), "Cancel closes the form");
    assert!(focused_name(&window).starts_with("Add a phase"), "the focus goes back: {}", focused_name(&window));
}

#[test]
fn the_phase_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = WithdrawalsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| {
        screen.show(ui, shell);
    });
    add_form_takes_the_focus(&mut window, "Add a phase", "Phase name");
    Ok(())
}

#[test]
fn the_keyboard_opens_the_conversion_form_on_its_first_field() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Add a conversion");
    assert!(focused_name(&window).starts_with("Add a conversion"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(
        focused_name(&window).starts_with("Convert from"),
        "the focus is on its first field: {}",
        focused_name(&window)
    );
    let reached = tab_to(&mut window, "Cancel adding the conversion");
    assert!(focused_name(&window).starts_with("Cancel adding"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Add a conversion"), "the focus goes back: {}", focused_name(&window));
}

#[test]
fn a_set_aside_note_is_not_shown_once_the_household_has_changed_since_the_run() {
    let (_dir, mut window, shell) = window_after(|shell| {
        let mut model = screen(shell);
        let backwards = ConversionData {
            from: "ellis-dc".to_owned(),
            to: "ellis-cash".to_owned(),
            rule: retirecraft_ui::screens::data::ConversionRuleData::Fixed {
                amount: 5000.0,
                growth: retirecraft_ui::screens::data::Growth::Inflation { floor: None, cap: None },
            },
            start: Boundary::PlanEnd,
            end: Boundary::PlanStart,
            pay_tax_from: None,
        };
        model.apply(shell, WithdrawalsIntent::SetConversions(vec![backwards]));
    })
    .expect("the window opens");
    // Tall enough for the whole page, the conversions at its foot too.
    window.window(vec2(1280.0, 6000.0)).idle(3);
    let noted = |window: &Fixture| window.texts().iter().any(|t| t.text.contains("set conversion 1 aside"));
    assert!(shell.borrow().model.cash_flow_current(), "the run landed is of the household as it is");
    assert!(noted(&window), "the conversion is said to be set aside");
    let rename = serde_json::json!({ "household": UK, "id": "retire-at-67", "name": "Retire later" });
    shell.borrow_mut().model.command(retirecraft_ops::scenarios::RENAME_SCENARIO, rename).expect("the rename is taken");
    assert!(!shell.borrow().model.cash_flow_current(), "the run is of the household before the rename");
    // One pass: the run the edit calls for starts in it, and cannot have landed before the page is drawn.
    window.frame(vec![]);
    assert!(!noted(&window), "the note of the earlier run is not shown");
}

#[test]
fn removing_a_conversion_while_the_conversion_form_is_open_gives_the_focus_to_the_form() {
    let (_dir, mut window, _shell) = window_after(|shell| {
        let mut model = screen(shell);
        model.apply(shell, WithdrawalsIntent::OpenConversion);
        let draft = ConversionDraft {
            from: Some("ellis-dc".to_owned()),
            to: Some("ellis-cash".to_owned()),
            amount: Some(5000.0),
        };
        model.apply(shell, WithdrawalsIntent::EditConversion(draft));
        model.apply(shell, WithdrawalsIntent::AddConversion);
    })
    .expect("the window opens");
    // A click opens the form, and Shift+Tab goes back up to the Remove button just above it: no long traversal. The
    // window is tall enough for the whole page, so the button is on screen to be clicked.
    window.window(vec2(1280.0, 6000.0)).idle(3);
    let add = window.by_label("Add a conversion");
    assert!(add.is_some(), "the add button is drawn");
    if let Some(add) = add {
        window.click(&add).idle(4);
    }
    assert!(focused_name(&window).starts_with("Convert from"), "the form is open: {}", focused_name(&window));
    let mut reached = Vec::new();
    for _ in 0..40 {
        window.key(Key::Tab, Modifiers::SHIFT).idle(1);
        reached.push(focused_name(&window));
        if focused_name(&window).starts_with("Remove conversion 1") {
            break;
        }
    }
    assert!(focused_name(&window).starts_with("Remove conversion 1"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.starts_with("Remove conversion")), "the conversion is gone: {names:?}");
    assert!(focused_name(&window).starts_with("Convert from"), "the focus: {}", focused_name(&window));
}

#[test]
fn taking_an_account_out_of_a_phase_keeps_the_focus_in_that_phase() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Take ");
    let name = focused_name(&window);
    assert!(name.ends_with("out of phase 1"), "Tab reaches phase 1's first entry: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let names = control_names(&window);
    assert!(!names.contains(&name), "the entry is gone: {names:?}");
    assert!(focused_name(&window).starts_with("Phase 1: add to the order"), "the focus: {}", focused_name(&window));
}
