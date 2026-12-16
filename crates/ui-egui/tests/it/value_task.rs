//! The Home and debts hub's "Record a value or balance" task (docs/ui-style-guide.md §4, #479): its tile, its task
//! screen, the property or debt it belongs to, and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::income::{control_names, shared_names};
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::facts::{ADD_LIABILITY, UPDATE_LIABILITY};
use retirecraft_ops::sample;
use retirecraft_ui::format::month_text;
use retirecraft_ui::screens::common::{commit, read_household};
use retirecraft_ui::screens::data::PropertyItem;
use retirecraft_ui::screens::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item};
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::screens::value_task::{ValueEntry, ValueField, ValueIntent};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use serde_json::json;

/// The tile's title, which its button is named by.
const TILE: &str = "Record a value or balance";
/// The heading of the task the tile opens.
const HEADING: &str = "Home and debts: record a value or balance";
/// The sample's one property, and its id.
const HOME: &str = "Family home";
const HOME_ID: &str = "home";
/// The debt the tests add, and its id.
const LOAN: &str = "Car loan";
const LOAN_ID: &str = "loan";

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> HomeDebtsModel {
    let mut model = HomeDebtsModel::default();
    model.refresh(shell);
    model
}

/// Adds a debt named `name` to the England sample, as the CLI would, with one balance recorded.
fn add_debt(shell: &mut ShellModel, id: &str, name: &str) -> Got<()> {
    let model = model_of(shell);
    let reading = model.reading().ok_or("the household is read")?;
    let person = reading.household.people.first().map(|p| p.id.clone()).ok_or("a person")?;
    let as_of = reading.household.as_of;
    let debt = json!({
        "household": UK,
        "liability": {
            "id": id, "name": name, "kind": "Loan", "owners": [[person, 1.0]],
            "observations": [{ "as_of": as_of, "balance": 20000.0 }],
            "rate": [{ "from": as_of, "annual_rate": 0.05 }],
            "repayment": { "Term": { "ends": { "year": as_of.year + 5, "month": 1 } } },
            "secured_on": null,
        },
    });
    shell.command(ADD_LIABILITY, debt)?;
    Ok(())
}

/// The sample's home, as read now.
fn home(shell: &mut ShellModel) -> Got<PropertyItem> {
    Ok(model_of(shell).properties().iter().find(|p| p.id == HOME_ID).cloned().ok_or("the sample's home")?)
}

/// A month a year after the latest the home has a value for: one it has none for.
fn unrecorded_month(shell: &mut ShellModel) -> Got<Month> {
    let latest = home(shell)?.latest().map(|o| o.as_of).ok_or("a recorded value")?;
    Ok(Month { year: latest.year + 1, month: latest.month })
}

/// Whether the task screen is open.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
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

/// The value of the field named `label`, as a screen reader hears it.
fn field_value(window: &Fixture, label: &str) -> String {
    let tree = window.tree();
    window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default()
}

/// `month` as a month field takes it typed.
fn typed(month: Month) -> String {
    format!("{:04}-{:02}", month.year, month.month)
}

/// Opens the task in `model`, on `item`, with `entry` typed.
fn opened_on(model: &mut HomeDebtsModel, shell: &mut ShellModel, item: Item, entry: ValueEntry) {
    model.apply(shell, ValueIntent::Open.into());
    model.apply(shell, ValueIntent::Choose(item).into());
    model.apply(shell, ValueIntent::Edit(entry).into());
}

