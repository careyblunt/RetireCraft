//! The Home and debts screen: its view model run headless over a UK household built through ops (docs/07 §11.7 C11),
//! the typed results it reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).
//!
//! The hub (docs/ui-style-guide.md §2, #481) is net worth, the chart of what is owed on each debt at each year's end,
//! and its three tiles. A test of a removed inline form moved here to the task that now does its job, keeping its
//! assertions (rule 31); each says what it moved from.

use crate::accounts::{
    Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_household, uk_shell, window, window_over,
};
use crate::hub::{hub_parts_of, screen_parts};
use crate::uk::measured_window;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_money::Style;
use retirecraft_ops::Session;
use retirecraft_ops::facts::ADD_LIABILITY;
use retirecraft_store::Store;
use retirecraft_ui::format::{money, month_text};
use retirecraft_ui::screens::common::{warning_context, warning_text};
use retirecraft_ui::screens::data::{DebtKind, Growth, PropertyUse};
use retirecraft_ui::screens::debt_task::{DebtField, DebtTaskDraft};
use retirecraft_ui::screens::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item, RepaymentKind, Schedule};
use retirecraft_ui::screens::home_debts_tasks::PropertyField;
use retirecraft_ui::screens::home_debts_view::HomeDebtsScreen;
use retirecraft_ui::screens::value_task::{ValueEntry, ValueIntent};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, Source, View};
use retirecraft_ui::shell::{Shell, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The tiles' titles, which their buttons are named by, in reading order, each with the heading of its task.
const PROPERTY_TILE: &str = "Add or change a property";
const DEBT_TILE: &str = "Add or change a debt";
const VALUE_TILE: &str = "Record a value or balance";
const TILES: [(&str, &str); 3] = [
    (PROPERTY_TILE, "Home and debts: add or change a property"),
    (DEBT_TILE, "Home and debts: add or change a debt"),
    (VALUE_TILE, "Home and debts: record a value or balance"),
];
/// The start of the debts chart's heading.
const CHART: &str = "Owed on each debt at each year's end";
const OWN_TERMS: &str = "Each schedule follows its debt's own terms: overpayments that events make are not in it.";
const NOTHING_RECORDED: &str = "Nothing is recorded yet, so there is nothing to chart.";
const NONE_CHARTED: &str = "No debt's schedule could be worked out, so none is charted.";

fn screen(shell: &mut ShellModel) -> HomeDebtsModel {
    let mut model = HomeDebtsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The debt task's draft, while it is open.
fn debt_draft(model: &HomeDebtsModel) -> Got<DebtTaskDraft> {
    Ok(model.debt_task().map(|t| t.draft.clone()).ok_or("the debt task is open")?)
}

/// The debt task's refusal, while it has one.
fn debt_refusal(model: &HomeDebtsModel) -> Option<(DebtField, String)> {
    model.debt_task().and_then(|t| t.problem.clone())
}

/// Adds a property named "Home" worth `value` through the "Add or change a property" task.
fn add_home(model: &mut HomeDebtsModel, shell: &mut ShellModel, value: f64) -> Got<()> {
    model.apply(shell, HomeDebtsIntent::OpenPropertyTask);
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the property task opens")?;
    draft.name = "Home".to_owned();
    draft.value = Some(value);
    model.apply(shell, HomeDebtsIntent::EditPropertyTask(draft));
    model.apply(shell, HomeDebtsIntent::ConfirmPropertyTask);
    if let Some(task) = model.property_task() {
        return Err(format!("the property is not added: {:?}", task.problem).into());
    }
    model.refresh(shell);
    Ok(())
}

/// Adds a repayment mortgage named "Mortgage" owing `balance` at 4%, repaid in 20 years and secured on the household's
/// first property, through the "Add or change a debt" task; its id.
fn add_mortgage(model: &mut HomeDebtsModel, shell: &mut ShellModel, balance: f64) -> Got<String> {
    model.apply(shell, HomeDebtsIntent::OpenDebtTask);
    let mut draft = debt_draft(model)?;
    draft.name = "Mortgage".to_owned();
    draft.kind = Some(DebtKind::Mortgage);
    draft.balance = Some(balance);
    draft.rate = Some(0.04);
    draft.repayment = Some(RepaymentKind::Term);
    draft.ends = Some(Month { year: draft.as_of.year + 20, month: draft.as_of.month });
    // A new debt is secured on nothing until it is chosen: the task makes nothing up (#478).
    draft.secured_on = model.properties().first().map(|p| p.id.clone());
    model.apply(shell, HomeDebtsIntent::EditDebtTask(draft));
    model.apply(shell, HomeDebtsIntent::ConfirmDebtTask);
    if model.debt_task().is_some() {
        return Err(format!("the debt is not added: {:?}", debt_refusal(model)).into());
    }
    model.refresh(shell);
    Ok(model.debts().iter().find(|d| d.name == "Mortgage").map(|d| d.id.clone()).ok_or("the mortgage")?)
}

#[test]
fn net_worth_is_accounts_plus_property_minus_debts() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.net_worth();
    assert!(before.accounts > 0.0 && before.property > 0.0 && before.debts == 0.0, "{before:?}");
    add_home(&mut model, &mut shell, 300_000.0).expect("the property is added");
    add_mortgage(&mut model, &mut shell, 120_000.0).expect("the debt is added");
    let worth = model.net_worth();
    assert!(worth.property > before.property && worth.debts > 0.0, "{worth:?}");
    assert!((worth.net - (worth.accounts + worth.property - worth.debts)).abs() < 1e-6, "{worth:?}");
    assert!(
        worth.net > before.net && worth.net < before.net + (worth.property - before.property),
        "the debt is taken off: {worth:?}"
    );
}

/// Moved from the inline add form to the debt task (#481). The inline form secured a new debt on the first property
/// unasked; the task makes nothing up (#478), so the property is chosen, and the test checks it is saved.
#[test]
fn a_new_mortgage_secured_on_the_home_has_a_schedule_that_clears_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_home(&mut model, &mut shell, 300_000.0).expect("the property is added");
    let id = add_mortgage(&mut model, &mut shell, 120_000.0).expect("the debt is added");
    let debt = model.debts().iter().find(|d| d.id == id).cloned().expect("the new debt");
    assert_eq!(debt.secured_on.as_deref(), model.properties().first().map(|p| p.id.as_str()), "on the home");
    let Some(Schedule::Ready(schedule)) = model.schedule(&debt.id) else {
        panic!("debt_schedule reads as DebtSchedule: {:?}", model.schedule(&debt.id))
    };
    assert!(schedule.cleared.is_some(), "a repayment mortgage is cleared within the plan");
    let years = model.schedule_years(&debt.id);
    assert!(years.len() > 1);
    assert!(years.windows(2).all(|w| w[1].balance <= w[0].balance), "the balance falls year by year");
    assert!(years.last().is_some_and(|y| y.balance < years[0].balance));
    let paid: f64 = years.iter().map(|y| y.payments).sum();
    assert!(paid > schedule.opening, "with interest, more is paid than was owed");
}

