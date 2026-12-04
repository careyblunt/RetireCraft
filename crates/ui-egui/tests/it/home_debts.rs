//! The Home and debts screen: its view model run headless over a UK household built through ops (docs/07 §11.7 C11),
//! the typed results it reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_shell, window};
use crate::uk::measured_window;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::access::violations;
use retirecraft_ui::screens::home_debts::{
    AmountDraft, HomeDebtsIntent, HomeDebtsModel, Item, NewItem, RepaymentKind, Schedule,
};
use retirecraft_ui::screens::home_debts_view::HomeDebtsScreen;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};

fn screen(shell: &mut ShellModel) -> HomeDebtsModel {
    let mut model = HomeDebtsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

fn add_home(model: &mut HomeDebtsModel, shell: &mut ShellModel, value: f64) -> Got<()> {
    model.apply(shell, HomeDebtsIntent::OpenAddProperty);
    let Some(NewItem::Property(mut draft)) = model.new_item().cloned() else {
        return Err("the property form opens".into());
    };
    draft.name = "Home".to_owned();
    draft.value = Some(value);
    model.apply(shell, HomeDebtsIntent::EditNewProperty(draft));
    model.apply(shell, HomeDebtsIntent::AddProperty);
    if let Some(problem) = model.problem() {
        return Err(problem.to_owned().into());
    }
    model.refresh(shell);
    Ok(())
}

fn add_mortgage(model: &mut HomeDebtsModel, shell: &mut ShellModel, balance: f64) -> Got<()> {
    model.apply(shell, HomeDebtsIntent::OpenAddDebt);
    let Some(NewItem::Debt(mut draft)) = model.new_item().cloned() else { return Err("the debt form opens".into()) };
    draft.name = "Mortgage".to_owned();
    draft.balance = Some(balance);
    draft.rate = 0.04;
    draft.repayment = RepaymentKind::Term;
    model.apply(shell, HomeDebtsIntent::EditNewDebt(draft));
    model.apply(shell, HomeDebtsIntent::AddDebt);
    if let Some(problem) = model.problem() {
        return Err(problem.to_owned().into());
    }
    model.refresh(shell);
    Ok(())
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

#[test]
fn a_new_mortgage_secured_on_the_home_has_a_schedule_that_clears_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_home(&mut model, &mut shell, 300_000.0).expect("the property is added");
    add_mortgage(&mut model, &mut shell, 120_000.0).expect("the debt is added");
    let debt = model.selected_debt().cloned().expect("the new debt is shown");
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

#[test]
fn recording_a_value_changes_the_value_series() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_home(&mut model, &mut shell, 300_000.0).expect("the property is added");
    let before = model.values();
    let as_of = model.reading().map(|r| r.household.as_of).expect("read");
    let later = Month { year: as_of.year + 1, month: as_of.month };
    model.apply(&mut shell, HomeDebtsIntent::EditAmount(AmountDraft { as_of: later, amount: Some(310_000.0) }));
    model.apply(&mut shell, HomeDebtsIntent::Record);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let after = model.values();
    assert!(after.months.contains(&later) && !before.months.contains(&later), "the new month is in the series");
    assert!(model.net_worth().property > 300_000.0, "net worth takes the latest value");
}

#[test]
fn a_debt_paid_monthly_without_its_payment_is_not_added_and_the_screen_says_and_announces_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenAddDebt);
    let Some(NewItem::Debt(mut draft)) = model.new_item().cloned() else { panic!("the debt form opens") };
    draft.name = "Car loan".to_owned();
    draft.repayment = RepaymentKind::Payment;
    draft.monthly = None;
    model.apply(&mut shell, HomeDebtsIntent::EditNewDebt(draft));
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::AddDebt);
    let problem = model.problem().map(str::to_owned);
    assert!(problem.is_some(), "the screen says why");
    let said = model.take_said();
    assert!(problem.is_some_and(|p| said.contains(&p)), "and announces it: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.new_item().is_some(), "the form stays open");
}

#[test]
fn removing_a_debt_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 50_000.0).expect("the debt is added");
    let debt = model.debts().first().cloned().expect("a debt");
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::AskRemove(Item::Debt(debt.id.clone())));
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

#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = HomeDebtsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, "Add a debt", "Name");
    Ok(())
}

#[test]
fn the_home_and_debts_screen_is_reached_by_keyboard_and_the_runtime_finds_nothing_wrong() {
    let (_dir, mut window, shell) = window(View::HomeAndDebts).expect("the window opens");
    assert_eq!(shell.borrow().model.household(), Some(UK));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert!(window.by_label("Add a property").is_some() && window.by_label("Add a debt").is_some());
    // Each add form, opened by keyboard: the focus goes to its first field, and Cancel gives the focus back to the
    // button that opened it.
    for (add, button) in [("Add a property", "Add the property"), ("Add a debt", "Add the debt")] {
        let reached = tab_to(&mut window, add);
        assert!(focused_name(&window).starts_with(add), "Tab reaches {add}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(button).is_some(), "Enter opens the form of {add}");
        assert!(focused_name(&window).starts_with("Name"), "{add} puts the focus on Name: {}", focused_name(&window));
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open form too");
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(button).is_none(), "Cancel closes the form of {add}");
        assert!(focused_name(&window).starts_with(add), "the focus goes back to {add}: {}", focused_name(&window));
    }
}