#[test]
fn a_value_recorded_by_keyboard_in_its_task_returns_to_the_hub_with_the_focus_on_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let before = home(&mut shell.borrow_mut().model)?;
    let month = unrecorded_month(&mut shell.borrow_mut().model)?;
    assert!(window.by_label(TILE).is_some() && !task_open(&window), "the hub offers the tile");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Add a property").is_none(), "the task takes the hub's place");
    assert_eq!(shell.borrow().model.view(), View::HomeAndDebts, "in the same menu entry");
    // The household's one property is the only one it can be: the task starts on it, its values listed.
    let latest = before.latest().map(|o| month_text(o.as_of)).ok_or("a recorded value")?;
    assert!(shown(&window).contains(&latest), "the task lists the home's values: {:?}", shown(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    type_into(&mut window, "Month recorded", &typed(month));
    type_into(&mut window, "Value to record", "412000");
    let reached = tab_to(&mut window, "Record the value");
    assert!(focused_name(&window).starts_with("Record the value"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.starts_with("Recorded a value") && s.contains(HOME)), "{said:?}");
    let after = home(&mut shell.borrow_mut().model)?;
    let new = after.observations.iter().find(|o| o.as_of == month).ok_or("the month typed is recorded")?;
    assert!((new.value - 412_000.0).abs() < 0.01, "with the value typed: {new:?}");
    assert_eq!(after.observations.len(), before.observations.len() + 1, "one value beside those there were");
    assert!(shell.borrow().model.unsaved(), "the change waits to be saved");
    Ok(())
}

#[test]
fn a_debt_s_balance_is_recorded_through_its_own_command_and_no_property_changes() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let before = home(&mut shell)?;
    let month = unrecorded_month(&mut shell)?;
    let mut model = model_of(&mut shell);
    opened_on(
        &mut model,
        &mut shell,
        Item::Debt(LOAN_ID.to_owned()),
        ValueEntry { as_of: Some(month), amount: Some(18_500.0) },
    );
    model.take_said();
    model.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(model.value_task().is_none(), "recorded: {:?}", model.value_task().map(|t| &t.problems));
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Recorded a balance") && s.contains(LOAN)), "{said:?}");
    let model = model_of(&mut shell);
    let debt = model.debts().iter().find(|d| d.id == LOAN_ID).ok_or("the debt")?;
    let new = debt.observations.iter().find(|o| o.as_of == month).ok_or("the month typed is recorded")?;
    assert!((new.balance - 18_500.0).abs() < 0.01, "with the balance typed: {new:?}");
    assert_eq!(home(&mut shell)?, before, "the home is as it was");
    Ok(())
}

#[test]
fn with_a_property_and_a_debt_none_is_chosen_and_a_confirm_is_refused_beside_each_part_with_nothing_made_up() -> Got<()>
{
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let (mut window, shell) = window_over(shell, View::HomeAndDebts);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    let items = model_of(&mut shell.borrow_mut().model).value_items();
    assert!(items.iter().any(|i| i.name == HOME) && items.iter().any(|i| i.name == LOAN), "both are offered");
    assert!(items.iter().any(|i| i.name == LOAN && i.detail.starts_with("Loan")), "a debt with its kind: {items:?}");
    assert!(items.iter().any(|i| i.name == HOME && i.detail.starts_with("Main home")), "a property too: {items:?}");
    let said = said_after(&mut window, 4, |window| {
        let _ = press(window, "Record the value or balance");
    });
    let pick = "Choose the property or debt to record on.";
    assert!(shown(&window).iter().any(|t| t == pick), "the item is asked for: {:?}", shown(&window));
    assert!(said.iter().any(|s| s == pick), "and that is announced: {said:?}");
    press(&mut window, LOAN)?;
    let (month, balance) = ("Month recorded", "Balance to record");
    let empty = |window: &Fixture, label: &str| !field_value(window, label).chars().any(|c| c.is_ascii_digit());
    assert!(empty(&window, month) && empty(&window, balance), "the month and the balance start empty");
    press(&mut window, "Record the balance")?;
    let (no_month, no_balance) = ("Choose the month to record.", "Type the balance to record.");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t == no_month) && lines.iter().any(|t| t == no_balance), "beside each: {lines:?}");
    assert!(task_open(&window), "the task stays open");
    type_into(&mut window, balance, "250");
    press(&mut window, "Record the balance")?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t == no_month), "the month is still asked for: {lines:?}");
    assert!(!lines.iter().any(|t| t == no_balance), "the balance typed is no longer: {lines:?}");
    assert!(empty(&window, month), "and no month was made up");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was recorded");
    Ok(())
}

#[test]
fn cancel_and_escape_close_at_once_with_nothing_typed_and_ask_first_after_typing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Value to record", "250");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape after typing asks first");
    press(&mut window, "Keep editing")?;
    assert!(task_open(&window), "Keep editing keeps the task");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was recorded");
    Ok(())
}

#[test]
fn choosing_another_item_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let (mut window, shell) = window_over(shell, View::HomeAndDebts);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Value to record", "250");
    press(&mut window, LOAN)?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert!(focused_name(&window).starts_with(HOME), "the choice made keeps the focus: {}", focused_name(&window));
    assert!(window.by_label(&format!("New value for {HOME}")).is_some(), "and the task stays on it");
    press(&mut window, LOAN)?;
    press(&mut window, "Discard")?;
    assert!(window.by_label(&format!("New balance for {LOAN}")).is_some(), "Discard moves to the debt");
    assert!(!field_value(&window, "Balance to record").contains("250"), "with nothing typed for it");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was recorded");
    Ok(())
}

