//! The Home and debts screen: its view model run headless over a UK household built through ops (docs/07 §11.7 C11),
//! the typed results it reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_household, uk_shell, window};
use crate::uk::measured_window;
use craft::egui::vec2;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_money::Style;
use retirecraft_ops::facts::ADD_LIABILITY;
use retirecraft_ui::format::money;
use retirecraft_ui::screens::data::{DebtItem, Growth, PropertyItem, PropertyUse, RateStep};
use retirecraft_ui::screens::home_debts::{
    AmountDraft, HomeDebtsIntent, HomeDebtsModel, Item, NewItem, RateDraft, RepaymentKind, Schedule,
};
use retirecraft_ui::screens::home_debts_view::HomeDebtsScreen;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use retirecraft_ui::shell::{Shell, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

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

/// The interest debt `id`'s schedule charges in all.
fn interest(model: &HomeDebtsModel, id: &str) -> f64 {
    model.schedule_years(id).iter().map(|y| y.interest).sum()
}

/// The debt shown, after the model read the household again.
fn shown_debt(model: &mut HomeDebtsModel, shell: &mut ShellModel) -> Got<DebtItem> {
    model.refresh(shell);
    Ok(model.selected_debt().cloned().ok_or("a debt is shown")?)
}

/// Adds a rate step to the debt shown, `years` after the household's month.
fn add_step(model: &mut HomeDebtsModel, shell: &mut ShellModel, years: i32, rate: f64) -> Got<Month> {
    let as_of = model.reading().map(|r| r.household.as_of).ok_or("the household is read")?;
    let from = Month { year: as_of.year + years, month: as_of.month };
    model.apply(shell, HomeDebtsIntent::EditRateDraft(RateDraft { from, rate: Some(rate) }));
    model.apply(shell, HomeDebtsIntent::AddRateStep);
    if let Some(problem) = model.problem() {
        return Err(problem.to_owned().into());
    }
    model.refresh(shell);
    Ok(from)
}

#[test]
fn a_property_changed_to_shares_fixed_growth_and_a_cost_basis_keeps_them() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let home = model.selected_property().cloned().expect("the sample's home is shown");
    let shares = model.shares(0.6);
    assert!(shares.len() == 2 && shares[0].1 > shares[1].1, "{shares:?}");
    assert!(model.shares(1.0).len() == 1 && model.shares(0.0).len() == 1, "all or none is one owner in full");
    let next =
        PropertyItem { owners: shares.clone(), growth: Growth::Fixed(0.03), cost_basis: Some(150_000.0), ..home };
    model.apply(&mut shell, HomeDebtsIntent::UpdateProperty(next));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let stored = model.selected_property().cloned().expect("still shown");
    assert_eq!(stored.owners, shares);
    assert_eq!(stored.growth, Growth::Fixed(0.03));
    assert_eq!(stored.cost_basis, Some(150_000.0));
}

#[test]
fn a_new_property_keeps_the_growth_and_cost_basis_its_form_was_given() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenAddProperty);
    let Some(NewItem::Property(mut draft)) = model.new_item().cloned() else { panic!("the property form opens") };
    draft.name = "Cottage".to_owned();
    draft.usage = PropertyUse::Other;
    draft.growth = Growth::None;
    draft.cost_basis = Some(90_000.0);
    model.apply(&mut shell, HomeDebtsIntent::EditNewProperty(draft));
    model.apply(&mut shell, HomeDebtsIntent::AddProperty);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let added = model.selected_property().cloned().expect("the new property is shown");
    assert_eq!(added.growth, Growth::None);
    assert_eq!(added.cost_basis, Some(90_000.0));
}

#[test]
fn a_debt_with_no_rate_is_given_one_and_then_charges_interest() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    model.apply(&mut shell, HomeDebtsIntent::UpdateDebt(DebtItem { rate: Vec::new(), ..debt.clone() }));
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert!(debt.rate.is_empty());
    assert!(interest(&model, &debt.id) == 0.0, "no rate, no interest");
    add_step(&mut model, &mut shell, 0, 0.05).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert_eq!(debt.rate.len(), 1);
    assert!(interest(&model, &debt.id) > 0.0, "the rate set charges interest");
}

#[test]
fn a_later_higher_rate_raises_the_interest_and_a_second_step_on_its_month_is_refused() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    let before = interest(&model, &debt.id);
    let from = add_step(&mut model, &mut shell, 3, 0.08).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert_eq!(debt.rate.len(), 2);
    assert!(interest(&model, &debt.id) > before, "a higher later rate charges more");

    let generation = shell.generation();
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::EditRateDraft(RateDraft { from, rate: Some(0.02) }));
    model.apply(&mut shell, HomeDebtsIntent::AddRateStep);
    let problem = model.problem().map(str::to_owned);
    assert!(problem.is_some(), "the screen says why");
    assert!(problem.is_some_and(|p| model.take_said().contains(&p)), "and announces it");
    assert_eq!(shell.generation(), generation, "nothing was committed");
}

#[test]
fn changing_a_later_rate_step_changes_that_step_alone() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    add_step(&mut model, &mut shell, 3, 0.08).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    let before = interest(&model, &debt.id);
    let (first, later) = (debt.rate[0].clone(), debt.rate[1].clone());
    let lower = RateStep { annual_rate: 0.02, ..later.clone() };
    model.apply(&mut shell, HomeDebtsIntent::ChangeRateStep(later, lower.clone()));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert_eq!(debt.rate, vec![first, lower]);
    assert!(interest(&model, &debt.id) < before, "a lower later rate charges less");
}

