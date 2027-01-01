//! The Withdrawals screen: its view model run headless over the England sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), what the Cash flow run says was drawn and converted, and what a keyboard and a screen reader reach in it
//! (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, said_after, tab_to, uk_household, uk_shell};
use crate::hub::{hub_parts_of, tiles_at_least_the_grid_s_width};
use crate::uk::measured_window;
use crate::{RUN_TIMEOUT, RegionGuard, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::i18n::Region;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_money::Style;
use retirecraft_ui::format::money;
use retirecraft_ui::i18n::set_region;
use retirecraft_ui::screens::data::{
    Boundary, ConversionData, DrawdownData, PhaseData, PhaseRuleData, PhaseStartData, StackEntryData, StackSourceData,
    TargetScopeData,
};
use retirecraft_ui::screens::withdrawals::{
    ConversionDraft, DrawnModel, PhaseDraft, WithdrawalsIntent, WithdrawalsModel, WithdrawalsTaskKind,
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
    assert!(drawn.set_aside.contains(&1), "conversion 1 is set aside: {:?}", drawn.set_aside);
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

/// The chart's layers, account by account, add up to what the run says was withdrawn in each tax year: the chart shows
/// the run's withdrawals, none left out and none counted twice.
#[test]
fn the_charts_layers_add_up_to_the_runs_withdrawals_each_year() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let drawn = drawn(&mut shell).expect("the run lands");
    let layers = drawn.series();
    assert_eq!(layers.len(), drawn.accounts.len(), "a layer for each account drawn");
    let run = shell.cash_flow().expect("the run is kept");
    let landed = run.landed().expect("it landed");
    assert!(!landed.years.is_empty() && layers.iter().all(|(_, values)| values.len() == landed.years.len()));
    for (at, year) in landed.years.iter().enumerate() {
        let sum: f64 = layers.iter().map(|(_, values)| values[at]).sum();
        assert!(
            (sum - year.withdrawals.total).abs() < 0.05,
            "{}: {sum} against {}",
            year.tax_year.label,
            year.withdrawals.total
        );
    }
}

#[test]
fn a_task_changes_nothing_until_it_is_confirmed_and_then_runs_one_command() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Policy));
    let mut draft = model.task().expect("the task opens").draft.clone();
    assert!(!model.task().is_some_and(|t| t.changed()) && !model.typed_at(&shell), "opened, nothing is typed");
    draft.policy = DrawdownData::Proportional;
    model.apply(&mut shell, WithdrawalsIntent::EditTask(draft));
    assert!(model.typed_at(&shell), "the choice counts as typed");
    assert_eq!(phases(&model), 2, "the plan is as it was");
    assert!(!shell.unsaved());
    model.apply(&mut shell, WithdrawalsIntent::ConfirmTask);
    assert_eq!(model.problem(), None);
    assert!(model.task().is_none(), "the task closes");
    assert_eq!(model.current().map(|s| &s.drawdown), Some(&DrawdownData::Proportional));
    assert!(shell.unsaved());
}

#[test]
fn a_task_closes_and_says_so_when_what_it_changes_was_changed_elsewhere() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Phases));
    assert!(model.task().is_some());
    model.take_said();
    let mut other = screen(&shell);
    other.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Proportional));
    model.refresh(&shell);
    assert!(model.task().is_none(), "the task closed");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("changed elsewhere")), "{said:?}");
    // What the task does not change leaves it open: the conversions, for a task of the policy.
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Policy));
    other.apply(&mut shell, WithdrawalsIntent::SetConversions(Vec::new()));
    model.refresh(&shell);
    assert!(model.task().is_some(), "a change to the conversions leaves the policy's task open");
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
    let roles = [AccessRole::Button, AccessRole::TextInput, AccessRole::ComboBox, AccessRole::Slider];
    roles
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// The tiles' titles: each is the name of its button.
const POLICY_TILE: &str = "Choose how accounts are drawn";
const PHASES_TILE: &str = "Phases and the order of accounts";
const CONVERSIONS_TILE: &str = "Conversions";
const TILES: [&str; 3] = [POLICY_TILE, PHASES_TILE, CONVERSIONS_TILE];