#[test]
fn a_month_that_has_an_amount_is_given_the_new_one_in_its_place_and_the_task_says_so_first() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let before = home(&mut shell)?;
    let latest = before.latest().cloned().ok_or("a recorded value")?;
    let mut model = model_of(&mut shell);
    let entry = ValueEntry { as_of: Some(latest.as_of), amount: Some(latest.value + 1_000.0) };
    opened_on(&mut model, &mut shell, Item::Property(HOME_ID.to_owned()), entry);
    model.take_said();
    model.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(model.value_task().is_none(), "recorded: {:?}", model.value_task().map(|t| &t.problems));
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Replaced the value")), "the announcement says it replaced: {said:?}");
    let after = home(&mut shell)?;
    assert_eq!(after.observations.len(), before.observations.len(), "no second value for the month");
    let now = after.observations.iter().find(|o| o.as_of == latest.as_of).ok_or("the month")?;
    assert!(now.value > latest.value, "the month holds the new value: {now:?}");

    // A debt's balance for a month that has one is replaced the same way.
    let debt = model.debts().iter().find(|d| d.id == LOAN_ID).cloned().ok_or("the debt")?;
    let held = debt.latest().cloned().ok_or("a recorded balance")?;
    let entry = ValueEntry { as_of: Some(held.as_of), amount: Some(held.balance / 2.0) };
    opened_on(&mut model, &mut shell, Item::Debt(LOAN_ID.to_owned()), entry);
    model.take_said();
    model.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(model.take_said().iter().any(|s| s.starts_with("Replaced the balance")), "said for a debt too");

    // In the window, the month typed is said to have an amount before the confirm.
    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Month recorded", &typed(latest.as_of));
    let line = format!("{} already has a value recorded: recording replaces it.", month_text(latest.as_of));
    assert!(shown(&window).contains(&line), "the task says so: {:?}", shown(&window));
    Ok(())
}

#[test]
fn the_item_removed_elsewhere_closes_the_task_and_other_changes_leave_it_open() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let month = unrecorded_month(&mut shell)?;
    let mut task = model_of(&mut shell);
    let typed = ValueEntry { amount: Some(10.0), ..ValueEntry::default() };
    opened_on(&mut task, &mut shell, Item::Debt(LOAN_ID.to_owned()), typed);
    // Another view renames the debt, records a balance on it and a value on the home, as an undo or the automation
    // interface might.
    let mut elsewhere = model_of(&mut shell);
    // The rename goes through `update_liability` on the shell's command path, as the hub's old inline details sent it
    // (#481).
    let debt = elsewhere.debts().iter().find(|d| d.id == LOAN_ID).cloned().ok_or("the debt")?;
    let renamed = retirecraft_ui::screens::data::DebtItem { name: "Renamed elsewhere".to_owned(), ..debt };
    let reading = read_household(&shell).map_err(|e| e.to_string())?;
    let request = json!({ "household": UK, "liability": renamed });
    commit(&mut shell, Some(&reading), UPDATE_LIABILITY, request, "Changed elsewhere.")?;
    let entry = ValueEntry { as_of: Some(month), amount: Some(77.0) };
    opened_on(&mut elsewhere, &mut shell, Item::Debt(LOAN_ID.to_owned()), entry.clone());
    elsewhere.apply(&mut shell, ValueIntent::Confirm.into());
    opened_on(&mut elsewhere, &mut shell, Item::Property(HOME_ID.to_owned()), entry);
    elsewhere.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(elsewhere.value_task().is_none(), "{:?}", elsewhere.value_task().map(|t| &t.problems));
    task.take_said();
    task.refresh(&mut shell);
    assert!(task.value_task().is_some(), "a change elsewhere leaves it open: {:?}", task.take_said());
    let item = Item::Debt(LOAN_ID.to_owned());
    assert_eq!(task.value_item_name(&item), "Renamed elsewhere", "with its new name");
    let recorded = task.value_recorded(&item).ok_or("the debt's balances")?;
    assert!(recorded.iter().any(|r| r.as_of == month), "and its list has the balance recorded elsewhere");
    assert_eq!(task.value_task().and_then(|t| t.entry.amount), Some(10.0), "what was typed is kept");

    // A removal elsewhere of the other item leaves it open; of its own closes it, and says so.
    elsewhere.apply(&mut shell, HomeDebtsIntent::AskRemove(Item::Property(HOME_ID.to_owned())));
    elsewhere.apply(&mut shell, HomeDebtsIntent::ConfirmRemove);
    task.refresh(&mut shell);
    assert!(task.value_task().is_some(), "the property's removal leaves it open");
    elsewhere.apply(&mut shell, HomeDebtsIntent::AskRemove(item));
    elsewhere.apply(&mut shell, HomeDebtsIntent::ConfirmRemove);
    task.take_said();
    task.refresh(&mut shell);
    assert!(task.value_task().is_none(), "its own debt's removal closes it");
    let said = task.take_said();
    let closed = "This debt was removed elsewhere, so its task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_records_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let other = {
        let model = &shell.borrow().model;
        let first = model.scenario().map(str::to_owned).ok_or("a plan")?;
        let reading = retirecraft_ui::screens::common::read_household(model).map_err(|e| e.to_string())?;
        reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first).ok_or("another plan")?
    };
    open_task(&mut window);
    type_into(&mut window, "Value to record", "250");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));

    open_task(&mut window);
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "turning what-if on closes it too");
    assert!(said.iter().any(|s| s == "What-if was switched on, so the task was closed."), "{said:?}");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(false));
    window.idle(4);
    assert!(!shell.borrow().model.unsaved(), "nothing was recorded at all");
    Ok(())
}

