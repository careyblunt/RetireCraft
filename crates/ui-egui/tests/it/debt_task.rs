//! The Home and debts hub's "Add or change a debt" task (docs/ui-style-guide.md §4, #478): its tile, its task screen, its
//! schedule, and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{
    Got, UK, add_form_takes_the_focus, focused_name, said_after, sample_shell, tab_to, uk_shell, window,
};
use crate::income::{control_names, shared_names};
use crate::outline::{headings_in_order, skipped_levels};
use crate::uk::measured_window;
use craft::egui::{Event, Key, Modifiers, vec2};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::facts::{ADD_LIABILITY, RECORD_DEBT_BALANCE, UPDATE_LIABILITY};
use retirecraft_ui::screens::data::{DebtKind, RateStep, Repayment};
use retirecraft_ui::screens::debt_task::{DebtField, DebtTaskDraft};
use retirecraft_ui::screens::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item, RepaymentKind};
use retirecraft_ui::screens::home_debts_view::HomeDebtsScreen;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::screens::value_task::{ValueEntry, ValueIntent};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View, key_overrides};
use serde_json::{Value, json};

/// The tile's title, which its button is named by.
const TILE: &str = "Add or change a debt";
/// The heading of the task the tile opens.
const HEADING: &str = "Home and debts: add or change a debt";
/// The property tile, beside it.
const PROPERTY_TILE: &str = "Add or change a property";
/// The debt added for these tests, and its id.
const LOAN: &str = "Car loan";
const LOAN_ID: &str = "loan";

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> HomeDebtsModel {
    let mut model = HomeDebtsModel::default();
    model.refresh(shell);
    model
}

/// A debt as the CLI adds it, owed by the sample's first person: 9,000 at April 2026, at 6% from then, paid at 300 a
/// month.
fn loan(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "kind": "Loan", "owners": [["ellis", 1.0]],
        "observations": [{ "as_of": { "year": 2026, "month": 4 }, "balance": 9000.0 }],
        "rate": [{ "from": { "year": 2026, "month": 4 }, "annual_rate": 0.06 }],
        "repayment": { "Payment": { "monthly": 300.0 } },
        "secured_on": null,
    })
}

/// Adds `debt` to the sample household, as the CLI would.
fn add_debt(shell: &mut ShellModel, debt: Value) -> Got<()> {
    shell.command(ADD_LIABILITY, json!({ "household": UK, "liability": debt }))?;
    Ok(())
}

/// Debt `id` as the household holds it, as JSON.
fn debt_json(shell: &mut ShellModel, id: &str) -> Got<Value> {
    let model = model_of(shell);
    let debt = model.debts().iter().find(|d| d.id == id).ok_or("the debt")?;
    Ok(serde_json::to_value(debt)?)
}

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the task screen is open.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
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

/// Clicks the control named `label`.
fn press(window: &mut Fixture, label: &str) -> Got<()> {
    let found = window.by_label(label).ok_or_else(|| format!("{label} is on the screen"))?;
    window.click(&found).idle(4);
    Ok(())
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The task's draft, while it is open.
fn draft(model: &HomeDebtsModel) -> Got<DebtTaskDraft> {
    Ok(model.debt_task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// The task's refusal, while it has one.
fn refusal(model: &HomeDebtsModel) -> Option<(DebtField, String)> {
    model.debt_task().and_then(|t| t.problem.clone())
}

#[test]
fn the_tile_opens_its_task_in_the_hub_s_place_and_cancel_gives_the_focus_back_to_it() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let status = model_of(&mut shell.borrow_mut().model).debt_tile_status();
    assert_eq!(status, TileStatus::Nothing, "the sample has no debt");
    assert!(window.by_label(TILE).is_some() && window.by_label(PROPERTY_TILE).is_some(), "both tiles are offered");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label(PROPERTY_TILE).is_none(), "the task takes the hub's place");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    let names = control_names(&window);
    for label in ["Name", "Kind", "Owners", "Balance owed", "Month of the balance", "Yearly interest rate", "Repayment"]
    {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is asked in the task: {names:?}");
    }
    assert!(names.iter().any(|n| n.starts_with("Secured on")), "{names:?}");
    assert_eq!(field_value(&window, "Owners"), "No one chosen", "a couple's new debt has no owner until one is picked");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no name twice");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to its tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn the_task_s_heading_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = HomeDebtsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, TILE, HEADING);
    Ok(())
}

#[test]
fn the_tile_counts_the_debts_and_needs_attention_while_one_has_no_schedule() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, loan(LOAN_ID, LOAN))?;
    let status = model_of(&mut shell).debt_tile_status();
    assert!(matches!(&status, TileStatus::Count(n) if n.contains('1')), "one debt, with its schedule: {status:?}");
    // A debt with no balance recorded has no schedule: its payments and interest can't be worked out.
    let mut unrecorded = loan("other", "Family loan");
    unrecorded["observations"] = json!([]);
    add_debt(&mut shell, unrecorded)?;
    let status = model_of(&mut shell).debt_tile_status();
    let TileStatus::Attention(why) = &status else { return Err(format!("{status:?} needs attention").into()) };
    assert!(why.contains("no schedule"), "and says why: {why}");
    Ok(())
}

