//! The Accounts hub's "Record a balance" task (docs/ui-style-guide.md §4, #475): its tile, its task screen, the account
//! it belongs to, and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::income::{control_names, shared_names};
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::sample;
use retirecraft_ui::format::month_text;
use retirecraft_ui::screens::accounts::{AccountsIntent, AccountsModel};
use retirecraft_ui::screens::balance_task::{BalanceEntry, BalanceIntent};
use retirecraft_ui::screens::data::{AccountItem, Role};
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};

/// The tile's title, which its button is named by.
const TILE: &str = "Record a balance";
/// The heading of the task the tile opens.
const HEADING: &str = "Accounts: record a balance";
/// The confirm button.
const CONFIRM: &str = "Record the balance";

/// The screen's model, read over `shell`.
fn model_of(shell: &ShellModel) -> AccountsModel {
    let mut model = AccountsModel::default();
    model.refresh(shell);
    model
}

/// The household's accounts, as read now.
fn accounts(shell: &ShellModel) -> Vec<AccountItem> {
    model_of(shell).accounts().to_vec()
}

/// The household's first account whose role is `role`.
fn with_role(shell: &ShellModel, role: Role) -> Got<AccountItem> {
    accounts(shell).into_iter().find(|a| a.role() == role).ok_or_else(|| format!("an account of role {role:?}").into())
}

/// A month a year after the latest any account of the household has recorded: one no account has a balance for.
fn unrecorded_month(shell: &ShellModel) -> Got<Month> {
    let latest =
        accounts(shell).iter().filter_map(|a| a.latest().map(|o| o.as_of)).max().ok_or("a recorded balance")?;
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

/// `month` as a month field takes it typed.
fn typed(month: Month) -> String {
    format!("{:04}-{:02}", month.year, month.month)
}

/// Opens the task in `model`, on account `id`, with `entry` typed.
fn opened_on(model: &mut AccountsModel, shell: &mut ShellModel, id: &str, entry: BalanceEntry) {
    model.apply(shell, BalanceIntent::Open.into());
    model.apply(shell, BalanceIntent::Choose(id.to_owned()).into());
    model.apply(shell, BalanceIntent::Edit(entry).into());
}

#[test]
fn a_balance_recorded_by_keyboard_in_its_task_returns_to_the_hub_with_the_focus_on_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    let month = unrecorded_month(&shell.borrow().model)?;
    assert!(window.by_label(TILE).is_some() && !task_open(&window), "the hub offers the tile");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert_eq!(shell.borrow().model.view(), View::Accounts, "in the same menu entry");
    press(&mut window, &account.name)?;
    let latest = account.latest().map(|o| month_text(o.as_of)).ok_or("a recorded balance")?;
    assert!(shown(&window).contains(&latest), "the task lists the account's balances: {:?}", shown(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    type_into(&mut window, "Month recorded", &typed(month));
    type_into(&mut window, "Balance to record", "4321");
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.starts_with("Recorded a balance") && s.contains(&account.name)), "{said:?}");
    let after = accounts(&shell.borrow().model);
    let stored = after.iter().find(|a| a.id == account.id).ok_or("the account")?;
    let new = stored.observations.iter().find(|o| o.as_of == month).ok_or("the month typed is recorded")?;
    assert!((new.balance - 4321.0).abs() < 0.01, "with the balance typed: {new:?}");
    assert!(stored.observations.len() > account.observations.len(), "beside the balances there were");
    assert!(shell.borrow().model.unsaved(), "the change waits to be saved");

    open_task(&mut window);
    press(&mut window, &account.name)?;
    assert!(shown(&window).contains(&month_text(month)), "and its list shows it: {:?}", shown(&window));
    Ok(())
}