/// Moved from the inline record form to "Record a value or balance" (#481): the new month is in the property's recorded
/// values, the series its task charts, as it was in the hub's chart of every property.
#[test]
fn recording_a_value_changes_the_value_series() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_home(&mut model, &mut shell, 300_000.0).expect("the property is added");
    let id = model.properties().iter().find(|p| p.name == "Home").map(|p| p.id.clone()).expect("the home");
    let item = Item::Property(id);
    let months = |model: &HomeDebtsModel| -> Vec<Month> {
        model.value_recorded(&item).unwrap_or_default().iter().map(|r| r.as_of).collect()
    };
    let before = months(&model);
    let as_of = model.reading().map(|r| r.household.as_of).expect("read");
    let later = Month { year: as_of.year + 1, month: as_of.month };
    model.apply(&mut shell, ValueIntent::Open.into());
    model.apply(&mut shell, ValueIntent::Choose(item.clone()).into());
    model.apply(&mut shell, ValueIntent::Edit(ValueEntry { as_of: Some(later), amount: Some(310_000.0) }).into());
    model.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(model.problem().is_none(), "{:?}", model.problem());
    assert!(model.value_task().is_none(), "{:?}", model.value_task().map(|t| &t.problems));
    model.refresh(&mut shell);
    let after = months(&model);
    assert!(after.contains(&later) && !before.contains(&later), "the new month is in the series");
    assert!(model.net_worth().property > 300_000.0, "net worth takes the latest value");
}

/// Moved from the inline add form to the debt task (#481).
#[test]
fn a_debt_paid_monthly_without_its_payment_is_not_added_and_the_screen_says_and_announces_why() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let mut draft = debt_draft(&model)?;
    draft.name = "Car loan".to_owned();
    draft.kind = Some(DebtKind::Loan);
    draft.owners = vec![(model.reading().and_then(|r| r.household.people.first()).ok_or("a person")?.id.clone(), 1.0)];
    draft.balance = Some(9_000.0);
    draft.rate = Some(0.06);
    draft.repayment = Some(RepaymentKind::Payment);
    draft.monthly = None;
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(draft));
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    let problem = debt_refusal(&model);
    assert!(matches!(problem, Some((DebtField::Monthly, _))), "the screen says why, beside the payment: {problem:?}");
    let said = model.take_said();
    assert!(problem.is_some_and(|(_, p)| said.contains(&p)), "and announces it: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.debt_task().is_some(), "the form stays open");
    Ok(())
}

/// Moved from the inline details' Remove to the debt task's (#481).
#[test]
fn removing_a_debt_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 50_000.0).expect("the debt is added");
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some(id.clone())));
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::AskRemove(Item::Debt(id)));
    assert!(model.removal().is_some(), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.refresh(&mut shell);
    assert_eq!(model.debts().len(), 1);
    model.apply(&mut shell, HomeDebtsIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.debts().is_empty(), "the confirm removes it");
    assert!(model.net_worth().debts == 0.0);
}

#[test]
fn in_the_what_if_mode_a_new_debt_is_held_and_not_saved() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 80_000.0).expect("the debt is added");
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    assert!(model.net_worth().debts > 0.0, "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&mut shell);
    assert!(model.debts().is_empty() && !shell.unsaved(), "leaving the mode drops it");
}

/// Moved from the inline add form (#481): the task's heading takes the focus as its tile opens it, and Escape gives it
/// back to the tile, though every pass measures first. The property and debt tasks' own tests cover their tiles; this
/// is "Record a value or balance".
#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = HomeDebtsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    let (tile, heading) = TILES[2];
    add_form_takes_the_focus(&mut window, tile, heading);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with(tile), "back on {tile}: {}", focused_name(&window));
    Ok(())
}

/// Moved from the inline add forms (#481): by keyboard, each tile opens its task with the focus on the task's heading,
/// the runtime finds nothing wrong, and Cancel gives the focus back to that tile, not another.
#[test]
fn the_home_and_debts_screen_is_reached_by_keyboard_and_the_runtime_finds_nothing_wrong() {
    let (_dir, mut window, shell) = window(View::HomeAndDebts).expect("the window opens");
    assert_eq!(shell.borrow().model.household(), Some(UK));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    for (tile, heading) in TILES {
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_some(), "Enter opens the task of {tile}");
        assert_eq!(focused_name(&window), heading, "{tile} puts the focus on its heading");
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_none(), "Cancel closes the task of {tile}");
        assert!(focused_name(&window).starts_with(tile), "the focus goes back to {tile}: {}", focused_name(&window));
    }
}

/// The interest debt `id`'s schedule charges in all.
fn interest(model: &HomeDebtsModel, id: &str) -> f64 {
    model.schedule_years(id).iter().map(|y| y.interest).sum()
}