#[test]
fn with_no_property_or_debt_the_tile_needs_one_first_and_its_task_links_to_adding_one() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let status = model_of(&mut shell).value_tile_status();
    assert!(matches!(&status, TileStatus::Needs(line) if line == "Needs a property or debt first"), "{status:?}");

    let (mut window, shell) = window_over(shell, View::HomeAndDebts);
    assert!(shown(&window).iter().any(|t| t == "Needs a property or debt first"), "the tile is offered, and says so");
    open_task(&mut window);
    assert!(task_open(&window), "the task opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen with nothing in it");
    assert!(shown(&window).iter().any(|t| t.contains("no property or debt yet")), "and says why: {:?}", shown(&window));
    let said = said_after(&mut window, 4, |window| {
        let _ = press(window, "Record the value or balance");
    });
    assert!(task_open(&window) && said.iter().any(|s| s.contains("Add one first")), "it refuses: {said:?}");
    press(&mut window, "Add or change a property")?;
    assert!(!task_open(&window), "the link leaves the task");
    let heading = "Home and debts: add or change a property";
    assert_eq!(focused_name(&window), heading, "for the property task, its heading focused");
    press(&mut window, "Cancel")?;

    open_task(&mut window);
    press(&mut window, "Add or change a debt")?;
    assert!(!task_open(&window), "the debt link leaves the task too");
    let heading = "Home and debts: add or change a debt";
    assert_eq!(focused_name(&window), heading, "for the debt task (#478), its heading focused");
    assert!(window.by_label("New debt").is_some(), "on a new debt: {:?}", shown(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn the_tile_counts_every_value_and_balance_recorded_and_the_count_grows_with_one_more() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let recorded = |shell: &mut ShellModel| {
        let model = model_of(shell);
        let values: usize = model.properties().iter().map(|p| p.observations.len()).sum();
        values + model.debts().iter().map(|d| d.observations.len()).sum::<usize>()
    };
    let status = model_of(&mut shell).value_tile_status();
    let TileStatus::Count(said) = &status else { return Err(format!("{status:?} counts").into()) };
    assert!(said.contains(&recorded(&mut shell).to_string()), "the tile counts both: {said}");
    let month = unrecorded_month(&mut shell)?;
    let mut model = model_of(&mut shell);
    let entry = ValueEntry { as_of: Some(month), amount: Some(10.0) };
    opened_on(&mut model, &mut shell, Item::Debt(LOAN_ID.to_owned()), entry);
    model.apply(&mut shell, ValueIntent::Confirm.into());
    let status = model_of(&mut shell).value_tile_status();
    let TileStatus::Count(now) = &status else { return Err(format!("{status:?} counts").into()) };
    assert!(now.contains(&recorded(&mut shell).to_string()) && now != said, "and moves with them: {said} then {now}");
    Ok(())
}

#[test]
fn items_sharing_a_name_are_told_apart_in_the_question_the_list_and_the_announcement() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // A debt named as the home, and two debts of one name.
    add_debt(&mut shell, "secured", HOME)?;
    add_debt(&mut shell, "first", LOAN)?;
    add_debt(&mut shell, "second", LOAN)?;
    let model = model_of(&mut shell);
    let names: Vec<String> = model.value_items().into_iter().map(|i| i.name).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "no two choices share a name: {names:?}");
    assert_eq!(names.iter().filter(|n| n.starts_with(LOAN)).count(), 2, "both loans are offered: {names:?}");
    let second = Item::Debt("second".to_owned());
    let name = model.value_item_name(&second);
    assert!(name.starts_with(LOAN) && name != LOAN, "the second loan is named apart: {name}");
    let month = unrecorded_month(&mut shell)?;
    let mut model = model_of(&mut shell);
    opened_on(&mut model, &mut shell, second, ValueEntry { as_of: Some(month), amount: Some(10.0) });
    model.take_said();
    model.apply(&mut shell, ValueIntent::Confirm.into());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains(&format!("on {name}."))), "the announcement names it apart: {said:?}");

    let (mut window, _shell) = window_over(shell, View::HomeAndDebts);
    open_task(&mut window);
    press(&mut window, &name)?;
    let heading = format!("Recorded balances of {name}, in the money of each month");
    assert!(window.by_label(&heading).is_some(), "the list names it apart: {:?}", shown(&window));
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    Ok(())
}