#[test]
fn a_confirm_with_no_month_or_balance_is_refused_beside_each_and_nothing_is_made_up() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    // The household has more than one account: none is chosen for the user.
    let said = said_after(&mut window, 4, |window| {
        let _ = press(window, CONFIRM);
    });
    let pick = "Choose the account to record a balance on.";
    assert!(shown(&window).iter().any(|t| t == pick), "the account is asked for: {:?}", shown(&window));
    assert!(said.iter().any(|s| s == pick), "and that is announced: {said:?}");
    press(&mut window, &account.name)?;
    let (month, balance) = ("Month recorded", "Balance to record");
    let empty = |window: &Fixture, label: &str| {
        let tree = window.tree();
        let value = window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default();
        !value.chars().any(|c| c.is_ascii_digit())
    };
    assert!(empty(&window, month) && empty(&window, balance), "the month and the balance start empty");
    press(&mut window, CONFIRM)?;
    let (no_month, no_balance) = ("Choose the month of the balance.", "Type the balance to record.");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t == no_month) && lines.iter().any(|t| t == no_balance), "beside each: {lines:?}");
    assert!(task_open(&window), "the task stays open");
    type_into(&mut window, balance, "250");
    press(&mut window, CONFIRM)?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t == no_month), "the month is still asked for: {lines:?}");
    assert!(!lines.iter().any(|t| t == no_balance), "the balance typed is no longer: {lines:?}");
    assert!(empty(&window, month), "and no month was made up");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was recorded");
    Ok(())
}

#[test]
fn cancel_closes_at_once_with_nothing_typed_and_asks_first_after_typing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    open_task(&mut window);
    // Choosing the account is not typing.
    press(&mut window, &account.name)?;
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, &account.name)?;
    type_into(&mut window, "Balance to record", "250");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert!(task_open(&window), "Keep editing keeps the task");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was recorded");
    Ok(())
}

#[test]
fn escape_and_back_close_the_task_asking_first_only_after_typing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    open_task(&mut window);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, &account.name)?;
    type_into(&mut window, "Balance to record", "250");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field after typing asks, as Cancel does");
    press(&mut window, "Keep editing")?;

    window.key(Key::Tab, Modifiers::NONE).idle(1);
    let reached = tab_to(&mut window, "Back to Accounts");
    assert!(focused_name(&window).starts_with("Back to Accounts"), "Tab reaches Back: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Back after typing asks first");
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, "Back to Accounts")?;
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed Back closes at once");
    assert!(!shell.borrow().model.unsaved(), "nothing was recorded");
    Ok(())
}

#[test]
fn choosing_another_account_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let first = with_role(&shell.borrow().model, Role::Cash)?;
    let second = with_role(&shell.borrow().model, Role::Taxable)?;
    open_task(&mut window);
    press(&mut window, &first.name)?;
    type_into(&mut window, "Balance to record", "250");
    press(&mut window, &second.name)?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert!(
        focused_name(&window).starts_with(&first.name),
        "the choice made keeps the focus: {}",
        focused_name(&window)
    );
    let heading = format!("New balance for {}", first.name);
    assert!(window.by_label(&heading).is_some(), "and the task stays on it");
    press(&mut window, &second.name)?;
    press(&mut window, "Discard")?;
    let heading = format!("New balance for {}", second.name);
    assert!(window.by_label(&heading).is_some(), "Discard moves to the account chosen");
    let tree = window.tree();
    let value = window.by_label("Balance to record").and_then(|f| tree.value_of(f.node).map(str::to_owned));
    assert!(!value.unwrap_or_default().contains("250"), "with nothing typed for it");
    assert!(!shell.borrow().model.unsaved(), "nothing was recorded");
    Ok(())
}

#[test]
fn a_taxable_account_s_cost_basis_is_asked_in_an_advanced_fold_and_another_s_is_not() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let taxable = with_role(&shell.borrow().model, Role::Taxable)?;
    let cash = with_role(&shell.borrow().model, Role::Cash)?;
    open_task(&mut window);
    press(&mut window, &cash.name)?;
    let fold = "Advanced: cost basis";
    let has_fold = |window: &Fixture| control_names(window).iter().any(|n| n.starts_with(fold));
    assert!(!has_fold(&window), "cash has no cost basis");
    press(&mut window, &taxable.name)?;
    assert!(has_fold(&window), "a taxable account has: {:?}", control_names(&window));
    assert!(window.by_label("Cost basis to record").is_none(), "folded away at first");
    Ok(())
}