/// Opens the task whose tile is named `tile`, by keyboard: Tab to its button, then Enter.
fn open_task(window: &mut Fixture, tile: &str) {
    let reached = tab_to(window, tile);
    assert!(focused_name(window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Presses the button named `name`, by keyboard.
fn press(window: &mut Fixture, name: &str) {
    let reached = tab_to(window, name);
    assert!(focused_name(window).starts_with(name), "Tab reaches {name}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Adds a conversion to the England sample's current plan through the model.
fn add_conversion(shell: &mut ShellModel) {
    let mut model = screen(shell);
    model.apply(shell, WithdrawalsIntent::OpenConversion);
    let draft =
        ConversionDraft { from: Some("ellis-dc".to_owned()), to: Some("ellis-cash".to_owned()), amount: Some(5000.0) };
    model.apply(shell, WithdrawalsIntent::EditConversion(draft));
    model.apply(shell, WithdrawalsIntent::AddConversion);
    assert_eq!(model.problem(), None);
}

/// Moved from the conversions' fold (#432), which the hub no longer has: a plan's conversions are its own, so the task
/// opened in one plan shows that plan's, and another plan's task shows its own.
#[test]
fn a_conversions_task_shows_its_own_plans_conversions_and_closes_when_the_plan_changes() -> Got<()> {
    let mut scenarios = Vec::new();
    let (_dir, mut window, shell) = window_after(|shell| {
        let reading = retirecraft_ui::screens::common::read_household(shell).expect("the household reads");
        scenarios = reading.household.scenarios.iter().map(|s| s.id.clone()).collect();
        // Only the first plan has a conversion.
        if let Some(first) = scenarios.first() {
            shell.apply(Intent::SelectScenario(first.clone()));
            add_conversion(shell);
        }
    })?;
    let other = scenarios.get(1).cloned().ok_or("a second scenario")?;
    let amount = "Conversion 1: amount each year";
    open_task(&mut window, CONVERSIONS_TILE);
    assert!(window.by_label(amount).is_some(), "the plan's conversion is in its task");
    shell.borrow_mut().model.apply(Intent::SelectScenario(other));
    window.idle(30);
    assert!(window.by_label(amount).is_none(), "the task closed with the plan");
    assert!(window.by_label(CONVERSIONS_TILE).is_some(), "and the hub is back");
    open_task(&mut window, CONVERSIONS_TILE);
    assert!(window.by_label(amount).is_none(), "the other plan's task shows none of the first plan's");
    Ok(())
}

fn duplicates(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    names.iter().filter(|n| !seen.insert(n.as_str())).cloned().collect()
}

#[test]
fn the_withdrawals_hub_and_each_task_name_their_controls_once_each_and_the_runtime_finds_nothing_wrong() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert_eq!(duplicates(&names), Vec::<String>::new(), "no two controls share a name");
    for tile in TILES {
        assert!(names.iter().any(|n| n.starts_with(tile)), "{tile} is reached by name: {names:?}");
    }
    let tree = window.tree();
    let images: Vec<String> = tree
        .with_role(Role::Node(AccessRole::Image))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect();
    assert!(images.iter().any(|n| n.starts_with("Withdrawals by account")), "the chart is named: {images:?}");
    let wanted = [
        (POLICY_TILE, vec!["Drawdown policy"]),
        (PHASES_TILE, vec!["Name of phase 1", "Phase 1 draws", "Phase 1: add to the order"]),
        (CONVERSIONS_TILE, vec!["Convert from", "Add this conversion"]),
    ];
    for (tile, controls) in wanted {
        open_task(&mut window, tile);
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "{tile}");
        let names = control_names(&window);
        assert_eq!(duplicates(&names), Vec::<String>::new(), "{tile}: no two controls share a name");
        for wanted in controls {
            assert!(names.iter().any(|n| n.starts_with(wanted)), "{tile}: {wanted} is reached by name: {names:?}");
        }
        press(&mut window, "Cancel");
    }
}

/// Moved from the inline phase form (#480): a task's Cancel gives the focus back to its tile.
#[test]
fn the_keyboard_opens_the_phases_task_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PHASES_TILE);
    assert!(window.by_label("Save the phases").is_some(), "Enter opens the task");
    assert!(window.by_label(PHASES_TILE).is_none(), "the task takes the hub's place");
    assert!(focused_name(&window).starts_with("Withdrawals: phases"), "the heading: {}", focused_name(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
    press(&mut window, "Cancel");
    assert!(window.by_label("Save the phases").is_none(), "Cancel closes the task");
    assert!(focused_name(&window).starts_with(PHASES_TILE), "the focus goes back: {}", focused_name(&window));
}

/// Every task returns to the hub, by Back and by Cancel, and the focus goes to its tile.
#[test]
fn every_task_returns_to_the_hub() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    for tile in TILES {
        for leave in ["Back to Withdrawals", "Cancel"] {
            open_task(&mut window, tile);
            assert!(window.by_label(tile).is_none(), "{tile}: the task takes the hub's place");
            press(&mut window, leave);
            assert!(window.by_label(tile).is_some(), "{tile}: {leave} returns to the hub");
            assert!(focused_name(&window).starts_with(tile), "{tile}: the focus: {}", focused_name(&window));
        }
    }
}

/// The hub is the output, then three tiles: at 1280 by 720 each is at least as wide as the grid promises and not cut at
/// the right, and at 1920 by 1080 each is in view under the output.
#[test]
fn the_tiles_fit_and_at_the_reference_size_are_in_view_under_the_output() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    for size in [vec2(1280.0, 720.0), vec2(1920.0, 1080.0)] {
        window.window(size).idle(6);
        let (output, tiles) = hub_parts_of(&window, "Withdrawals by account", &TILES)?;
        assert_eq!(tiles.len(), TILES.len(), "{size:?}: each tile is drawn: {tiles:?}");
        tiles_at_least_the_grid_s_width(&window, &tiles);
        for (title, tile) in &tiles {
            assert!(tile.right() <= size.x, "{size:?}: {title} is not cut on the right: {tile:?}");
            assert!(tile.top() >= output.bottom(), "{size:?}: {title} is under the output");
            if size.y > 1000.0 {
                let tree = window.tree();
                let region = tree
                    .with_role(Role::Node(AccessRole::Group))
                    .into_iter()
                    .find(|k| tree.name_of(*k) == Some("Withdrawals"))
                    .and_then(|k| tree.bounds_of(k))
                    .ok_or("the screen's region")?;
                assert!(tile.bottom() <= region.bottom(), "{size:?}: {title} is in view: {tile:?} {region:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_phase_task_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = WithdrawalsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| {
        screen.show(ui, shell);
    });
    add_form_takes_the_focus(&mut window, PHASES_TILE, "Withdrawals: phases");
    Ok(())
}

#[test]
fn the_keyboard_reaches_the_conversion_form_in_the_conversions_task() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, CONVERSIONS_TILE);
    let reached = tab_to(&mut window, "Convert from");
    assert!(focused_name(&window).starts_with("Convert from"), "Tab reaches the form: {reached:?}");
    let reached = tab_to(&mut window, "Add this conversion");
    assert!(focused_name(&window).starts_with("Add this conversion"), "and its button: {reached:?}");
}

/// What the hub's count line says when the projection sets a conversion aside: outside "About this chart", so it is not
/// hidden; and not said once the household has changed since the run.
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
    window.window(vec2(1280.0, 6000.0)).idle(3);
    let counted = |window: &Fixture| window.texts().iter().any(|t| t.text.contains("see About this chart"));
    let noted = |window: &Fixture| window.texts().iter().any(|t| t.text.contains("set conversion 1 aside"));
    assert!(shell.borrow().model.cash_flow_current(), "the run landed is of the household as it is");
    assert!(counted(&window), "the hub counts the set-aside conversion");
    assert!(
        window.texts().iter().any(|t| t.text.contains("Needs attention")),
        "and the conversions' tile says it needs attention"
    );
    open_task(&mut window, CONVERSIONS_TILE);
    assert!(noted(&window), "the task says it is set aside");
    let rename = serde_json::json!({ "household": UK, "id": "retire-at-67", "name": "Retire later" });
    shell.borrow_mut().model.command(retirecraft_ops::scenarios::RENAME_SCENARIO, rename).expect("the rename is taken");
    assert!(!shell.borrow().model.cash_flow_current(), "the run is of the household before the rename");
    // One pass: the run the edit calls for starts in it, and cannot have landed before the page is drawn.
    window.frame(vec![]);
    assert!(!noted(&window), "the note of the earlier run is not shown");
}