/// Opens the debt task on debt `id`.
fn choose_debt(model: &mut HomeDebtsModel, shell: &mut ShellModel, id: &str) {
    model.apply(shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(shell, HomeDebtsIntent::ChooseDebt(Some(id.to_owned())));
}

/// Saves the debt task's draft, `edit` made to it; the task's refusal, if it refused.
fn save_debt(
    model: &mut HomeDebtsModel,
    shell: &mut ShellModel,
    edit: impl FnOnce(&mut DebtTaskDraft),
) -> Got<Option<(DebtField, String)>> {
    let mut draft = debt_draft(model)?;
    edit(&mut draft);
    model.apply(shell, HomeDebtsIntent::EditDebtTask(draft));
    model.apply(shell, HomeDebtsIntent::ConfirmDebtTask);
    let refused = debt_refusal(model);
    model.refresh(shell);
    Ok(refused)
}

/// Adds a later rate to debt `id` through its task, `years` after the household's month.
fn add_step(model: &mut HomeDebtsModel, shell: &mut ShellModel, id: &str, years: i32, rate: f64) -> Got<Month> {
    let as_of = model.reading().map(|r| r.household.as_of).ok_or("the household is read")?;
    let from = Month { year: as_of.year + years, month: as_of.month };
    choose_debt(model, shell, id);
    model.apply(shell, HomeDebtsIntent::AddDebtStep);
    let refused = save_debt(model, shell, |d| {
        if let Some(step) = d.steps.last_mut() {
            step.from = Some(from);
            step.rate = Some(rate);
        }
    })?;
    if let Some((_, why)) = refused {
        return Err(why.into());
    }
    Ok(from)
}

/// The debt `id` as the household holds it.
fn debt(model: &mut HomeDebtsModel, shell: &mut ShellModel, id: &str) -> Got<retirecraft_ui::screens::data::DebtItem> {
    model.refresh(shell);
    Ok(model.debts().iter().find(|d| d.id == id).cloned().ok_or("the debt")?)
}

/// Moved from the inline details to the property task (#481).
#[test]
fn a_property_changed_to_shares_fixed_growth_and_a_cost_basis_keeps_them() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let home = model.properties().first().cloned().ok_or("the sample's home")?;
    let shares = model.shares(0.6);
    assert!(shares.len() == 2 && shares[0].1 > shares[1].1, "{shares:?}");
    assert!(model.shares(1.0).len() == 1 && model.shares(0.0).len() == 1, "all or none is one owner in full");
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some(home.id.clone())));
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.owners = shares.clone();
    draft.growth = Growth::Fixed(0.03);
    draft.cost_basis = Some(150_000.0);
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    assert!(model.property_task().is_none(), "{:?}", model.property_task().map(|t| &t.problem));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let stored = model.properties().iter().find(|p| p.id == home.id).cloned().ok_or("still there")?;
    assert_eq!(stored.owners, shares);
    assert_eq!(stored.growth, Growth::Fixed(0.03));
    assert_eq!(stored.cost_basis, Some(150_000.0));
    Ok(())
}

/// Moved from the inline add form to the property task (#481).
#[test]
fn a_new_property_keeps_the_growth_and_cost_basis_its_form_was_given() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the property task opens")?;
    draft.name = "Cottage".to_owned();
    draft.usage = PropertyUse::Other;
    draft.growth = Growth::None;
    draft.cost_basis = Some(90_000.0);
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    assert!(model.property_task().is_none(), "{:?}", model.property_task().map(|t| &t.problem));
    model.refresh(&mut shell);
    let added = model.properties().iter().find(|p| p.name == "Cottage").cloned().ok_or("the new property")?;
    assert_eq!(added.growth, Growth::None);
    assert_eq!(added.cost_basis, Some(90_000.0));
    Ok(())
}

/// Moved from the inline rate steps to the debt task (#481): the rate field emptied leaves the debt with no rate, and a
/// rate typed again sets one.
#[test]
fn a_debt_with_no_rate_is_given_one_and_then_charges_interest() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    choose_debt(&mut model, &mut shell, &id);
    assert_eq!(save_debt(&mut model, &mut shell, |d| d.rate = None)?, None, "saved");
    let stored = debt(&mut model, &mut shell, &id)?;
    assert!(stored.rate.is_empty());
    assert!(interest(&model, &id) == 0.0, "no rate, no interest");
    choose_debt(&mut model, &mut shell, &id);
    assert_eq!(save_debt(&mut model, &mut shell, |d| d.rate = Some(0.05))?, None, "saved");
    let stored = debt(&mut model, &mut shell, &id)?;
    assert_eq!(stored.rate.len(), 1);
    assert!(interest(&model, &id) > 0.0, "the rate set charges interest");
    Ok(())
}

/// Moved from the inline rate steps to the debt task's later rates (#481).
#[test]
fn a_later_higher_rate_raises_the_interest_and_a_second_step_on_its_month_is_refused() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    let before = interest(&model, &id);
    let from = add_step(&mut model, &mut shell, &id, 3, 0.08)?;
    assert_eq!(debt(&mut model, &mut shell, &id)?.rate.len(), 2);
    assert!(interest(&model, &id) > before, "a higher later rate charges more");

    let generation = shell.generation();
    choose_debt(&mut model, &mut shell, &id);
    model.apply(&mut shell, HomeDebtsIntent::AddDebtStep);
    model.take_said();
    let mut draft = debt_draft(&model)?;
    if let Some(step) = draft.steps.last_mut() {
        step.from = Some(from);
        step.rate = Some(0.02);
    }
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    let problem = debt_refusal(&model).map(|(_, why)| why);
    assert!(problem.is_some(), "the screen says why");
    assert!(problem.is_some_and(|p| model.take_said().contains(&p)), "and announces it");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    Ok(())
}

/// Moved from the inline rate steps to the debt task's later rates (#481).
#[test]
fn changing_a_later_rate_step_changes_that_step_alone() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    add_step(&mut model, &mut shell, &id, 3, 0.08)?;
    let stored = debt(&mut model, &mut shell, &id)?;
    let before = interest(&model, &id);
    let (first, later) = (stored.rate[0].clone(), stored.rate[1].clone());
    choose_debt(&mut model, &mut shell, &id);
    let refused = save_debt(&mut model, &mut shell, |d| {
        if let Some(step) = d.steps.first_mut() {
            step.rate = Some(0.02);
        }
    })?;
    assert_eq!(refused, None, "saved");
    let lower = retirecraft_ui::screens::data::RateStep { annual_rate: 0.02, ..later };
    assert_eq!(debt(&mut model, &mut shell, &id)?.rate, vec![first, lower]);
    assert!(interest(&model, &id) < before, "a lower later rate charges less");
    Ok(())
}