#[test]
fn a_month_that_has_a_balance_is_given_the_new_one_in_its_place_as_record_balance_does() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = with_role(&shell, Role::Cash)?;
    let latest = account.latest().cloned().ok_or("a recorded balance")?;
    let mut model = model_of(&shell);
    let entry = BalanceEntry { as_of: Some(latest.as_of), balance: Some(latest.balance + 1_000.0), cost_basis: None };
    opened_on(&mut model, &mut shell, &account.id, entry);
    model.take_said();
    model.apply(&mut shell, BalanceIntent::Confirm.into());
    assert!(model.balance_task().is_none(), "recorded: {:?}", model.balance_task().map(|t| &t.problems));
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Replaced the balance")), "the announcement says it replaced: {said:?}");
    let stored = accounts(&shell).into_iter().find(|a| a.id == account.id).ok_or("the account")?;
    assert_eq!(stored.observations.len(), account.observations.len(), "no second balance for the month");
    let now = stored.observations.iter().find(|o| o.as_of == latest.as_of).ok_or("the month")?;
    assert!(now.balance > latest.balance, "the month holds the new balance: {now:?}");
    Ok(())
}

#[test]
fn the_account_removed_elsewhere_closes_the_task_and_other_changes_leave_it_open() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = with_role(&shell, Role::Cash)?;
    let other = with_role(&shell, Role::Taxable)?;
    let month = unrecorded_month(&shell)?;
    let mut task = model_of(&shell);
    opened_on(&mut task, &mut shell, &account.id, BalanceEntry { balance: Some(10.0), ..BalanceEntry::default() });
    // Another view renames the account and records a balance on it, as an undo or the automation interface might.
    let mut elsewhere = model_of(&shell);
    let renamed = AccountItem { name: "Renamed elsewhere".to_owned(), ..account.clone() };
    elsewhere.apply(&mut shell, AccountsIntent::Update(renamed));
    let entry = BalanceEntry { as_of: Some(month), balance: Some(77.0), cost_basis: None };
    opened_on(&mut elsewhere, &mut shell, &account.id, entry);
    elsewhere.apply(&mut shell, BalanceIntent::Confirm.into());
    assert!(elsewhere.balance_task().is_none(), "{:?}", elsewhere.balance_task().map(|t| &t.problems));
    task.take_said();
    task.refresh(&shell);
    assert!(task.balance_task().is_some(), "a change elsewhere leaves it open: {:?}", task.take_said());
    let chosen = task.balance_account().ok_or("the account chosen")?;
    assert_eq!(chosen.name, "Renamed elsewhere", "with its new name");
    assert!(chosen.observations.iter().any(|o| o.as_of == month), "and its list has the balance recorded elsewhere");
    let entry = task.balance_task().map(|t| t.entry.clone());
    assert_eq!(entry.and_then(|e| e.balance), Some(10.0), "what was typed is kept");

    // A removal elsewhere of another account leaves it open; of its own closes it, and says so.
    elsewhere.apply(&mut shell, AccountsIntent::AskRemove(other.id.clone()));
    elsewhere.apply(&mut shell, AccountsIntent::ConfirmRemove);
    task.refresh(&shell);
    assert!(task.balance_task().is_some(), "another account's removal leaves it open");
    elsewhere.apply(&mut shell, AccountsIntent::AskRemove(account.id.clone()));
    elsewhere.apply(&mut shell, AccountsIntent::ConfirmRemove);
    task.take_said();
    task.refresh(&shell);
    assert!(task.balance_task().is_none(), "its own account's removal closes it");
    let said = task.take_said();
    let closed = "This account was removed elsewhere, so its task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    assert!(said.iter().all(|s| !s.contains(&account.id)), "with no id said: {said:?}");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_records_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    let other = {
        let model = &shell.borrow().model;
        let first = model.scenario().map(str::to_owned).ok_or("a plan")?;
        let reading = retirecraft_ui::screens::common::read_household(model).map_err(|e| e.to_string())?;
        reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first).ok_or("another plan")?
    };
    open_task(&mut window);
    press(&mut window, &account.name)?;
    type_into(&mut window, "Balance to record", "250");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, &account.name)?;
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
fn with_no_account_the_tile_needs_one_first_and_its_task_links_to_the_account_task() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let mut model = model_of(&shell);
    let TileStatus::Count(before) = model.balance_tile_status() else { return Err("the sample has balances".into()) };
    for account in accounts(&shell) {
        model.apply(&mut shell, AccountsIntent::AskRemove(account.id.clone()));
        model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    }
    let status = model_of(&shell).balance_tile_status();
    assert!(matches!(&status, TileStatus::Needs(line) if line == "Needs an account first"), "{status:?} ({before})");

    let (mut window, _shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    assert!(task_open(&window), "the task opens");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.contains("no account yet")), "and says why it can't be done: {lines:?}");
    let said = said_after(&mut window, 4, |window| {
        let _ = press(window, CONFIRM);
    });
    assert!(task_open(&window) && said.iter().any(|s| s.contains("Add an account first")), "it refuses: {said:?}");
    press(&mut window, "Add or change an account")?;
    assert!(!task_open(&window), "the link leaves the task");
    let heading = "Accounts: add or change an account";
    assert_eq!(focused_name(&window), heading, "for the account task, its heading focused");
    Ok(())
}