/// Moved from the inline conversion form: removing a conversion in the task gives the focus to the form for another.
#[test]
fn removing_a_conversion_in_the_task_gives_the_focus_to_the_form() {
    let (_dir, mut window, _shell) = window_after(add_conversion).expect("the window opens");
    open_task(&mut window, CONVERSIONS_TILE);
    press(&mut window, "Remove conversion 1");
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.starts_with("Remove conversion")), "the conversion is gone: {names:?}");
    assert!(focused_name(&window).starts_with("Convert from"), "the focus: {}", focused_name(&window));
}

#[test]
fn taking_an_account_out_of_a_phase_keeps_the_focus_in_that_phase() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PHASES_TILE);
    let reached = tab_to(&mut window, "Take ");
    let name = focused_name(&window);
    assert!(name.ends_with("out of phase 1"), "Tab reaches phase 1's first entry: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let names = control_names(&window);
    assert!(!names.contains(&name), "the entry is gone: {names:?}");
    assert!(focused_name(&window).starts_with("Phase 1: add to the order"), "the focus: {}", focused_name(&window));
}

/// The task changes nothing until it is confirmed: the entry taken out is still in the plan, and is gone once the
/// phases are saved.
#[test]
fn a_change_in_the_phases_task_reaches_the_plan_only_when_it_is_saved() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    let before = floors(&shell).len();
    open_task(&mut window, PHASES_TILE);
    tab_to(&mut window, "Take ");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(floors(&shell).len(), before, "nothing is saved yet");
    assert!(!shell.borrow().model.unsaved());
    press(&mut window, "Save the phases");
    assert_eq!(floors(&shell).len(), before - 1, "saving takes the entry out");
    assert!(focused_name(&window).starts_with(PHASES_TILE), "the focus goes back to the tile");
}