#[test]
fn a_new_debt_starts_with_nothing_made_up_and_each_required_answer_is_refused_beside_its_field_in_turn() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let start = draft(&model)?;
    assert_eq!(
        (start.kind, start.balance, start.rate, start.repayment, start.monthly, start.ends),
        (None, None, None, None, None, None),
        "none is made up"
    );
    assert!(start.owners.is_empty(), "nor who owes it, in a household of two: {:?}", start.owners);
    let mut next = start.clone();
    let answer = |model: &mut HomeDebtsModel, shell: &mut ShellModel, next: &DebtTaskDraft| {
        model.apply(shell, HomeDebtsIntent::EditDebtTask(next.clone()));
        model.apply(shell, HomeDebtsIntent::ConfirmDebtTask);
        refusal(model).map(|(field, _)| field)
    };
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Name));
    next.name = LOAN.to_owned();
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Kind));
    next.kind = Some(DebtKind::Loan);
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Owners));
    assert!(model.take_said().iter().any(|s| s == "Choose who owes the debt."), "said as a choice to make");
    next.owners = vec![("ellis".to_owned(), 1.0)];
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Balance));
    next.balance = Some(9000.0);
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Rate));
    next.rate = Some(0.06);
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Repayment));
    next.repayment = Some(RepaymentKind::Payment);
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Monthly));
    next.repayment = Some(RepaymentKind::Term);
    assert_eq!(answer(&mut model, &mut shell, &next), Some(DebtField::Ends));
    assert!(model.take_said().iter().any(|s| s == "Choose the month it ends."), "each refusal is announced");
    assert_eq!(shell.generation(), generation, "nothing was added");
    Ok(())
}

#[test]
fn a_new_debt_is_added_with_its_balance_its_rate_from_that_month_and_its_terms() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let mut next = draft(&model)?;
    let month = Month { year: 2025, month: 10 };
    next.name = "Mortgage".to_owned();
    next.kind = Some(DebtKind::Mortgage);
    next.balance = Some(9000.0);
    next.as_of = month;
    next.rate = Some(0.06);
    next.repayment = Some(RepaymentKind::Term);
    next.ends = Some(Month { year: 2030, month: 10 });
    next.secured_on = Some("home".to_owned());
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none(), "the confirm closes the task: {:?}", model.problem());
    assert!(model.take_said().iter().any(|s| s.contains("Mortgage")), "and says what was added");
    let after = model_of(&mut shell);
    let added = after.debts().iter().find(|d| d.name == "Mortgage").ok_or("the debt typed")?;
    assert_eq!(added.latest().map(|o| (o.as_of, o.balance)), Some((month, 9000.0)), "with its balance");
    assert_eq!(added.rate, vec![RateStep { from: month, annual_rate: 0.06 }], "its rate from the balance's month");
    assert_eq!(added.repayment, Repayment::Term { ends: Month { year: 2030, month: 10 } });
    assert_eq!((added.kind, added.secured_on.as_deref()), (DebtKind::Mortgage, Some("home")));
    assert!(added.owners.len() > 1, "owed by both, as a new mortgage starts: {:?}", added.owners);
    assert!(after.debt_tile_status() != TileStatus::Nothing, "the tile follows it");
    Ok(())
}

#[test]
fn an_end_before_the_balance_s_month_is_refused_beside_it_and_nothing_is_added() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let mut next = draft(&model)?;
    next.name = LOAN.to_owned();
    next.kind = Some(DebtKind::Loan);
    next.balance = Some(9000.0);
    next.rate = Some(0.06);
    next.owners = vec![("ellis".to_owned(), 1.0)];
    next.repayment = Some(RepaymentKind::InterestOnly);
    next.ends = Some(Month { year: next.as_of.year - 1, month: next.as_of.month });
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(matches!(refusal(&model), Some((DebtField::Ends, _))), "{:?}", refusal(&model));
    assert_eq!(shell.generation(), generation, "nothing was added");
    Ok(())
}