#[test]
fn the_tile_counts_every_balance_recorded_and_the_count_grows_with_one_more() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let recorded = |shell: &ShellModel| accounts(shell).iter().map(|a| a.observations.len()).sum::<usize>();
    let status = model_of(&shell).balance_tile_status();
    let TileStatus::Count(said) = &status else { return Err(format!("{status:?} counts").into()) };
    assert!(said.contains(&recorded(&shell).to_string()), "the tile counts them: {said}");
    let account = with_role(&shell, Role::Cash)?;
    let month = unrecorded_month(&shell)?;
    let mut model = model_of(&shell);
    let entry = BalanceEntry { as_of: Some(month), balance: Some(10.0), cost_basis: None };
    opened_on(&mut model, &mut shell, &account.id, entry);
    model.apply(&mut shell, BalanceIntent::Confirm.into());
    let status = model_of(&shell).balance_tile_status();
    let TileStatus::Count(now) = &status else { return Err(format!("{status:?} counts").into()) };
    assert!(now.contains(&recorded(&shell).to_string()) && now != said, "and moves with them: {said} then {now}");
    Ok(())
}

#[test]
fn two_accounts_of_one_name_are_told_apart_in_the_question_the_list_and_the_announcement() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let [first, second] = [Role::Cash, Role::Taxable].map(|role| with_role(&shell, role));
    let (first, second) = (first?, second?);
    let mut model = model_of(&shell);
    model.apply(&mut shell, AccountsIntent::Update(AccountItem { name: "Pot".to_owned(), ..first }));
    model.apply(&mut shell, AccountsIntent::Update(AccountItem { name: "Pot".to_owned(), ..second.clone() }));
    let names: Vec<String> = model_of(&shell).balance_items().into_iter().map(|i| i.name).collect();
    let pots: Vec<&String> = names.iter().filter(|n| n.starts_with("Pot")).collect();
    assert_eq!(pots.len(), 2, "both are offered: {names:?}");
    assert!(pots[0] != pots[1], "under names of their own: {pots:?}");
    let month = unrecorded_month(&shell)?;
    let mut model = model_of(&shell);
    let entry = BalanceEntry { as_of: Some(month), balance: Some(10.0), cost_basis: None };
    opened_on(&mut model, &mut shell, &second.id, entry);
    let name = model.balance_items().into_iter().find(|i| i.key == second.id).map(|i| i.name).ok_or("the second")?;
    model.take_said();
    model.apply(&mut shell, BalanceIntent::Confirm.into());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains(&format!("on {name}."))), "the announcement names it apart: {said:?}");

    let (mut window, _shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    press(&mut window, &name)?;
    let heading = format!("Recorded balances of {name}, in the money of each month");
    assert!(window.by_label(&heading).is_some(), "the list names it apart: {:?}", shown(&window));
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    Ok(())
}

#[test]
fn a_link_to_the_account_task_keeps_a_balance_task_with_something_typed_and_replaces_one_without() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = with_role(&shell, Role::Cash)?;
    let mut model = model_of(&shell);
    // "Add an account" pressed on another screen, while 250 is typed here (#491 review).
    opened_on(&mut model, &mut shell, &account.id, BalanceEntry { balance: Some(250.0), ..BalanceEntry::default() });
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let kept = model.balance_task().and_then(|t| t.entry.balance);
    assert_eq!(kept, Some(250.0), "what was typed is kept");
    assert!(model.task().is_none(), "and nothing is opened over it");
    assert!(model.balance_task().is_some_and(|t| t.kept.is_some()), "and it says why");
    // Another account chosen empties the fields, so the note about what was typed goes too.
    let other = accounts(&shell).into_iter().find(|a| a.id != account.id).ok_or("a second account")?;
    model.apply(&mut shell, BalanceIntent::Choose(other.id).into());
    let task = model.balance_task();
    assert!(task.is_some_and(|t| t.kept.is_none() && !t.changed()), "nothing typed is said to be kept: {task:?}");

    model.apply(&mut shell, BalanceIntent::Close.into());
    opened_on(&mut model, &mut shell, &account.id, BalanceEntry::default());
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    assert!(model.balance_task().is_none() && model.task().is_some(), "with nothing typed the link opens its task");
    Ok(())
}