/// Every "keep at least" amount of the current scenario's phases, in order.
fn floors(shell: &Rc<RefCell<Shell>>) -> Vec<f64> {
    match screen(&shell.borrow().model).current().map(|s| s.drawdown.clone()) {
        Some(DrawdownData::Phased(phases)) => phases.iter().flat_map(|p| p.stack.iter().map(|e| e.floor)).collect(),
        _ => Vec::new(),
    }
}

/// The window's "keep at least" fields, whichever kind of field they are: their names and the values they show.
fn floor_fields(window: &Fixture) -> Vec<(String, String)> {
    let tree = window.tree();
    [AccessRole::TextInput, AccessRole::SpinButton]
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| {
            let name = tree.name_of(k).filter(|n| n.contains("keep at least"))?;
            Some((name.to_owned(), tree.value_of(k).unwrap_or_default().to_owned()))
        })
        .collect()
}

/// A money field shows its amount as every output writes money in the region (C6), and reads what is typed with or
/// without the symbol and the grouping, so each form stores the same amount, rounded once (P8, #305).
#[test]
fn a_money_field_shows_the_region_s_money_and_stores_each_typed_form_alike() -> Got<()> {
    let _region = RegionGuard::set("en-GB");
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PHASES_TILE);
    assert!(floors(&shell).iter().any(|f| *f >= 1000.0), "the sample keeps an amount that is grouped");
    // Phase 1 is the one shown: its fields are its own.
    let mut written: Vec<String> = phase_floors(&shell, 0).iter().map(|f| money("GBP", *f, Style::NoMinor)).collect();
    let mut shown: Vec<String> = floor_fields(&window).into_iter().map(|(_, value)| value).collect();
    written.sort();
    shown.sort();
    assert_eq!(shown, written, "the fields show the amounts as the outputs write them");

    let (first, _) = floor_fields(&window).into_iter().next().ok_or("a keep at least field")?;
    // Types `typed` into the first field, saves the phases and opens the task again.
    let set = |window: &mut Fixture, typed: &str| {
        let reached = tab_to(window, &first);
        assert!(focused_name(window).starts_with(&first), "Tab reaches it: {reached:?}");
        window.key(Key::A, Modifiers::COMMAND).type_text(typed).key(Key::Enter, Modifiers::NONE).idle(4);
        let tree = window.tree();
        let value = tree.value_of(tree.focused_key()).unwrap_or_default().to_owned();
        press(window, "Save the phases");
        open_task(window, PHASES_TILE);
        value
    };
    for typed in ["£12,500", "12,500", "12500", "12500.00", "12,500.004"] {
        set(&mut window, "1");
        assert!(!floors(&shell).contains(&12_500.0), "the field was set to another amount first");
        let value = set(&mut window, typed);
        assert!(floors(&shell).contains(&12_500.0), "{typed:?} stores the amount: {:?}", floors(&shell));
        assert_eq!(value, money("GBP", 12_500.0, Style::NoMinor), "after {typed:?} the field shows what it stored");
    }

    let generation = shell.borrow().model.generation();
    let before = floors(&shell);
    let tab = tab_to(&mut window, &first);
    assert!(focused_name(&window).starts_with(&first), "Tab reaches it: {tab:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("twelve pounds").key(Key::Enter, Modifiers::NONE).idle(4);
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("takes an amount of money")), "the field says why: {texts:?}");
    press(&mut window, "Save the phases");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    assert_eq!(floors(&shell), before);
    Ok(())
}