/// Was `removing_a_rate_step_asks_first_and_only_the_confirm_removes_it`, moved to the debt task (#481). The task asks no
/// question: removing a later rate takes it off the draft, and only the confirm takes it off the debt. The inline
/// question's naming of the rate that runs on in its place (4%) has no task counterpart, by the Orchestrator's ruling;
/// the fold says each later rate applies in place of the one before.
#[test]
fn removing_a_later_rate_takes_it_off_the_draft_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    add_step(&mut model, &mut shell, &id, 3, 0.08)?;
    let stored = debt(&mut model, &mut shell, &id)?;
    let with_step = interest(&model, &id);
    let later = stored.rate[1].clone();
    let generation = shell.generation();
    choose_debt(&mut model, &mut shell, &id);
    let key = debt_draft(&model)?.steps.first().map(|s| s.key).ok_or("the later rate")?;
    model.apply(&mut shell, HomeDebtsIntent::RemoveDebtStep(key));
    assert!(debt_draft(&model)?.steps.is_empty(), "it is off the draft");
    assert_eq!(shell.generation(), generation, "asking changed nothing");
    model.apply(&mut shell, HomeDebtsIntent::CloseDebtTask);
    assert!(model.debt_task().is_none() && model.removal().is_none());
    assert_eq!(debt(&mut model, &mut shell, &id)?.rate.len(), 2, "keeping it keeps it");

    choose_debt(&mut model, &mut shell, &id);
    let key = debt_draft(&model)?.steps.first().map(|s| s.key).ok_or("the later rate")?;
    model.apply(&mut shell, HomeDebtsIntent::RemoveDebtStep(key));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none(), "{:?}", debt_refusal(&model));
    let stored = debt(&mut model, &mut shell, &id)?;
    assert!(!stored.rate.contains(&later) && stored.rate.len() == 1, "the confirm removes it: {:?}", stored.rate);
    assert_eq!(model.debts().len(), 1, "and not the debt");
    assert!(interest(&model, &id) < with_step, "without the higher step, less interest");
    Ok(())
}

/// Was `a_rate_steps_remove_button_is_reached_by_keyboard_and_escape_from_its_question_gives_it_the_focus_back`, moved
/// to the debt task (#481). The task asks no question before a later rate is taken off the draft, so there is no Escape
/// to give the focus back from: the remove button is gone, and the focus goes to "Add a later rate".
#[test]
fn a_later_rate_s_remove_button_is_reached_by_keyboard_and_removing_it_gives_the_focus_to_add_a_later_rate() -> Got<()>
{
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let household = crate::accounts::uk_household()?;
    let person = household["people"][0]["id"].clone();
    let as_of = household["as_of"].clone();
    let year = as_of["year"].as_i64().ok_or("a year")?;
    let debt = json!({
        "household": UK,
        "liability": {
            "id": "loan", "name": "Car loan", "kind": "Loan", "owners": [[person, 1.0]],
            "observations": [{ "as_of": as_of, "balance": 20000.0 }],
            "rate": [
                { "from": as_of, "annual_rate": 0.05 },
                { "from": { "year": year + 2, "month": 1 }, "annual_rate": 0.07 },
                { "from": { "year": year + 3, "month": 1 }, "annual_rate": 0.08 },
            ],
            "repayment": { "Term": { "ends": { "year": year + 5, "month": 1 } } },
            "secured_on": null,
        },
    });
    let added = shell.borrow_mut().model.command(ADD_LIABILITY, debt);
    assert!(added.is_ok(), "{added:?}");
    window.idle(3);
    let reached = tab_to(&mut window, DEBT_TILE);
    assert!(focused_name(&window).starts_with(DEBT_TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let found = window.by_label("Car loan").ok_or("the debt is offered")?;
    window.click(&found).idle(4);
    assert!(window.by_label("Add a later rate").is_some(), "the debt's later rates are shown");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let reached = tab_to(&mut window, "Remove later rate 1");
    assert!(focused_name(&window).starts_with("Remove later rate 1"), "Tab reaches the rate's remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    // The rate after it is now the first later rate, whose fields would be next in the Tab order: the focus goes past
    // them, to the button that adds one.
    assert!(window.by_label("Remove later rate 2").is_none(), "Enter takes one off the draft");
    assert!(window.by_label("Keep it").is_none(), "with no question");
    assert!(focused_name(&window).starts_with("Add a later rate"), "after removing: {}", focused_name(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// Was `removing_the_first_rate_step_lets_the_next_apply_from_the_start`, moved to the debt task (#481): the first rate is
/// the task's "Yearly interest rate", so the later rate's 8% is typed there and the later rate taken off. The inline
/// question's naming of the rate that applies from the start (8%) has no task counterpart, by the Orchestrator's ruling.
#[test]
fn removing_the_first_rate_step_lets_the_next_apply_from_the_start() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    add_step(&mut model, &mut shell, &id, 3, 0.08)?;
    let stored = debt(&mut model, &mut shell, &id)?;
    let with_both = interest(&model, &id);
    let first = stored.rate.iter().min_by_key(|s| s.from).cloned().ok_or("a first step")?;
    choose_debt(&mut model, &mut shell, &id);
    let refused = save_debt(&mut model, &mut shell, |d| {
        d.rate = d.steps.first().and_then(|s| s.rate);
        d.steps.clear();
    })?;
    assert_eq!(refused, None, "saved");
    let stored = debt(&mut model, &mut shell, &id)?;
    assert!(stored.rate.len() == 1 && !stored.rate.contains(&first), "{:?}", stored.rate);
    let left = interest(&model, &id);
    assert!(left > 0.0, "the debt still charges interest");
    assert!(left > with_both, "the higher rate now applies from the start, so more is charged");
    Ok(())
}

/// Was `a_rate_step_moved_onto_a_taken_month_is_refused_and_its_fields_show_the_step_in_force`, moved to the debt task
/// (#481). A task keeps what was typed and says the refusal beside the field (docs/ui-style-guide.md §4), so the fields
/// showing the step in force again is replaced, by the Orchestrator's ruling, by the refusal beside that later rate's
/// month and the month typed kept.
#[test]
fn a_later_rate_moved_onto_a_taken_month_is_refused_beside_it_and_the_month_typed_is_kept() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let id = add_mortgage(&mut model, &mut shell, 100_000.0)?;
    let taken = add_step(&mut model, &mut shell, &id, 1, 0.07)?;
    add_step(&mut model, &mut shell, &id, 3, 0.09)?;
    let generation = shell.generation();
    choose_debt(&mut model, &mut shell, &id);
    let mut draft = debt_draft(&model)?;
    let last = draft.steps.iter_mut().max_by_key(|s| s.from).ok_or("a last step")?;
    last.from = Some(taken);
    let key = last.key;
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    let refused = debt_refusal(&model);
    assert!(matches!(refused, Some((DebtField::StepFrom(k), _)) if k == key), "said beside its month: {refused:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    let kept = debt_draft(&model)?.steps.iter().find(|s| s.key == key).and_then(|s| s.from);
    assert_eq!(kept, Some(taken), "the month typed is kept");
    Ok(())
}

/// Moved from the inline details to the property task (#481).
#[test]
fn a_lowest_yearly_growth_above_the_highest_is_refused_before_it_is_sent() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let home = model.properties().first().cloned().ok_or("the sample's home")?;
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some(home.id)));
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.growth = Growth::Inflation { floor: Some(0.05), cap: Some(0.02) };
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    let problem = model.property_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((PropertyField::Growth, _))), "the screen says why: {problem:?}");
    assert_eq!(shell.generation(), generation, "nothing was sent");
    Ok(())
}