#[test]
fn changing_a_debt_keeps_its_id_and_balances_and_changes_nothing_until_confirmed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, loan(LOAN_ID, LOAN))?;
    let mut model = model_of(&mut shell);
    let before = model.debts().first().cloned().ok_or("the loan")?;
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some(LOAN_ID.to_owned())));
    let mut next = draft(&model)?;
    assert_eq!((next.name.as_str(), next.monthly), (LOAN, Some(300.0)), "the fields show the debt chosen");
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none() && shell.generation() == generation, "nothing was changed");
    assert!(model.take_said().iter().any(|s| s == "Nothing was changed."), "and it says so");

    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some(LOAN_ID.to_owned())));
    next.name = "Renamed loan".to_owned();
    next.repayment = Some(RepaymentKind::Term);
    next.ends = Some(Month { year: 2029, month: 4 });
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is typed");
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none(), "the confirm closes the task: {:?}", refusal(&model));
    let after = model_of(&mut shell);
    assert_eq!(after.debts().len(), 1, "no debt is added");
    let changed = after.debts().iter().find(|d| d.id == LOAN_ID).ok_or("the debt keeps its id")?;
    assert_eq!(changed.name, "Renamed loan");
    assert_eq!(changed.repayment, Repayment::Term { ends: Month { year: 2029, month: 4 } });
    assert_eq!(changed.observations, before.observations, "its balances are their own task's, and kept");
    assert_eq!(changed.rate, before.rate, "and its rates, as none was typed");
    Ok(())
}

#[test]
fn a_switch_to_a_monthly_payment_waits_for_the_payment_and_is_refused_beside_it() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let mut debt = loan(LOAN_ID, LOAN);
    debt["repayment"] = json!({ "Term": { "ends": { "year": 2031, "month": 4 } } });
    add_debt(&mut shell.borrow_mut().model, debt)?;
    window.idle(3);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    press(&mut window, LOAN)?;
    assert!(window.by_label("Month it ends").is_some() && window.by_label("Monthly payment").is_none());
    let reached = tab_to(&mut window, "Repayment");
    assert!(focused_name(&window).starts_with("Repayment"), "{reached:?}");
    // Open the list, move to the next way (a fixed monthly payment) and pick it.
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Monthly payment").is_some(), "the payment is asked, empty");
    assert_eq!(field_value(&window, "Monthly payment"), "", "none is made up");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    let why = "Type the monthly payment.";
    assert!(task_open(&window), "the confirm is refused");
    let tree = window.tree();
    let field = window.by_label("Monthly payment").ok_or("the payment field")?;
    assert_eq!(tree.description_of(field.node), Some(why), "said beside the payment");
    assert!(said.iter().any(|s| s == why), "and announced: {said:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    Ok(())
}

#[test]
fn later_rates_are_part_of_the_draft_checked_on_confirm_and_saved_in_the_order_they_apply() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, loan(LOAN_ID, LOAN))?;
    let mut model = model_of(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some(LOAN_ID.to_owned())));
    model.apply(&mut shell, HomeDebtsIntent::AddDebtStep);
    model.apply(&mut shell, HomeDebtsIntent::AddDebtStep);
    let steps = draft(&model)?.steps;
    assert_eq!(steps.iter().map(|s| (s.from, s.rate)).collect::<Vec<_>>(), vec![(None, None); 2], "none made up");
    assert!(model.debt_task().is_some_and(|t| t.changed()), "a later rate added is typed");
    let (first, second) = (steps[0].key, steps[1].key);
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert_eq!(refusal(&model).map(|(f, _)| f), Some(DebtField::StepFrom(first)), "its month is asked");

    let mut next = draft(&model)?;
    // The month the first rate applies from is not after it.
    next.steps[0].from = Some(Month { year: 2026, month: 4 });
    next.steps[0].rate = Some(0.05);
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next.clone()));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    let after = refusal(&model);
    let said_after_first =
        matches!(&after, Some((DebtField::StepFrom(k), why)) if *k == first && why.contains("starts after"));
    assert!(said_after_first, "it must start after the first, and says so: {after:?}");

    next.steps[0].from = Some(Month { year: 2029, month: 1 });
    next.steps[1].from = Some(Month { year: 2029, month: 1 });
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next.clone()));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert_eq!(refusal(&model).map(|(f, _)| f), Some(DebtField::StepFrom(second)), "no two start in one month");

    next.steps[1].from = Some(Month { year: 2027, month: 6 });
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next.clone()));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert_eq!(refusal(&model).map(|(f, _)| f), Some(DebtField::StepRate(second)), "and its rate");
    assert_eq!(shell.generation(), generation, "nothing was saved yet");

    model.apply(&mut shell, HomeDebtsIntent::RemoveDebtStep(second));
    assert!(refusal(&model).is_none(), "what was said beside the rate taken off goes with it");
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none(), "saved: {:?}", refusal(&model));
    let saved = model_of(&mut shell).debts().first().map(|d| d.rate.clone()).ok_or("the loan")?;
    let months: Vec<Month> = saved.iter().map(|s| s.from).collect();
    assert_eq!(months, vec![Month { year: 2026, month: 4 }, Month { year: 2029, month: 1 }], "{saved:?}");
    Ok(())
}