/// Every "keep at least" amount of phase `n` (from 0) of the current scenario.
fn phase_floors(shell: &Rc<RefCell<Shell>>, n: usize) -> Vec<f64> {
    match screen(&shell.borrow().model).current().map(|s| s.drawdown.clone()) {
        Some(DrawdownData::Phased(phases)) => {
            phases.get(n).map(|p| p.stack.iter().map(|e| e.floor).collect()).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// Text that is no amount, typed into a money field and left with Tab, is announced as well as shown beside the field,
/// once: the field reverts as the focus moves on, and the help line alone would go unheard (#317).
#[test]
fn a_money_field_left_with_tab_on_text_that_is_no_amount_announces_why_once() -> Got<()> {
    let _region = RegionGuard::set("en-GB");
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PHASES_TILE);
    let (first, _) = floor_fields(&window).into_iter().next().ok_or("a keep at least field")?;
    let reached = tab_to(&mut window, &first);
    assert!(focused_name(&window).starts_with(&first), "Tab reaches it: {reached:?}");
    let generation = shell.borrow().model.generation();
    window.key(Key::A, Modifiers::COMMAND).type_text("twelve pounds");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Tab, Modifiers::NONE);
    });
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    let refused = said.iter().filter(|s| s.contains("takes an amount of money")).count();
    assert_eq!(refused, 1, "the refusal is announced, once: {said:?}");
    Ok(())
}