#[test]
fn the_net_worth_table_shows_its_heading_and_amounts_in_full() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    let screen = screen(&mut model);
    let worth = screen.net_worth();
    let amounts: Vec<String> = [worth.accounts, worth.property, -worth.debts, worth.net]
        .iter()
        .map(|v| money(screen.currency(), *v, Style::NoMinor))
        .collect();
    model.apply(Intent::Show(View::HomeAndDebts));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    // As wide as the screenshots' window, and tall enough that the table is painted.
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 6000.0)).idle(4);
    let heading = "Latest recorded amount, in the money of the month recorded";
    for text in std::iter::once(heading).chain(amounts.iter().map(String::as_str)) {
        let painted: Vec<_> = window.texts().iter().filter(|t| t.text == text).collect();
        assert!(!painted.is_empty(), "{text} is painted");
        for t in painted {
            assert!(!t.elided && t.clip.contains_rect(t.rect), "{text} is painted in full: {t:?}");
        }
    }
    Ok(())
}

// ---- the hub (docs/ui-style-guide.md §2, §7, #481) ----

/// A loan as the CLI adds it, owed by the sample's first person, from the household's month: 20,000 at 5%, repaid by
/// `ends`.
pub fn loan(shell: &mut ShellModel, id: &str, name: &str, ends: Month) -> Got<()> {
    liability(shell, (id, name), true, json!({ "Term": { "ends": ends } }))
}

/// A loan of 20,000 at 5%, repaid as `repayment`, with its balance recorded at the household's month or, without
/// `recorded`, none, so it has no schedule.
fn liability(
    shell: &mut ShellModel,
    (id, name): (&str, &str),
    recorded: bool,
    repayment: serde_json::Value,
) -> Got<()> {
    let model = screen(shell);
    let reading = model.reading().ok_or("the household is read")?;
    let person = reading.household.people.first().map(|p| p.id.clone()).ok_or("a person")?;
    let as_of = reading.household.as_of;
    let debt = json!({
        "household": UK,
        "liability": {
            "id": id, "name": name, "kind": "Loan", "owners": [[person, 1.0]],
            "observations": if recorded { json!([{ "as_of": as_of, "balance": 20000.0 }]) } else { json!([]) },
            "rate": [{ "from": as_of, "annual_rate": 0.05 }],
            "repayment": repayment,
            "secured_on": null,
        },
    });
    shell.command(ADD_LIABILITY, debt)?;
    Ok(())
}

/// The household's month, a number of years on.
pub fn years_on(shell: &mut ShellModel, years: i32) -> Got<Month> {
    let as_of = screen(shell).reading().map(|r| r.household.as_of).ok_or("read")?;
    Ok(Month { year: as_of.year + years, month: as_of.month })
}

/// The UK household with a loan cleared in five years, shown on Home and debts.
fn with_loan() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut shell) = uk_shell()?;
    let ends = years_on(&mut shell, 5)?;
    loan(&mut shell, "loan", "Car loan", ends)?;
    let (window, shell) = window_over(shell, View::HomeAndDebts);
    Ok((dir, window, shell))
}

/// The hub's output and tiles, as the tree has them: the debts chart's panel, then each tile's.
fn hub(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, CHART, &[PROPERTY_TILE, DEBT_TILE, VALUE_TILE])
}