#[test]
fn a_debt_chosen_shows_its_schedule_under_the_task_s_heading_and_a_new_one_none() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    window.idle(3);
    open_task(&mut window);
    let chart = format!("Schedule of {LOAN}: balance owed by year");
    let has_chart = |window: &Fixture| headings_in_order(window).iter().any(|(n, _)| n.starts_with(&chart));
    assert!(!has_chart(&window), "a new debt has no schedule yet");
    press(&mut window, LOAN)?;
    assert!(has_chart(&window), "the task shows the debt's schedule: {:?}", headings_in_order(&window));
    assert!(shown(&window).iter().any(|t| t.starts_with("From ") && t.contains("It is cleared in")), "and sums it up");
    let headings = headings_in_order(&window);
    let level = |name: &str| headings.iter().find(|(n, _)| n.starts_with(name)).and_then(|(_, level)| *level);
    let task = level(HEADING).ok_or("the task's heading")?;
    assert!(level(&chart).is_some_and(|c| c > task), "the chart is deeper than the task's heading: {headings:?}");
    assert_eq!(skipped_levels(&headings), Vec::<String>::new(), "and no level is skipped");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn removing_the_debt_chosen_is_previewed_first_and_closes_the_task_with_the_focus_on_its_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    window.idle(3);
    open_task(&mut window);
    press(&mut window, LOAN)?;
    let generation = shell.borrow().model.generation();
    press(&mut window, "Remove the debt…")?;
    assert!(window.by_label("Keep it").is_some(), "the removal question asks first");
    assert_eq!(shell.borrow().model.generation(), generation, "the preview changes nothing");
    press(&mut window, "Keep it")?;
    assert!(task_open(&window), "Keep it leaves the task open");
    assert!(focused_name(&window).starts_with("Remove the debt"), "the focus is back on Remove");
    press(&mut window, "Remove the debt…")?;
    let said = said_after(&mut window, 4, |window| {
        if let Some(remove) = window.by_label("Remove") {
            window.click(&remove).idle(4);
        }
    });
    assert!(model_of(&mut shell.borrow_mut().model).debts().is_empty(), "the confirm removes it");
    assert!(said.iter().any(|s| s.starts_with("Removed")), "the live region says it was removed: {said:?}");
    assert!(!said.iter().any(|s| s.contains("changed elsewhere")), "not that it was changed elsewhere: {said:?}");
    assert!(!task_open(&window), "and closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes to its tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn cancel_after_typing_asks_first_and_choosing_another_debt_after_typing_asks_too() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    window.idle(3);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    type_into(&mut window, "Name", "Overdraft");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert_eq!(field_value(&window, "Name"), "Overdraft", "Keep editing keeps what was typed");
    press(&mut window, LOAN)?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name"), LOAN, "Discard moves to the debt chosen");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    type_into(&mut window, "Name", LOAN);
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed =
        said.iter().any(|s| s.contains("What-if was switched on, so the task was closed") && s.contains("not"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "its tile takes the focus: {}", focused_name(&window));
    assert!(shell.borrow().model.what_if_edits().is_empty(), "nothing was held");
    Ok(())
}

#[test]
fn the_task_closes_when_its_debt_is_changed_elsewhere_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    window.idle(3);
    open_task(&mut window);
    press(&mut window, LOAN)?;
    type_into(&mut window, "Name", "Renamed loan");
    // The CLI, or Undo, changes the loan's rate while its task is open.
    let mut debt = debt_json(&mut shell.borrow_mut().model, LOAN_ID)?;
    debt["rate"] = json!([{ "from": { "year": 2026, "month": 4 }, "annual_rate": 0.08 }]);
    let said = said_after(&mut window, 4, |window| {
        let changed = shell.borrow_mut().model.command(UPDATE_LIABILITY, json!({ "household": UK, "liability": debt }));
        assert!(changed.is_ok(), "{changed:?}");
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed rather than undo that change on confirm");
    let closed = said.iter().find(|s| s.contains("This debt was changed elsewhere, so its task was closed"));
    assert!(closed.is_some_and(|s| s.contains("not saved")), "and says so: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "its tile takes the focus: {}", focused_name(&window));
    let kept = debt_json(&mut shell.borrow_mut().model, LOAN_ID)?;
    assert_eq!((kept["name"].as_str(), kept["rate"][0]["annual_rate"].as_f64()), (Some(LOAN), Some(0.08)));
    Ok(())
}

#[test]
fn a_balance_recorded_elsewhere_leaves_the_task_open_with_what_was_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    window.idle(3);
    open_task(&mut window);
    press(&mut window, LOAN)?;
    type_into(&mut window, "Name", "Renamed loan");
    let record =
        json!({ "household": UK, "liability": LOAN_ID, "as_of": { "year": 2027, "month": 4 }, "balance": 6000.0 });
    shell.borrow_mut().model.command(RECORD_DEBT_BALANCE, record)?;
    window.idle(4);
    assert!(task_open(&window), "a balance recorded elsewhere changes nothing the task holds");
    assert_eq!(field_value(&window, "Name"), "Renamed loan", "and what was typed is kept");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the change is saved");
    let saved = debt_json(&mut shell.borrow_mut().model, LOAN_ID)?;
    assert_eq!(saved["name"].as_str(), Some("Renamed loan"));
    let recorded = saved["observations"].as_array().map_or(0, Vec::len);
    assert!(recorded > 1, "with the balance recorded elsewhere kept: {saved}");
    Ok(())
}

#[test]
fn two_debts_of_one_name_are_told_apart_wherever_the_task_names_them() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    add_debt(&mut shell.borrow_mut().model, loan("loan-2", LOAN))?;
    window.idle(3);
    let second = format!("{LOAN} (2)");
    open_task(&mut window);
    assert!(window.by_label(&second).is_some(), "the second is told apart by its place in the first question");
    press(&mut window, &second)?;
    let headings = headings_in_order(&window);
    assert!(headings.iter().any(|(n, _)| *n == second), "in its fields' heading: {headings:?}");
    assert!(headings.iter().any(|(n, _)| n.starts_with(&format!("Schedule of {second}"))), "and chart: {headings:?}");
    press(&mut window, "Remove the debt…")?;
    let asked = shown(&window).iter().any(|t| t.starts_with(&format!("Remove {second}?")));
    assert!(asked, "the removal question names it so: {:?}", shown(&window));
    press(&mut window, "Keep it")?;
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "the task names each control once");
    press(&mut window, "Cancel")?;
    {
        let mut shell = shell.borrow_mut();
        let mut model = model_of(&mut shell.model);
        model.apply(&mut shell.model, HomeDebtsIntent::OpenDebtTask);
        model.apply(&mut shell.model, HomeDebtsIntent::ChooseDebt(Some("loan-2".to_owned())));
        let mut next = draft(&model)?;
        next.monthly = Some(350.0);
        model.apply(&mut shell.model, HomeDebtsIntent::EditDebtTask(next));
        model.take_said();
        model.apply(&mut shell.model, HomeDebtsIntent::ConfirmDebtTask);
        let said = model.take_said();
        assert!(said.iter().any(|s| *s == format!("Changed the debt {second}.")), "{said:?}");

        model.apply(&mut shell.model, HomeDebtsIntent::OpenDebtTask);
        let mut next = draft(&model)?;
        next.name = LOAN.to_owned();
        next.kind = Some(DebtKind::Other);
        next.owners = vec![("morgan".to_owned(), 1.0)];
        next.balance = Some(500.0);
        next.rate = Some(0.0);
        next.repayment = Some(RepaymentKind::Payment);
        next.monthly = Some(50.0);
        model.apply(&mut shell.model, HomeDebtsIntent::EditDebtTask(next));
        model.apply(&mut shell.model, HomeDebtsIntent::ConfirmDebtTask);
        let said = model.take_said();
        assert!(said.iter().any(|s| s.contains(&format!("Added the debt {LOAN} (3)."))), "{said:?}");
    }
    Ok(())
}