/// A money field written for one region is written again for the next when the region changes, so what is edited in it
/// is read with the marks it shows: "£10,000" kept on into de-DE and edited would read as ten pounds (#305).
#[test]
fn a_money_field_follows_a_change_of_region() -> Got<()> {
    let _region = RegionGuard::set("en-GB");
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PHASES_TILE);
    let (name, _) = floor_fields(&window)
        .into_iter()
        .find(|(_, value)| *value == money("GBP", 10_000.0, Style::NoMinor))
        .ok_or("a field keeps £10,000")?;
    set_region(&Region::from_setting("de-DE"));
    window.idle(3);
    let shown = floor_fields(&window).into_iter().find(|(n, _)| *n == name).map(|(_, value)| value);
    assert_eq!(shown, Some(money("GBP", 10_000.0, Style::NoMinor)), "the field shows the new region's form");

    let reached = tab_to(&mut window, &name);
    assert!(focused_name(&window).starts_with(&name), "Tab reaches it: {reached:?}");
    // An edit of the text shown: its first digit, 1, becomes 2.
    window
        .key(Key::Home, Modifiers::NONE)
        .key(Key::Delete, Modifiers::NONE)
        .type_text("2")
        .key(Key::Enter, Modifiers::NONE)
        .idle(4);
    let shown = floor_fields(&window).into_iter().find(|(n, _)| *n == name).map(|(_, value)| value);
    assert_eq!(shown, Some(money("GBP", 20_000.0, Style::NoMinor)));
    press(&mut window, "Save the phases");
    assert!(floors(&shell).contains(&20_000.0), "the edit is read in the new region: {:?}", floors(&shell));
    Ok(())
}

/// A phase from the plan's start, drawing for `rule` with `stack`, for the tests of what the hub's line says.
fn phase(id: &str, name: &str, start: PhaseStartData, rule: PhaseRuleData, stack: Vec<StackEntryData>) -> PhaseData {
    PhaseData { id: id.to_owned(), name: name.to_owned(), start, rule, stack }
}

/// The rule of a phase that fills the pack's first target, for the first person when the target is a person's.
fn fill_target(model: &WithdrawalsModel) -> Got<PhaseRuleData> {
    let target = model.targets().first().ok_or("the pack has a target")?;
    let person = (target.scope == TargetScopeData::Person)
        .then(|| model.reading().and_then(|r| r.household.people.first()).map(|p| p.id.clone()))
        .flatten();
    Ok(PhaseRuleData::FillTarget { target: target.id.clone(), person })
}

/// What each account gave each tax year, under the drawdown `policy`, as the Cash flow run says.
fn drawn_under(shell: &mut ShellModel, policy: DrawdownData) -> Got<Vec<Vec<f64>>> {
    let mut model = screen(shell);
    model.apply(shell, WithdrawalsIntent::SetDrawdown(policy));
    assert_eq!(model.problem(), None);
    Ok(drawn(shell)?.years.into_iter().map(|y| y.by_account).collect())
}

/// What core does with a phase is what the hub's line says of it: a phase that fills a target has its order set aside
/// (the same withdrawals with the order either way round), so the line names no order for it; a phase with no order is
/// not drawn in proportion to balances (it draws differently from the proportional policy), so the line does not say
/// it is.
#[test]
fn the_lines_on_a_target_phase_and_a_phase_with_no_order_say_what_core_does() -> Got<()> {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let accounts: Vec<String> =
        model.reading().map(|r| r.household.accounts.iter().map(|a| a.id.clone()).collect()).unwrap_or_default();
    assert!(accounts.len() >= 2, "the sample has two accounts to order");
    let entry = |id: &String| StackEntryData { source: StackSourceData::Account(id.clone()), floor: 0.0 };
    let start = PhaseStartData::Boundary(Boundary::PlanStart);
    let rule = fill_target(&model)?;
    let with_order = |order: Vec<StackEntryData>| {
        DrawdownData::Phased(vec![phase("p1", "Target first", start.clone(), rule.clone(), order)])
    };
    let forward: Vec<StackEntryData> = accounts.iter().map(entry).collect();
    let backward: Vec<StackEntryData> = accounts.iter().rev().map(entry).collect();
    // Core: the order of a phase that fills a target is replaced, so its withdrawals do not depend on it.
    let one = drawn_under(&mut shell, with_order(forward.clone()))?;
    let other = drawn_under(&mut shell, with_order(backward))?;
    assert_eq!(one, other, "core ignores the order of a phase that fills a target");
    // So the line names no account of it.
    model.refresh(&shell);
    let line = model.policy_summary().expect("the plan has a line");
    for name in model.current().iter().flat_map(|_| forward.iter()).map(|e| model.source_name(&e.source)) {
        assert!(!line.contains(&name), "the line names {name}, which core does not use here: {line}");
    }
    // Core: a phase with no order draws by the kind of account, not in proportion to balances.
    let proportional = drawn_under(&mut shell, DrawdownData::Proportional)?;
    let unordered = drawn_under(
        &mut shell,
        DrawdownData::Phased(vec![phase("p1", "By kind", start, PhaseRuleData::Stack, Vec::new())]),
    )?;
    assert_ne!(proportional, unordered, "a phase with no order does not draw in proportion to balances");
    model.refresh(&shell);
    let line = model.policy_summary().expect("the plan has a line");
    assert!(!line.to_lowercase().contains("proportion"), "{line}");
    Ok(())
}