/// Opens "About this chart" by keyboard, which scrolls it into view.
fn open_fold(window: &mut Fixture) {
    let reached = tab_to(window, "About this chart");
    assert!(focused_name(window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

#[test]
fn the_hub_holds_net_worth_and_the_debts_chart_then_its_three_tiles_and_nothing_else() -> Got<()> {
    let (_dir, window, _shell) = with_loan()?;
    let (chart, tiles) = hub(&window)?;
    assert!(tiles.iter().all(|(_, tile)| tile.top() >= chart.bottom()), "the tiles are under the chart");
    let parts = screen_parts(&window, "Home and debts")?;
    let label = Some(Role::Node(AccessRole::Label));
    let group = Some(Role::Node(AccessRole::Group));
    // The pair's tabs and the screen's own heading, which every screen of the pair has, then its notices, which are
    // text alone, then net worth, the chart and the three tiles.
    let frame = |(role, name): &&(Option<Role>, String)| {
        (*role == Some(Role::Node(AccessRole::TabList)) && name == "Assets and debts views")
            || (*role == Some(Role::Node(AccessRole::Heading)) && name == "Home and debts")
    };
    let mut rest = parts.iter().skip_while(frame);
    let after_notices: Vec<&(Option<Role>, String)> = rest.by_ref().skip_while(|(role, _)| *role == label).collect();
    let shown: Vec<String> = after_notices.iter().map(|(role, name)| format!("{role:?} {name}")).collect();
    assert_eq!(after_notices.len(), 5, "net worth, the chart and three tiles, and nothing else: {shown:?}");
    assert!(after_notices.iter().all(|(role, _)| *role == group), "each a group: {shown:?}");
    let names: Vec<&str> = after_notices.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names.first(), Some(&"Net worth"), "net worth comes first: {shown:?}");
    assert!(names.get(1).is_some_and(|n| n.starts_with(CHART)), "then the chart: {shown:?}");
    assert_eq!(names.get(2..), Some(&[PROPERTY_TILE, DEBT_TILE, VALUE_TILE][..]), "then the tiles in order: {shown:?}");
    Ok(())
}

/// The lead's ruling: at the reference window size, 1920×1080 points at normal scaling, the tiles are seen without
/// scrolling (ui-style-guide §2).
#[test]
fn the_tiles_are_in_view_without_scrolling_at_1920_by_1080() -> Got<()> {
    let (_dir, mut window, _shell) = with_loan()?;
    tiles_in_view(&mut window, "a loan")?;
    // With what the fold warns of counted outside it: a debt with no schedule and one whose payment never clears it.
    let (_dir, mut shell) = uk_shell()?;
    let ends = years_on(&mut shell, 5)?;
    loan(&mut shell, "loan", "Car loan", ends)?;
    liability(&mut shell, ("unrecorded", "Family loan"), false, json!({ "Term": { "ends": ends } }))?;
    liability(&mut shell, ("short", "Store card"), true, json!({ "Payment": { "monthly": 10.0 } }))?;
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    assert!(shown(&window).iter().any(|t| t.contains("warnings: see About this chart.")), "{:?}", shown(&window));
    tiles_in_view(&mut window, "warnings counted")?;

    // In the what-if mode, its notice over the output: the loan is its one held edit (#498 re-review).
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let ends = years_on(&mut shell, 5)?;
    loan(&mut shell, "loan", "Car loan", ends)?;
    assert_eq!(shell.what_if_edits().len(), 1, "one held edit");
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    assert!(shown(&window).iter().any(|t| t.starts_with("What-if:")), "the notice shows: {:?}", shown(&window));
    tiles_in_view(&mut window, "the what-if notice")?;
    // And with the headline's longest mix under it, as the hub opens: a debt with no schedule and one never cleared,
    // warnings counted. (Warnings that change while the hub is shown open "About this chart" on its own, rule 15,
    // which may push the tiles down: what the fold opened says is then in view.)
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    loan(&mut shell, "loan", "Car loan", ends)?;
    liability(&mut shell, ("unrecorded", "Family loan"), false, json!({ "Term": { "ends": ends } }))?;
    liability(&mut shell, ("short", "Store card"), true, json!({ "Payment": { "monthly": 10.0 } }))?;
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t.contains("warnings: see About this chart.")), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("What-if:")), "the notice shows: {texts:?}");
    tiles_in_view(&mut window, "the what-if notice and warnings counted")?;

    // With a warning the last confirm carried, said over the output once its task has closed: the pack's figures can't
    // be read, so the removal of one of two loans warns. Read again, then a loan added elsewhere is charted under it.
    let (dir, mut shell) = uk_shell()?;
    loan(&mut shell, "van", "Van loan", ends)?;
    let figures = dir.path().join("figures");
    std::fs::write(&figures, "not a folder")?;
    let (mut window, shell) = window_over(shell, View::HomeAndDebts);
    let reached = tab_to(&mut window, DEBT_TILE);
    assert!(focused_name(&window).starts_with(DEBT_TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    for label in ["Van loan", "Remove the debt…", "Remove"] {
        let found = window.by_label(label).ok_or_else(|| format!("{label} is on the screen"))?;
        window.click(&found).idle(4);
    }
    assert!(hub(&window).is_ok(), "the removal closes the task");
    std::fs::remove_file(&figures)?;
    loan(&mut shell.borrow_mut().model, "loan", "Car loan", ends)?;
    window.idle(4);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t.contains("figures could not be used")), "the warning shows: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Every debt is cleared by")), "and the loan is charted: {texts:?}");
    tiles_in_view(&mut window, "a warning left by the confirm")
}

/// Asserts that, at 1920×1080, the hub's three tiles end inside the screen's region, above the status bar.
fn tiles_in_view(window: &mut Fixture, case: &str) -> Got<()> {
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (_, tiles) = hub(window)?;
    assert_eq!(tiles.len(), 3, "the three tiles are drawn: {tiles:?}");
    // In view means inside the screen's own region, above the status bar, not merely inside the window.
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Home and debts"))
        .and_then(|k| tree.bounds_of(k))
        .ok_or("the screen's region")?;
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert!(
        tiles.iter().all(|(_, tile)| tile.bottom() <= region.bottom()),
        "with {case}, each ends in view: {tiles:?} {region:?}"
    );
    Ok(())
}