#[test]
fn one_task_is_open_at_a_time_and_one_with_something_typed_is_kept_saying_why_until_it_is_dropped() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    // The property task, with a name typed, is kept over a request for the debt task, as the automation interface or
    // a link would make it.
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    let mut typed = model.property_task().map(|t| t.draft.clone()).ok_or("the property task")?;
    typed.name = "Cottage".to_owned();
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(typed.clone()));
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let why = "Add or change a property is still open with what was typed: save the property or cancel it, then add the debt.";
    assert!(model.debt_task().is_none(), "the debt task did not open");
    let kept = model.property_task().ok_or("the property task stays")?;
    assert_eq!((kept.draft.name.as_str(), kept.kept.as_deref()), ("Cottage", Some(why)), "with what was typed");
    assert!(model.take_said().iter().any(|s| s == why), "the live region says why");
    let mut screen = HomeDebtsScreen::default();
    screen.model = model;
    let mut drawn = Fixture::new(move |ui| screen.show(ui, &mut shell));
    drawn.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    assert!(shown(&drawn).iter().any(|t| t == why), "and so does the top of the task: {:?}", shown(&drawn));

    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(typed));
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    // Choosing another property drops what was typed, so the note that it was kept goes too.
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some("home".to_owned())));
    assert!(model.property_task().is_some_and(|t| t.kept.is_none()), "the note is cleared once it is no longer true");

    // With nothing typed in it, the property task gives way.
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    assert!(model.debt_task().is_some() && model.property_task().is_none(), "the debt task opens in its place");
    // And the debt task, with something typed, is kept over a request for the property task.
    let mut next = draft(&model)?;
    next.name = LOAN.to_owned();
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    assert!(model.property_task().is_none(), "the property task did not open");
    let kept = model.debt_task().and_then(|t| t.kept.clone()).ok_or("the debt task stays, saying why")?;
    assert!(kept.starts_with("Add or change a debt is still open"), "{kept}");
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(None));
    assert!(model.debt_task().is_some_and(|t| t.kept.is_none()), "a new draft drops the note");
    Ok(())
}