#[test]
fn a_cost_basis_typed_in_its_fold_is_recorded_with_the_balance() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let taxable = with_role(&shell.borrow().model, Role::Taxable)?;
    let month = unrecorded_month(&shell.borrow().model)?;
    open_task(&mut window);
    press(&mut window, &taxable.name)?;
    press(&mut window, "Advanced: cost basis")?;
    assert!(window.by_label("Cost basis to record").is_some(), "the fold opens on the cost basis");
    type_into(&mut window, "Month recorded", &typed(month));
    type_into(&mut window, "Balance to record", "5000");
    type_into(&mut window, "Cost basis to record", "3000");
    press(&mut window, CONFIRM)?;
    assert!(!task_open(&window), "the task closes: {:?}", shown(&window));
    let stored = accounts(&shell.borrow().model).into_iter().find(|a| a.id == taxable.id).ok_or("the account")?;
    let new = stored.observations.iter().find(|o| o.as_of == month).ok_or("the month typed is recorded")?;
    let basis = new.cost_basis.ok_or("with a cost basis")?;
    assert!((basis - 3000.0).abs() < 0.01 && basis < new.balance, "the basis typed, beside the balance: {new:?}");
    Ok(())
}

#[test]
fn a_cost_basis_typed_for_an_account_no_longer_taxable_is_said_not_dropped_silently() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let taxable = with_role(&shell, Role::Taxable)?;
    let month = unrecorded_month(&shell)?;
    let mut model = model_of(&shell);
    let entry = BalanceEntry { as_of: Some(month), balance: Some(10.0), cost_basis: Some(5.0) };
    opened_on(&mut model, &mut shell, &taxable.id, entry);
    // Its kind changed elsewhere, as the automation interface may: a cash account takes no cost basis.
    let mut elsewhere = model_of(&shell);
    let cash = with_role(&shell, Role::Cash)?;
    let changed = AccountItem { kind: cash.kind, role: cash.role, pack: cash.pack, ..taxable.clone() };
    elsewhere.apply(&mut shell, AccountsIntent::Update(changed));
    assert!(elsewhere.problem().is_none(), "the kind changes: {:?}", elsewhere.problem());
    model.take_said();
    model.apply(&mut shell, BalanceIntent::Confirm.into());
    assert!(model.balance_task().is_none(), "the balance is recorded: {:?}", model.balance_task().map(|t| &t.problems));
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("cost basis typed was not recorded")), "and that says so: {said:?}");
    let stored = accounts(&shell).into_iter().find(|a| a.id == taxable.id).ok_or("the account")?;
    let new = stored.observations.iter().find(|o| o.as_of == month).ok_or("the month")?;
    assert!(new.cost_basis.is_none(), "with no basis: {new:?}");
    Ok(())
}

#[test]
fn a_link_from_another_screen_lands_on_a_typed_balance_task_with_its_heading_focused_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let account = with_role(&shell.borrow().model, Role::Cash)?;
    open_task(&mut window);
    press(&mut window, &account.name)?;
    type_into(&mut window, "Balance to record", "250");
    shell.borrow_mut().model.apply(Intent::Show(View::Income));
    window.idle(4);
    // "Add an account" pressed on another screen (#491 review).
    let said = said_after(&mut window, 6, |window| {
        shell.borrow_mut().model.ask_form(retirecraft_ui::screens::needs::AddForm::Account);
        window.idle(4);
    });
    assert!(task_open(&window), "the balance task is kept: {:?}", shown(&window));
    assert_eq!(focused_name(&window), HEADING, "with the focus on its heading");
    let why =
        "Record a balance is still open with what was typed: record the balance or cancel it, then add the account.";
    assert!(said.iter().any(|s| s == why), "the live region says why the account task did not open: {said:?}");
    assert!(shown(&window).iter().any(|t| t == why), "and so does the task: {:?}", shown(&window));
    Ok(())
}