/// Phases are listed by start when every start is a fixed one, whatever order they are saved in; with a start that
/// depends on the household they keep their saved order; core refuses phased with none.
#[test]
fn the_line_lists_phases_by_start_and_core_refuses_a_phased_plan_with_none() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let date =
        |year| PhaseStartData::Boundary(Boundary::Date(retirecraft_ui::shell::results::Month { year, month: 6 }));
    let stack = PhaseRuleData::Stack;
    let at = |id: &str, name: &str, start| phase(id, name, start, stack.clone(), Vec::new());
    let plan_start = PhaseStartData::Boundary(Boundary::PlanStart);
    let order = |line: &str, names: &[&str]| {
        let places: Vec<Option<usize>> = names.iter().map(|n| line.find(n)).collect();
        places.iter().all(Option::is_some) && places.windows(2).all(|w| w[0] < w[1])
    };
    // Fixed starts saved out of order: the line lists them as core runs them.
    let list = vec![at("a", "First", plan_start.clone()), at("b", "Y2045", date(2045)), at("c", "Y2040", date(2040))];
    model.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Phased(list)));
    assert_eq!(model.problem(), None);
    let line = model.policy_summary().expect("a line");
    assert!(order(&line, &["First", "Y2040", "Y2045"]), "{line}");
    // A start that depends on the household keeps the saved order: this side cannot tell where it falls.
    let retire = PhaseStartData::Boundary(Boundary::AtRetirement("ellis".to_owned()));
    let list = vec![at("a", "First", plan_start), at("b", "Retire", retire), at("c", "Y2045", date(2045))];
    model.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Phased(list)));
    assert_eq!(model.problem(), None);
    let line = model.policy_summary().expect("a line");
    assert!(order(&line, &["First", "Retire", "Y2045"]), "{line}");
    // Core refuses phased with no phase, so the command is refused and the plan keeps its phases.
    let mut other = screen(&shell);
    other.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Phased(Vec::new())));
    assert!(other.problem().is_some(), "the empty policy is refused");
    assert_eq!(phases(&screen(&shell)), 3);
}

/// A task on a proportional plan leads to the task that chooses phases, and the tile says to choose them first.
#[test]
fn the_phases_task_on_a_proportional_plan_leads_to_the_task_that_chooses_phases() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.apply(&mut shell, WithdrawalsIntent::SetDrawdown(DrawdownData::Proportional));
    assert_eq!(model.phases_status().text(), "Choose drawing in phases first");
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Phases));
    model.apply(&mut shell, WithdrawalsIntent::GoToTask(WithdrawalsTaskKind::Policy));
    assert_eq!(model.task().map(|t| t.kind), Some(WithdrawalsTaskKind::Policy));
}

/// What the new phase's name field shows.
fn name_field(window: &Fixture) -> String {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::TextInput))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Phase name"))
        .and_then(|k| tree.value_of(k).map(str::to_owned))
        .unwrap_or_default()
}