#[test]
fn a_new_debt_s_owners_are_preset_only_for_a_mortgage_and_never_over_owners_the_user_picked() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let kind = |model: &mut HomeDebtsModel, shell: &mut ShellModel, kind: DebtKind| -> Got<Vec<(String, f64)>> {
        let mut next = draft(model)?;
        next.kind = Some(kind);
        model.apply(shell, HomeDebtsIntent::EditDebtTask(next));
        Ok(draft(model)?.owners)
    };
    let both = kind(&mut model, &mut shell, DebtKind::Mortgage)?;
    assert_eq!(both.len(), 2, "a mortgage is owed by both, in equal shares: {both:?}");
    assert!(both.iter().all(|(_, share)| (share - 0.5).abs() < 1e-9), "{both:?}");
    assert!(kind(&mut model, &mut shell, DebtKind::Loan)?.is_empty(), "another kind clears the preset made");
    // Shares picked over the preset are the user's, and kept.
    assert_eq!(kind(&mut model, &mut shell, DebtKind::Mortgage)?.len(), 2);
    let mut next = draft(&model)?;
    next.owners = vec![("ellis".to_owned(), 0.6), ("morgan".to_owned(), 0.4)];
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next.clone()));
    assert_eq!(kind(&mut model, &mut shell, DebtKind::Loan)?, next.owners, "shares picked over the preset are kept");
    let mut next = draft(&model)?;
    next.owners = Vec::new();
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    // Owners the user picked are kept whatever the kind.
    let mut next = draft(&model)?;
    next.owners = vec![("morgan".to_owned(), 1.0)];
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    let picked = vec![("morgan".to_owned(), 1.0)];
    assert_eq!(kind(&mut model, &mut shell, DebtKind::Mortgage)?, picked, "a mortgage keeps the owner picked");
    assert_eq!(kind(&mut model, &mut shell, DebtKind::Other)?, picked, "and so does another kind");
    // Both picked in shares, then a loan: the user's choice stands.
    let mut next = draft(&model)?;
    next.owners = vec![("ellis".to_owned(), 0.7), ("morgan".to_owned(), 0.3)];
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next.clone()));
    assert_eq!(kind(&mut model, &mut shell, DebtKind::Loan)?, next.owners, "shares picked are kept");
    Ok(())
}

#[test]
fn a_one_person_household_s_new_debt_is_owed_by_that_person_whatever_its_kind() -> Got<()> {
    let (_dir, mut shell) = sample_shell("uk-scotland-single")?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let one = vec![("isla".to_owned(), 1.0)];
    assert_eq!(draft(&model)?.owners, one, "the one person owes it");
    for kind in [DebtKind::Mortgage, DebtKind::Loan] {
        let mut next = draft(&model)?;
        next.kind = Some(kind);
        model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
        assert_eq!(draft(&model)?.owners, one, "whatever the kind: {kind:?}");
    }
    Ok(())
}