#[test]
fn a_link_to_the_property_task_keeps_a_value_task_with_something_typed_and_replaces_one_without() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let mut model = model_of(&mut shell);
    let typed = ValueEntry { amount: Some(250.0), ..ValueEntry::default() };
    opened_on(&mut model, &mut shell, Item::Property(HOME_ID.to_owned()), typed);
    model.take_said();
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    assert_eq!(model.value_task().and_then(|t| t.entry.amount), Some(250.0), "what was typed is kept");
    assert!(model.property_task().is_none(), "and nothing is opened over it");
    let why = model.value_task().and_then(|t| t.kept.clone()).ok_or("it says why at the top of the task")?;
    assert!(model.take_said().contains(&why), "and in the live region");
    // Another item chosen empties the fields, so the note about what was typed goes too.
    model.apply(&mut shell, ValueIntent::Choose(Item::Debt(LOAN_ID.to_owned())).into());
    let task = model.value_task();
    assert!(task.is_some_and(|t| t.kept.is_none() && !t.changed()), "nothing typed is said to be kept: {task:?}");

    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    assert!(model.value_task().is_none() && model.property_task().is_some(), "with nothing typed the link opens it");
    Ok(())
}

#[test]
fn opening_and_closing_the_task_clear_the_hub_s_last_problem() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    // The hub's removal preview refuses a debt that is not there: a problem the hub shows. The hub's inline record
    // form, which this test refused before, is gone (#481).
    let refuse = |model: &mut HomeDebtsModel, shell: &mut ShellModel| {
        model.apply(shell, HomeDebtsIntent::AskRemove(Item::Debt("none such".to_owned())));
    };
    refuse(&mut model, &mut shell);
    assert!(model.problem().is_some(), "the hub has a problem to show");
    model.apply(&mut shell, ValueIntent::Open.into());
    assert!(model.problem().is_none(), "opening the task clears it");
    refuse(&mut model, &mut shell);
    assert!(model.problem().is_some(), "another is said");
    model.apply(&mut shell, ValueIntent::Close.into());
    assert!(model.problem().is_none(), "closing the task clears it");
    Ok(())
}

#[test]
fn a_refused_item_is_said_as_the_question_s_status_and_goes_once_one_is_chosen() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    add_debt(&mut shell, LOAN_ID, LOAN)?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, ValueIntent::Open.into());
    model.apply(&mut shell, ValueIntent::Confirm.into());
    assert!(model.value_task().is_some_and(|t| t.problem(ValueField::Item).is_some()), "the item is asked for");
    model.apply(&mut shell, ValueIntent::Choose(Item::Property(HOME_ID.to_owned())).into());
    assert!(model.value_task().is_some_and(|t| t.problems.is_empty()), "and no longer once one is chosen");
    Ok(())
}