#[test]
fn each_tile_opens_its_own_task_in_the_hub_s_place_and_back_gives_the_focus_to_it() -> Got<()> {
    let (_dir, mut window, _shell) = with_loan()?;
    for (tile, heading) in TILES {
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert_eq!(focused_name(&window), heading, "{tile} opens its own task");
        assert!(hub(&window).is_err(), "the task takes the hub's place");
        let reached = tab_to(&mut window, "Back to Home and debts");
        assert!(focused_name(&window).starts_with("Back to Home and debts"), "Tab reaches Back: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(focused_name(&window).starts_with(tile), "Back gives the focus to {tile}: {}", focused_name(&window));
    }
    Ok(())
}

#[test]
fn the_keyboard_goes_from_the_output_to_each_tile_in_reading_order() -> Got<()> {
    let (_dir, mut window, _shell) = with_loan()?;
    // At the reference size nothing scrolls, so each part keeps its place as the focus moves.
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (chart, tiles) = hub(&window)?;
    let (worth, _) = hub_parts_of(&window, "Net worth", &[])?;
    // Where each Tab lands on the screen, from the top bar round to the first control's second visit.
    let mut landed: Vec<(String, Rect)> = Vec::new();
    for _ in 0..80 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let tree = window.tree();
        let key = tree.focused_key();
        let (Some(name), Some(rect)) = (tree.name_of(key), tree.bounds_of(key)) else { continue };
        if landed.iter().any(|(n, _)| n == name) {
            break;
        }
        landed.push((name.to_owned(), rect));
    }
    let in_output = |rect: &Rect| worth.contains_rect(*rect) || chart.contains_rect(*rect);
    let on_chart: Vec<usize> =
        landed.iter().enumerate().filter(|(_, (_, rect))| in_output(rect)).map(|(at, _)| at).collect();
    assert_eq!(tiles.len(), 3, "three tiles are drawn: {tiles:?}");
    let names: Vec<&str> = landed.iter().map(|(n, _)| n.as_str()).collect();
    let (Some(first), Some(last)) = (on_chart.first(), on_chart.last()) else {
        return Err(format!("Tab reaches the chart: {names:?}").into());
    };
    let tile_at = |title: &str| landed.iter().position(|(name, _)| name.starts_with(title));
    let at: Vec<usize> = [PROPERTY_TILE, DEBT_TILE, VALUE_TILE]
        .iter()
        .map(|t| tile_at(t).ok_or_else(|| format!("Tab reaches {t}: {names:?}")))
        .collect::<Result<_, _>>()?;
    let reached: Vec<&str> = on_chart.iter().filter_map(|at| names.get(*at).copied()).collect();
    assert!(reached.first().is_some_and(|n| n.starts_with("Net worth")), "net worth comes first: {reached:?}");
    assert!(reached.iter().any(|n| n.starts_with("About this chart")), "the fold is in the chart: {reached:?}");
    assert!(*last < at[0] && at[0] < at[1] && at[1] < at[2], "the chart, then the tiles in reading order: {names:?}");
    // Nothing else is reached between them.
    let between: Vec<&str> = (*first..=at[2])
        .filter(|i| !on_chart.contains(i) && !at.contains(i))
        .filter_map(|i| names.get(i).copied())
        .collect();
    assert_eq!(between, Vec::<&str>::new(), "{names:?}");
    Ok(())
}

/// "About this chart" holds when each debt is cleared, closed at first; the headline outside it says when every debt
/// is.
#[test]
fn about_this_chart_says_when_each_debt_is_cleared_and_the_headline_when_all_are() -> Got<()> {
    let (_dir, mut window, shell) = with_loan()?;
    let cleared = {
        let model = screen(&mut shell.borrow_mut().model);
        match model.debts().first().and_then(|d| model.schedule(&d.id)) {
            Some(Schedule::Ready(schedule)) => schedule.cleared.ok_or("the loan is cleared")?,
            other => return Err(format!("the loan's schedule: {other:?}").into()),
        }
    };
    let headline = format!("Every debt is cleared by {}.", month_text(cleared));
    let note = format!("Car loan is cleared in {}.", month_text(cleared));
    let texts = shown(&window);
    assert!(texts.contains(&headline), "the headline is outside the fold: {texts:?}");
    assert!(!texts.contains(&note), "the fold starts closed: {texts:?}");
    open_fold(&mut window);
    let texts = shown(&window);
    assert!(texts.contains(&note), "open, it says when the loan is cleared: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Each bar piles")), "and how to read the chart: {texts:?}");
    assert!(texts.iter().any(|t| t == OWN_TERMS), "and that the schedule leaves out overpayments: {texts:?}");
    Ok(())
}

/// The headline holds with no debt, and with a debt not cleared within the plan, which the fold names.
#[test]
fn the_headline_says_nothing_is_owed_with_no_debt_and_counts_a_debt_not_cleared_within_the_plan() -> Got<()> {
    let (_dir, window, _shell) = window(View::HomeAndDebts)?;
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t == "No debt is recorded, so nothing is owed."), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Nothing is recorded yet, so there is nothing to chart."), "{texts:?}");

    let (_dir, mut shell) = uk_shell()?;
    let soon = years_on(&mut shell, 2)?;
    loan(&mut shell, "soon", "Short loan", soon)?;
    loan(&mut shell, "loan", "Car loan", Month { year: 2200, month: 1 })?;
    let owed = screen(&mut shell).owed_by_year();
    assert_eq!((owed.uncleared, owed.all_cleared), (1, None), "not every debt is cleared, though one is: {owed:?}");
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t == "1 debt is not cleared within the plan."), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Every debt")), "{texts:?}");
    open_fold(&mut window);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t == "Car loan is not cleared within the plan."), "{texts:?}");
    Ok(())
}

/// Two debts on the chart, each its own series named as the debt task names it, "(2)" telling two of one name apart,
/// and what each owes is none once it is cleared.
#[test]
fn the_chart_piles_each_debt_named_as_its_task_names_it_and_none_once_cleared() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let soon = years_on(&mut shell, 2)?;
    let later = years_on(&mut shell, 8)?;
    loan(&mut shell, "a", "Car loan", soon)?;
    loan(&mut shell, "b", "Car loan", later)?;
    let model = screen(&mut shell);
    let owed = model.owed_by_year();
    let names: Vec<&str> = owed.series.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Car loan (1)", "Car loan (2)"], "{owed:?}");
    assert!(owed.years.windows(2).all(|w| w[0] < w[1]), "the years in order: {:?}", owed.years);
    let last = |at: usize| owed.series.get(at).and_then(|(_, v)| v.last().copied());
    assert_eq!(last(0), Some(0.0), "the first is cleared before the chart ends: {owed:?}");
    assert!(owed.series.iter().all(|(_, v)| v.len() == owed.years.len()), "a value for each year");
    let cleared = |id: &str| match model.schedule(id) {
        Some(Schedule::Ready(schedule)) => schedule.cleared,
        _ => None,
    };
    assert!(cleared("a") < cleared("b"), "the second is cleared later");
    assert_eq!(owed.all_cleared, cleared("b"), "every debt is cleared when the last is: {owed:?}");
    assert_eq!(owed.notes.len(), 2, "a line for each: {:?}", owed.notes);
    Ok(())
}