#[test]
fn opening_or_closing_the_task_clears_what_the_hub_last_refused() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    // The hub's removal preview refuses a debt that is not there, and says why on the hub. The hub's inline add form,
    // which this test refused before, is gone (#481).
    let refused = |model: &mut HomeDebtsModel, shell: &mut ShellModel| {
        model.apply(shell, HomeDebtsIntent::AskRemove(Item::Debt("none such".to_owned())));
        model.problem().is_some()
    };
    assert!(refused(&mut model, &mut shell), "the hub says why it refused");
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    assert_eq!(model.problem(), None, "opening the task clears it, so it is not shown over the task");
    assert!(refused(&mut model, &mut shell), "the hub says why again");
    model.apply(&mut shell, HomeDebtsIntent::CloseDebtTask);
    assert_eq!(model.problem(), None, "and closing the task clears it too");
    Ok(())
}

#[test]
fn a_later_rate_added_counts_as_typed_so_leaving_asks_first_even_in_the_same_pass() -> Got<()> {
    let key = |key: Key, pressed: bool| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for same_pass in [false, true] {
        let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
        let generation = shell.borrow().model.generation();
        open_task(&mut window);
        press(&mut window, "Advanced: later rates")?;
        let reached = tab_to(&mut window, "Add a later rate");
        assert!(focused_name(&window).starts_with("Add a later rate"), "Tab reaches it: {reached:?}");
        if same_pass {
            // The rate is added and Escape pressed in one pass, before the task holds it.
            window.frame(vec![key(Key::Enter, true), key(Key::Escape, true)]);
            window.frame(vec![key(Key::Enter, false), key(Key::Escape, false)]).idle(4);
        } else {
            window.key(Key::Enter, Modifiers::NONE).idle(4);
            tab_to(&mut window, "Cancel");
            window.key(Key::Enter, Modifiers::NONE).idle(4);
        }
        assert!(window.by_label("Keep editing").is_some(), "leaving asks first (same pass: {same_pass})");
        press(&mut window, "Keep editing")?;
        assert!(task_open(&window), "Keep editing keeps the task (same pass: {same_pass})");
        assert!(window.by_label("Remove later rate 1").is_some(), "with the rate added (same pass: {same_pass})");
        assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    }
    Ok(())
}

#[test]
fn a_debt_task_kept_over_the_property_task_says_why_at_its_top() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    let mut next = draft(&model)?;
    next.name = LOAN.to_owned();
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    let why = model.debt_task().and_then(|t| t.kept.clone()).ok_or("the debt task is kept, saying why")?;
    let mut screen = HomeDebtsScreen::default();
    screen.model = model;
    let mut drawn = Fixture::new(move |ui| screen.show(ui, &mut shell));
    drawn.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    assert!(drawn.by_label(HEADING).is_some(), "the debt task is drawn");
    assert!(shown(&drawn).contains(&why), "with why at its top: {:?}", shown(&drawn));
    Ok(())
}

#[test]
fn a_debt_whose_stored_later_rates_the_task_would_refuse_can_still_be_renamed_and_keeps_them() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // The CLI stores two later rates in one month, which the task would not take as typed.
    let mut debt = loan(LOAN_ID, LOAN);
    debt["rate"] = json!([
        { "from": { "year": 2026, "month": 4 }, "annual_rate": 0.06 },
        { "from": { "year": 2028, "month": 1 }, "annual_rate": 0.05 },
        { "from": { "year": 2028, "month": 1 }, "annual_rate": 0.04 },
    ]);
    add_debt(&mut shell, debt)?;
    let stored = debt_json(&mut shell, LOAN_ID)?["rate"].clone();
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some(LOAN_ID.to_owned())));
    let mut next = draft(&model)?;
    next.name = "Renamed loan".to_owned();
    model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(next));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmDebtTask);
    assert!(model.debt_task().is_none(), "the rename is saved: {:?}", refusal(&model));
    let saved = debt_json(&mut shell, LOAN_ID)?;
    assert_eq!(saved["name"].as_str(), Some("Renamed loan"));
    assert_eq!(saved["rate"], stored, "and the rates it did not type are kept as stored");
    Ok(())
}

/// The hub's three tasks, as the tests below ask for and type into them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hub {
    Property,
    Debt,
    Value,
}

impl Hub {
    const ALL: [Hub; 3] = [Hub::Property, Hub::Debt, Hub::Value];

    /// Asks for the task, as its tile, a link or the automation interface does.
    fn open(self, model: &mut HomeDebtsModel, shell: &mut ShellModel) {
        let intent = match self {
            Hub::Property => HomeDebtsIntent::OpenPropertyTask,
            Hub::Debt => HomeDebtsIntent::OpenDebtTask,
            Hub::Value => ValueIntent::Open.into(),
        };
        model.apply(shell, intent);
    }