/// What was typed for a new phase is not kept under the phase chosen: choosing "A new one" again shows it empty.
#[test]
fn the_new_phase_fields_are_empty_again_after_another_phase_was_chosen() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    open_task(&mut window, PHASES_TILE);
    // The radio group takes the focus on the phase chosen; the arrows move the choice.
    let choose = |window: &mut Fixture, name: &str, arrow: Key| {
        for _ in 0..6 {
            if focused_name(window).starts_with(name) {
                break;
            }
            window.key(arrow, Modifiers::NONE).idle(2);
        }
        assert!(focused_name(window).starts_with(name), "the arrows reach {name}: {}", focused_name(window));
        window.key(Key::Space, Modifiers::NONE).idle(4);
    };
    tab_to(&mut window, "Phase 1");
    choose(&mut window, "A new one", Key::ArrowDown);
    tab_to(&mut window, "Phase name");
    window.type_text("Typed").key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(name_field(&window), "Typed", "what is typed shows while the phase is new");
    tab_to(&mut window, "A new one");
    choose(&mut window, "Phase 1", Key::ArrowUp);
    choose(&mut window, "A new one", Key::ArrowDown);
    assert_eq!(name_field(&window), "", "the new phase's name starts empty");
}

/// Confirming the phases task with "A new one" chosen adds the phase the form describes to the plan's policy, and only
/// then.
#[test]
fn confirming_the_phases_task_on_a_new_phase_adds_it_to_the_plan() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = phases(&model);
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Phases));
    let mut draft = model.task().expect("the task opens").draft.clone();
    draft.which = None;
    draft.fresh = PhaseDraft {
        name: "After Ellis".to_owned(),
        start: Some(PhaseStartData::Boundary(Boundary::AtDeath("ellis".to_owned()))),
    };
    model.apply(&mut shell, WithdrawalsIntent::EditTask(draft));
    assert_eq!(phases(&screen(&shell)), before, "nothing is saved before the confirm");
    model.apply(&mut shell, WithdrawalsIntent::ConfirmTask);
    assert_eq!(model.problem(), None);
    assert!(model.task().is_none(), "the task closes");
    let saved = screen(&shell);
    assert_eq!(phases(&saved), before + 1);
    let named = match saved.current().map(|s| &s.drawdown) {
        Some(DrawdownData::Phased(list)) => list.iter().any(|p| p.name == "After Ellis"),
        _ => false,
    };
    assert!(named, "the new phase is in the policy by its name");
    assert!(shell.unsaved());
}

/// The conversion typed in the conversions task is added to the task's list by "Add this conversion", and the
/// confirm saves the list with it.
#[test]
fn a_conversion_added_in_the_conversions_task_is_saved_by_its_confirm() -> Got<()> {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = model.current().map_or(0, |s| s.conversions.len());
    model.apply(&mut shell, WithdrawalsIntent::OpenTask(WithdrawalsTaskKind::Conversions));
    let mut draft = model.task().ok_or("the task opens")?.draft.clone();
    draft.conversion =
        ConversionDraft { from: Some("ellis-dc".to_owned()), to: Some("ellis-cash".to_owned()), amount: Some(5000.0) };
    model.apply(&mut shell, WithdrawalsIntent::EditTask(draft));
    model.apply(&mut shell, WithdrawalsIntent::AddTaskConversion);
    assert_eq!(model.problem(), None);
    let task = model.task().ok_or("the task stays open")?;
    assert_eq!(task.draft.conversions.len(), before + 1, "the conversion joins the task's list");
    assert_eq!(task.draft.conversion, ConversionDraft::default(), "the form is cleared");
    assert_eq!(screen(&shell).current().map_or(0, |s| s.conversions.len()), before, "the plan is as it was");
    model.apply(&mut shell, WithdrawalsIntent::ConfirmTask);
    assert_eq!(model.problem(), None);
    assert_eq!(screen(&shell).current().map_or(0, |s| s.conversions.len()), before + 1, "the confirm saves it");
    assert!(drawn(&mut shell)?.years.iter().any(|y| y.converted > 0.0), "the run converts it");
    Ok(())
}