/// A debt with no schedule is left off the chart: the headline is for the debts on it, and counts what the fold warns
/// of on its line; the fold names the debt left off and why (rule 15, #481 review).
#[test]
fn a_debt_with_no_schedule_is_counted_beside_the_headline_named_in_the_fold_and_the_headline_is_for_the_chart()
-> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let ends = years_on(&mut shell, 5)?;
    loan(&mut shell, "loan", "Car loan", ends)?;
    liability(&mut shell, ("unrecorded", "Family loan"), false, json!({ "Term": { "ends": ends } }))?;
    let cleared = match screen(&mut shell).schedule("loan") {
        Some(Schedule::Ready(schedule)) => schedule.cleared.ok_or("the loan is cleared")?,
        other => return Err(format!("the loan's schedule: {other:?}").into()),
    };
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    let line =
        format!("Every debt on the chart is cleared by {}. 1 warning: see About this chart.", month_text(cleared));
    assert!(texts.contains(&line), "one line, outside the fold: {texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Family loan has no schedule")), "the fold starts closed: {texts:?}");
    open_fold(&mut window);
    let texts = shown(&window);
    assert!(
        texts.iter().any(|t| t.starts_with("Family loan has no schedule, so it is not on the chart.")),
        "open, it names the debt left off: {texts:?}"
    );
    Ok(())
}

/// With debts but none on the chart, because no schedule could be worked out, the headline says so, not that nothing
/// is recorded: with every schedule failed, and with no plan, which the fold says (rule 15, #481 review).
#[test]
fn with_debts_but_no_schedule_the_headline_says_none_is_charted_not_that_nothing_is_recorded() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let ends = years_on(&mut shell, 5)?;
    liability(&mut shell, ("unrecorded", "Family loan"), false, json!({ "Term": { "ends": ends } }))?;
    let (window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    assert!(texts.contains(&format!("{NONE_CHARTED} 1 warning: see About this chart.")), "{texts:?}");
    assert!(!texts.iter().any(|t| t == NOTHING_RECORDED), "a debt is recorded: {texts:?}");

    let mut household = uk_household()?;
    household["scenarios"] = json!([]);
    let dir = tempfile::tempdir()?;
    Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
    shell.apply(Intent::Open(Source::Stored(UK.to_owned())));
    assert_eq!(shell.scenario(), None, "the household has no plan");
    let ends = years_on(&mut shell, 5)?;
    loan(&mut shell, "loan", "Car loan", ends)?;
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    assert!(texts.contains(&format!("{NONE_CHARTED} 1 warning: see About this chart.")), "{texts:?}");
    assert!(!texts.iter().any(|t| t == NOTHING_RECORDED), "a debt is recorded: {texts:?}");
    open_fold(&mut window);
    let texts = shown(&window);
    let why = "The household has no plan, so no debt's schedule can be worked out.";
    assert!(texts.iter().any(|t| t == why), "the fold says why: {texts:?}");
    Ok(())
}

/// What a debt's schedule warns of is counted beside the headline and said in the fold (rule 15, #481 review).
#[test]
fn a_schedule_s_warnings_are_counted_beside_the_headline_and_said_in_the_fold() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // A payment under the interest never clears the debt, which its schedule warns of.
    liability(&mut shell, ("short", "Store card"), true, json!({ "Payment": { "monthly": 10.0 } }))?;
    let said: Vec<String> = {
        let model = screen(&mut shell);
        let context = warning_context(&mut shell, model.reading());
        match model.schedule("short") {
            Some(Schedule::Ready(schedule)) => {
                schedule.warnings.iter().map(|w| warning_text(w, &context).line()).collect()
            }
            other => return Err(format!("the schedule: {other:?}").into()),
        }
    };
    assert!(!said.is_empty(), "the schedule warns");
    let count = if said.len() == 1 { "1 warning".to_owned() } else { format!("{} warnings", said.len()) };
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    let texts = shown(&window);
    let line = format!("1 debt is not cleared within the plan. {count}: see About this chart.");
    assert!(texts.contains(&line), "{texts:?}");
    open_fold(&mut window);
    let texts = shown(&window);
    assert!(said.iter().all(|w| texts.contains(w)), "the fold says each: {said:?} in {texts:?}");
    Ok(())
}

/// The question before a removal is titled for what it removes, as each task asks it.
#[test]
fn the_removal_question_is_titled_for_the_property_or_the_debt_it_removes() -> Got<()> {
    let (_dir, mut window, _shell) = with_loan()?;
    for (tile, item, remove, title, other) in [
        (DEBT_TILE, "Car loan", "Remove the debt…", "Remove the debt", "Remove the property"),
        (PROPERTY_TILE, "Family home", "Remove the property…", "Remove the property", "Remove the debt"),
    ] {
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        let found = window.by_label(item).ok_or_else(|| format!("{item} is offered"))?;
        window.click(&found).idle(4);
        let reached = tab_to(&mut window, remove);
        assert!(focused_name(&window).starts_with(remove), "Tab reaches {remove}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        let texts = shown(&window);
        assert!(texts.iter().any(|t| t == title), "the question is titled {title}: {texts:?}");
        assert!(!texts.iter().any(|t| t == other), "not {other}: {texts:?}");
        let keep = window.by_label("Keep it").ok_or("Keep it")?;
        window.click(&keep).idle(4);
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    Ok(())
}