    /// Types something into the task, open.
    fn type_into(self, model: &mut HomeDebtsModel, shell: &mut ShellModel) -> Got<()> {
        let intent = match self {
            Hub::Property => {
                let mut next = model.property_task().map(|t| t.draft.clone()).ok_or("the property task")?;
                next.name = "Cottage".to_owned();
                HomeDebtsIntent::EditPropertyTask(next)
            }
            Hub::Debt => {
                let mut next = draft(model)?;
                next.name = LOAN.to_owned();
                HomeDebtsIntent::EditDebtTask(next)
            }
            Hub::Value => ValueIntent::Edit(ValueEntry { amount: Some(250.0), ..ValueEntry::default() }).into(),
        };
        model.apply(shell, intent);
        Ok(())
    }

    /// Whether the task is open, and the note it was kept with, if any.
    fn state(self, model: &HomeDebtsModel) -> (bool, Option<String>) {
        match self {
            Hub::Property => (model.property_task().is_some(), model.property_task().and_then(|t| t.kept.clone())),
            Hub::Debt => (model.debt_task().is_some(), model.debt_task().and_then(|t| t.kept.clone())),
            Hub::Value => (model.value_task().is_some(), model.value_task().and_then(|t| t.kept.clone())),
        }
    }

    /// How the note of a task kept over a request for this one ends: what to do next.
    fn then(self) -> &'static str {
        match self {
            Hub::Property => "then add the property.",
            Hub::Debt => "then add the debt.",
            Hub::Value => "then record the value or balance.",
        }
    }
}

#[test]
fn a_request_for_any_hub_task_keeps_another_with_something_typed_and_says_why() -> Got<()> {
    for kept in Hub::ALL {
        for asked in Hub::ALL.into_iter().filter(|a| *a != kept) {
            let (_dir, mut shell) = uk_shell()?;
            let mut model = model_of(&mut shell);
            kept.open(&mut model, &mut shell);
            kept.type_into(&mut model, &mut shell)?;
            model.take_said();
            asked.open(&mut model, &mut shell);
            assert!(!asked.state(&model).0, "{asked:?} did not open over {kept:?} with something typed");
            let (open, why) = kept.state(&model);
            assert!(open, "{kept:?} is kept");
            let why = why.ok_or_else(|| format!("{kept:?} says why at its top"))?;
            assert!(why.ends_with(asked.then()), "{kept:?} kept over {asked:?}: {why}");
            assert!(model.take_said().contains(&why), "and in the live region: {why}");
        }
    }
    Ok(())
}

#[test]
fn a_request_for_any_hub_task_closes_another_with_nothing_typed_and_opens() -> Got<()> {
    for was in Hub::ALL {
        for asked in Hub::ALL.into_iter().filter(|a| *a != was) {
            let (_dir, mut shell) = uk_shell()?;
            let mut model = model_of(&mut shell);
            was.open(&mut model, &mut shell);
            assert!(was.state(&model).0, "{was:?} opens");
            asked.open(&mut model, &mut shell);
            assert!(asked.state(&model).0, "{asked:?} opens in place of {was:?}, which held nothing typed");
            let others: Vec<Hub> = Hub::ALL.into_iter().filter(|h| *h != asked && h.state(&model).0).collect();
            assert_eq!(others, Vec::<Hub>::new(), "and no other task stays open over {asked:?}");
        }
    }
    Ok(())
}

/// A debt chosen with no rate says so under the rate field, since an empty field reads as nothing typed; a debt with a
/// rate, and a new debt, do not (#481: the line the hub's inline rate steps said).
#[test]
fn a_debt_chosen_with_no_rate_says_no_interest_is_charged_under_the_rate() -> Got<()> {
    let line = "No interest rate is set, so no interest is charged.";
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_debt(&mut shell.borrow_mut().model, loan(LOAN_ID, LOAN))?;
    let mut bare = loan("free", "Family loan");
    bare["rate"] = json!([]);
    add_debt(&mut shell.borrow_mut().model, bare)?;
    window.idle(3);
    open_task(&mut window);
    assert!(!shown(&window).iter().any(|t| t == line), "not for a new debt");
    press(&mut window, LOAN)?;
    assert!(!shown(&window).iter().any(|t| t == line), "not for a debt with a rate");
    press(&mut window, "Family loan")?;
    assert!(shown(&window).iter().any(|t| t == line), "for a debt with none: {:?}", shown(&window));
    Ok(())
}