#[test]
fn removing_a_rate_step_asks_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    add_step(&mut model, &mut shell, 3, 0.08).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    let with_step = interest(&model, &debt.id);
    let later = debt.rate[1].clone();
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::AskRemoveRateStep(later.clone()));
    let removal = model.removal().cloned().expect("the question is asked");
    assert!(
        removal.changes.iter().any(|c| c.contains("4%")),
        "it names the rate that runs on in its place: {:?}",
        removal.changes
    );
    assert_eq!(shell.generation(), generation, "asking changed nothing");
    model.apply(&mut shell, HomeDebtsIntent::CancelRemove);
    assert!(model.removal().is_none() && model.step_removal().is_none());
    assert_eq!(shown_debt(&mut model, &mut shell).expect("a debt is shown").rate.len(), 2, "keeping it keeps it");

    model.apply(&mut shell, HomeDebtsIntent::AskRemoveRateStep(later.clone()));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmRemove);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert!(!debt.rate.contains(&later) && debt.rate.len() == 1, "the confirm removes the step: {:?}", debt.rate);
    assert_eq!(model.debts().len(), 1, "and not the debt");
    assert!(interest(&model, &debt.id) < with_step, "without the higher step, less interest");
}

#[test]
fn a_rate_steps_remove_button_is_reached_by_keyboard_and_escape_from_its_question_gives_it_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let household = uk_household()?;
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
            ],
            "repayment": { "Term": { "ends": { "year": year + 5, "month": 1 } } },
            "secured_on": null,
        },
    });
    let added = shell.borrow_mut().model.command(ADD_LIABILITY, debt);
    assert!(added.is_ok(), "{added:?}");
    window.idle(3);
    let reached = tab_to(&mut window, "Car loan:");
    assert!(focused_name(&window).starts_with("Car loan:"), "Tab reaches the debt: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Add the rate step").is_some(), "the debt's rate steps are shown");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let reached = tab_to(&mut window, "Remove the rate of 7%");
    assert!(focused_name(&window).starts_with("Remove the rate of 7%"), "Tab reaches the step's remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the question too");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps the step and closes the question");
    assert!(focused_name(&window).starts_with("Remove the rate of 7%"), "after Escape: {}", focused_name(&window));
    let reached = tab_to(&mut window, "Add the rate step");
    assert!(focused_name(&window).starts_with("Add the rate step"), "Tab reaches the add button: {reached:?}");
    Ok(())
}

#[test]
fn removing_the_first_rate_step_lets_the_next_apply_from_the_start() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    add_step(&mut model, &mut shell, 3, 0.08).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    let with_both = interest(&model, &debt.id);
    let first = debt.rate.iter().min_by_key(|s| s.from).cloned().expect("a first step");
    model.apply(&mut shell, HomeDebtsIntent::AskRemoveRateStep(first.clone()));
    let removal = model.removal().cloned().expect("the question is asked");
    assert!(
        removal.changes.iter().any(|c| c.contains("8%")),
        "it names the rate that applies from the start: {:?}",
        removal.changes
    );
    model.apply(&mut shell, HomeDebtsIntent::ConfirmRemove);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    assert!(debt.rate.len() == 1 && !debt.rate.contains(&first), "{:?}", debt.rate);
    let left = interest(&model, &debt.id);
    assert!(left > 0.0, "the debt still charges interest");
    assert!(left > with_both, "the higher rate now applies from the start, so more is charged");
}

#[test]
fn a_rate_step_moved_onto_a_taken_month_is_refused_and_its_fields_show_the_step_in_force() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    add_mortgage(&mut model, &mut shell, 100_000.0).expect("the debt is added");
    let taken = add_step(&mut model, &mut shell, 1, 0.07).expect("the step is added");
    add_step(&mut model, &mut shell, 3, 0.09).expect("the step is added");
    let debt = shown_debt(&mut model, &mut shell).expect("a debt is shown");
    let last = debt.rate.iter().max_by_key(|s| s.from).cloned().expect("a last step");
    let (generation, revision) = (shell.generation(), model.revision());
    model.apply(&mut shell, HomeDebtsIntent::ChangeRateStep(last.clone(), RateStep { from: taken, ..last }));
    assert!(model.problem().is_some(), "the screen says why");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert_ne!(model.revision(), revision, "the fields show the step in force again, not the month refused");
}

#[test]
fn a_lowest_yearly_growth_above_the_highest_is_refused_before_it_is_sent() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let home = model.selected_property().cloned().expect("the sample's home is shown");
    let generation = shell.generation();
    let growth = Growth::Inflation { floor: Some(0.05), cap: Some(0.02) };
    model.apply(&mut shell, HomeDebtsIntent::UpdateProperty(PropertyItem { growth, ..home }));
    assert!(model.problem().is_some(), "the screen says why");
    assert_eq!(shell.generation(), generation, "nothing was sent");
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
    let heading = "Amount, in the money of the month recorded";
    for text in std::iter::once(heading).chain(amounts.iter().map(String::as_str)) {
        let painted: Vec<_> = window.texts().iter().filter(|t| t.text == text).collect();
        assert!(!painted.is_empty(), "{text} is painted");
        for t in painted {
            assert!(!t.elided && t.clip.contains_rect(t.rect), "{text} is painted in full: {t:?}");
        }
    }
    Ok(())
}
