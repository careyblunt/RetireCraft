//! The Accounts hub's "Add or change an account" task (docs/ui-style-guide.md §4, #474): its tile, its task screen, and
//! what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{
    Got, add_form_takes_the_focus, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over,
};
use crate::income::{control_names, shared_names};
use crate::uk::measured_window;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_money::Style;
use retirecraft_ops::{call, households, sample};
use retirecraft_ui::format::money;
use retirecraft_ui::screens::accounts::{AccountField, AccountsIntent, AccountsModel, BalanceDraft, Holding};
use retirecraft_ui::screens::accounts_view::AccountsScreen;
use retirecraft_ui::screens::data::Allocation;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The tile's title, which its button is named by.
pub const TILE: &str = "Add or change an account";
/// The heading of the task the tile opens.
pub const HEADING: &str = "Accounts: add or change an account";

/// The screen's model, read over `shell`.
pub fn model_of(shell: &ShellModel) -> AccountsModel {
    let mut model = AccountsModel::default();
    model.refresh(shell);
    model
}

/// The window over the built-in sample `id`, showing Accounts.
fn sample_window(id: &str) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, model) = sample_shell(id)?;
    let (window, shell) = window_over(model, View::Accounts);
    Ok((dir, window, shell))
}

/// Tabs to the tile's button and presses Enter, opening the task.
pub fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the task screen is open: its confirm button, for a new account or a chosen one, is on the screen.
pub fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// The value of the field named `label`, as a screen reader hears it.
pub fn field_value(window: &Fixture, label: &str) -> String {
    let tree = window.tree();
    window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default()
}

/// Types `text` into the field named `label`, by keyboard, and commits it.
pub fn type_into(window: &mut Fixture, label: &str, text: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// Clicks the control named `label`.
pub fn press(window: &mut Fixture, label: &str) -> Got<()> {
    let found = window.by_label(label).ok_or_else(|| format!("{label} is on the screen"))?;
    window.click(&found).idle(4);
    Ok(())
}

/// The texts the window shows.
pub fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The household's workplace pension: the account each plan contributes to.
fn pension(shell: &ShellModel) -> Got<(String, String)> {
    let model = model_of(shell);
    let found = model.accounts().iter().find(|a| a.kind == "uk.dc_workplace").ok_or("a workplace pension")?;
    Ok((found.id.clone(), found.name.clone()))
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = retirecraft_ui::screens::common::read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

#[test]
fn the_tile_opens_its_task_in_the_hub_s_place_with_the_focus_on_its_heading_and_cancel_gives_it_back() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    assert!(window.by_label(TILE).is_some() && !task_open(&window), "the hub offers the tile");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Add an account").is_none(), "the task takes the hub's place");
    assert_eq!(shell.borrow().model.view(), View::Accounts, "in the same menu entry");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    // Whose account it is, and its kind, are asked in the task.
    let names = control_names(&window);
    for label in ["Owner", "Kind", "Invested as"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is asked in the task: {names:?}");
    }
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(focused_name(&window).starts_with("Back to Accounts"), "Tab goes on: {}", focused_name(&window));
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
}

#[test]
fn the_task_s_heading_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = AccountsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, TILE, HEADING);
    Ok(())
}

#[test]
fn a_new_account_added_by_keyboard_in_its_task_returns_to_the_hub_with_the_focus_on_the_tile() -> Got<()> {
    // One person: the account is theirs from the start.
    let (_dir, mut window, shell) = sample_window(sample::UK_SCOTLAND_SINGLE)?;
    let before = model_of(&shell.borrow().model);
    let person = before.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Rainy day");
    type_into(&mut window, "Opening balance", "1000");
    let reached = tab_to(&mut window, "Add the account");
    assert!(focused_name(&window).starts_with("Add the account"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.contains("Rainy day")), "and the live region says what was added: {said:?}");
    let after = model_of(&shell.borrow().model);
    assert!(after.accounts().len() > before.accounts().len(), "an account is added");
    let added = after.accounts().iter().find(|a| a.name == "Rainy day").ok_or("the account typed")?;
    assert_eq!(added.owner, person, "the household's one person's");
    assert!(added.latest().is_some_and(|o| o.balance > 0.0), "with the balance typed: {added:?}");
    Ok(())
}

#[test]
fn changing_an_account_in_its_task_keeps_its_id_and_changes_nothing_until_confirmed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let (id, name) = pension(&shell)?;
    let count = model.accounts().len();
    let generation = shell.generation();
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    model.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.clone()))));
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    assert_eq!(draft.name, name, "the fields show the account chosen");
    draft.name = format!("{name} renamed");
    draft.fee += 0.001;
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is typed");
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none() && model.problem().is_none(), "the confirm closes the task: {:?}", model.problem());
    let after = model_of(&shell);
    assert_eq!(after.accounts().len(), count, "no account is added");
    let changed = after.accounts().iter().find(|a| a.id == id).ok_or("the account keeps its id")?;
    assert_eq!(changed.name, format!("{name} renamed"), "and has its new name");
    assert!(shell.unsaved(), "the change waits to be saved");
    Ok(())
}

#[test]
fn a_new_account_without_a_name_or_an_owner_is_refused_beside_each_and_what_was_typed_is_kept() -> Got<()> {
    // Two people: whose account it is is asked, and none is chosen for them.
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    let reached = tab_to(&mut window, "Add the account");
    assert!(focused_name(&window).starts_with("Add the account"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let name = "Give the account a name.";
    assert!(task_open(&window) && shown(&window).iter().any(|t| t == name), "said beside Name: {:?}", shown(&window));
    type_into(&mut window, "Name", "Rainy day");
    tab_to(&mut window, "Add the account");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    let owner = "Choose whose account it is.";
    assert!(shown(&window).iter().any(|t| t == owner), "said beside the owner: {:?}", shown(&window));
    assert!(said.iter().any(|s| s == owner), "and announced: {said:?}");
    assert!(task_open(&window), "the task stays open");
    assert_eq!(field_value(&window, "Name"), "Rainy day", "with what was typed");
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

/// A new account's kind may need a decision in every plan (#421): the test pack's pension with a decision has one.
#[test]
fn a_new_account_s_decisions_wait_for_an_answer_and_every_plan_is_given_them() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::ID)?;
    let mut model = model_of(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.name = "Decided pension".to_owned();
    draft.kind = "flat.decided_pension".to_owned();
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    assert!(model.task_alerts().is_empty(), "nothing is said beside a decision before a confirm is asked for");
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let refused = model.task().and_then(|t| t.problem.clone());
    assert!(matches!(refused, Some((AccountField::Decisions, _))), "the confirm waits for it: {refused:?}");
    assert!(model.task_alerts().contains_key("payout"), "and says so beside the decision");
    assert!(!shell.unsaved(), "nothing was added");

    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task stays open")?;
    draft.policy.insert("payout".to_owned(), json!("income"));
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    assert!(model.task_alerts().is_empty(), "an answered decision says nothing more");
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "the confirm adds it: {:?}", model.task().map(|t| &t.problem));
    let id = model_of(&shell).accounts().iter().find(|a| a.name == "Decided pension").map(|a| a.id.clone());
    let id = id.ok_or("the pension is added")?;
    let got = call(shell.session(), households::GET_HOUSEHOLD, json!({ "household": sample::ID }))?;
    let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
    assert!(!scenarios.is_empty());
    for scenario in scenarios {
        let payout = scenario.pointer(&format!("/accounts/{id}/pack/payout"));
        assert_eq!(payout, Some(&json!("income")), "{:?}", scenario.get("id"));
    }
    Ok(())
}

#[test]
fn cancel_after_typing_asks_first_and_keep_editing_gives_the_focus_back_to_cancel() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Rainy day");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert!(window.by_label("Keep editing").is_none() && task_open(&window), "Keep editing keeps the task");
    assert_eq!(field_value(&window, "Name"), "Rainy day", "with what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn back_closes_the_task_as_cancel_does_asking_first_only_after_typing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(focused_name(&window).starts_with("Back to Accounts"), "{}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed Back closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Name", "Rainy day");
    press(&mut window, "Back to Accounts")?;
    assert!(window.by_label("Keep editing").is_some(), "Back after typing asks first");
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn escape_on_the_heading_closes_the_task_and_in_a_field_after_typing_asks_first() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Accounts)?;
    open_task(&mut window);
    assert_eq!(focused_name(&window), HEADING);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Name", "Rainy day");
    assert!(focused_name(&window).starts_with("Name"), "the focus is in the field: {}", focused_name(&window));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field asks, as Cancel does");
    Ok(())
}

#[test]
fn choosing_another_account_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let names: Vec<String> = model_of(&shell.borrow().model).accounts().iter().map(|a| a.name.clone()).collect();
    let (first, second) = (names.first().ok_or("an account")?.clone(), names.get(1).ok_or("a second")?.clone());
    open_task(&mut window);
    press(&mut window, &first)?;
    assert_eq!(field_value(&window, "Name"), first, "the fields show the account chosen");
    type_into(&mut window, "Name", "Renamed pot");
    press(&mut window, &second)?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert_eq!(field_value(&window, "Name"), "Renamed pot", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with(&first), "and the choice made: {}", focused_name(&window));
    press(&mut window, &second)?;
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name"), second, "Discard moves to the account chosen");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn an_account_removed_from_its_task_is_previewed_first_and_its_removal_closes_the_task() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (id, name) = pension(&shell.borrow().model)?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    press(&mut window, &name)?;
    assert!(window.by_label("Save the changes").is_some(), "the confirm says what it does");
    press(&mut window, "Remove the account…")?;
    assert!(window.by_label("Keep it").is_some(), "the removal question asks first");
    // The pension has a policy in each plan: the preview says each goes with it.
    let plan = shell.borrow().model.scenario().map(str::to_owned).ok_or("a plan")?;
    let plan = model_of(&shell.borrow().model)
        .reading()
        .and_then(|r| r.household.scenarios.iter().find(|s| s.id == plan).map(|s| s.name.clone()))
        .ok_or("the plan's name")?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with(&format!("In {plan}, "))), "with what it changes: {lines:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "the preview changes nothing");
    press(&mut window, "Keep it")?;
    assert!(task_open(&window), "Keep it leaves the task open");
    let focused = focused_name(&window);
    assert!(focused.starts_with("Remove the account"), "with the focus back on Remove: {focused}");
    press(&mut window, "Remove the account…")?;
    press(&mut window, "Remove")?;
    assert!(!model_of(&shell.borrow().model).accounts().iter().any(|a| a.id == id), "the confirm removes it");
    assert!(!task_open(&window), "and closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes to the tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (id, name) = pension(&shell.borrow().model)?;
    open_task(&mut window);
    press(&mut window, &name)?;
    type_into(&mut window, "Name", "Renamed pot");
    let other = other_scenario(&shell.borrow().model).ok_or("another plan")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, &name)?;
    type_into(&mut window, "Name", "Renamed pot");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "turning what-if on closes it too");
    assert!(said.iter().any(|s| s.contains("What-if was switched on, so the task was closed")), "{said:?}");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(false));
    window.idle(4);
    let kept = model_of(&shell.borrow().model).accounts().iter().find(|a| a.id == id).map(|a| a.name.clone());
    assert_eq!(kept, Some(name), "the name typed was saved nowhere");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed at all");
    Ok(())
}

/// The check of #464: no two controls on the screen share a name. On the hub at rest it finds the inline details'
/// two "Name" fields, the account's and a contribution's; the task has one. The first assertion is expected to flip
/// once the inline duplicate goes: "Record a balance" (#475) and "Add or change contributions" (#476) may move its
/// parts away, and the final hub (#480) removes the inline details.
#[test]
fn the_task_names_each_control_once_where_the_inline_details_name_two_name() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (_, name) = pension(&shell.borrow().model)?;
    let twice = shared_names(control_names(&window));
    assert!(twice.contains(&"Name".to_owned()), "the check finds the inline details' duplicate (#464): {twice:?}");

    open_task(&mut window);
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "a new account's task: none shared");
    press(&mut window, &name)?;
    assert!(window.by_label("Save the changes").is_some(), "the pension is chosen");
    let names = control_names(&window);
    assert_eq!(names.iter().filter(|n| *n == "Name").count(), 1, "the task has one Name: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "and no other name twice");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_tile_counts_the_accounts_and_needs_attention_while_one_has_no_balance_recorded() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let count = model.accounts().len();
    let TileStatus::Count(said) = model.tile_status() else { return Err("every sample account has a balance".into()) };
    assert!(said.contains(&count.to_string()), "the tile counts them: {said}");
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.name = "Unrecorded".to_owned();
    draft.owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "added with no balance: {:?}", model.task().map(|t| &t.problem));
    let status = model_of(&shell).tile_status();
    let TileStatus::Attention(why) = &status else { return Err(format!("{status:?} needs attention").into()) };
    assert!(why.contains("Unrecorded"), "and names the account: {why}");
    Ok(())
}

/// Adds an account named `name` through the task's model, the household's first person's, with `balance` recorded:
/// what the live region says.
fn add_through_task(shell: &mut ShellModel, name: &str, balance: Option<f64>) -> Got<Vec<String>> {
    let mut model = model_of(shell);
    model.apply(shell, AccountsIntent::OpenAccountTask);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.name = name.to_owned();
    draft.owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    draft.kind = "uk.cash".to_owned();
    model.apply(shell, AccountsIntent::EditTask(draft));
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.balance = balance;
    model.apply(shell, AccountsIntent::EditTask(draft));
    model.take_said();
    model.apply(shell, AccountsIntent::ConfirmTask);
    match model.task() {
        None => Ok(model.take_said()),
        Some(task) => Err(format!("{name} was not added: {:?}", task.problem).into()),
    }
}

/// The ids of the accounts named `name`, in the household's order.
fn ids_named(shell: &ShellModel, name: &str) -> Vec<String> {
    model_of(shell).accounts().iter().filter(|a| a.name == name).map(|a| a.id.clone()).collect()
}

#[test]
fn two_accounts_of_one_name_are_told_apart_in_the_question_the_removal_the_announcement_and_the_tile() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    add_through_task(&mut shell, "Pot", Some(500.0))?;
    let said = add_through_task(&mut shell, "Pot", None)?;
    assert!(said.iter().any(|s| s == "Added the account Pot (2)."), "the addition names it apart: {said:?}");
    let second = ids_named(&shell, "Pot").get(1).cloned().ok_or("two pots")?;
    let status = model_of(&shell).tile_status();
    assert_eq!(status, TileStatus::Attention("Pot (2) has no balance recorded".to_owned()), "the tile names it apart");

    let mut model = model_of(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    model.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(second.clone()))));
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.fee += 0.001;
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Changed the account Pot (2)."), "the announcement names it apart: {said:?}");
    model.apply(&mut shell, AccountsIntent::AskRemove(second));
    assert_eq!(model.removal().map(|r| r.name.clone()).as_deref(), Some("Pot (2)"), "and so does the removal");

    let (mut window, _shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    assert!(window.by_label("Pot (1)").is_some() && window.by_label("Pot (2)").is_some(), "the radios are apart");
    press(&mut window, "Pot (2)")?;
    press(&mut window, "Remove the account…")?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with("Remove Pot (2)?")), "the question names it apart: {lines:?}");
    Ok(())
}

#[test]
fn a_new_account_given_another_kind_starts_its_facts_and_decisions_afresh() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.kind = "uk.dc_workplace".to_owned();
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.name = "Kept".to_owned();
    draft.pack.insert("crystallised".to_owned(), json!(500.0));
    draft.policy.insert("access_method".to_owned(), json!("ufpls"));
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    let serial = model.task().map(|t| t.serial()).ok_or("the task is open")?;
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.kind = "uk.sipp".to_owned();
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    let task = model.task().ok_or("the task stays open")?;
    assert!(!task.draft.pack.contains_key("crystallised"), "the old kind's facts go: {:?}", task.draft.pack);
    assert!(!task.draft.policy.contains_key("access_method"), "and its decisions: {:?}", task.draft.policy);
    assert_eq!(task.draft.name, "Kept", "what every kind has is kept");
    assert!(task.serial() > serial, "and the fields start afresh");
    Ok(())
}

#[test]
fn an_account_changed_or_removed_elsewhere_closes_its_task_and_what_was_typed_does_not_undo_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, _) = pension(&shell)?;
    let mut task = model_of(&shell);
    task.apply(&mut shell, AccountsIntent::OpenAccountTask);
    task.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.clone()))));
    let mut draft = task.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.fee += 0.001;
    task.apply(&mut shell, AccountsIntent::EditTask(draft));
    // Another view renames the account, as an undo or the automation interface might.
    let mut other = model_of(&shell);
    other.apply(&mut shell, AccountsIntent::OpenAccountTask);
    other.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.clone()))));
    let mut renamed = other.task().map(|t| t.draft.clone()).ok_or("the other task is open")?;
    renamed.name = "Renamed elsewhere".to_owned();
    other.apply(&mut shell, AccountsIntent::EditTask(renamed));
    other.apply(&mut shell, AccountsIntent::ConfirmTask);
    task.take_said();
    task.refresh(&shell);
    assert!(task.task().is_none(), "the task closes");
    let said = task.take_said();
    let closed = "This account was changed elsewhere, so its task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    task.apply(&mut shell, AccountsIntent::ConfirmTask);
    let now = model_of(&shell).accounts().iter().find(|a| a.id == id).map(|a| a.name.clone());
    assert_eq!(now.as_deref(), Some("Renamed elsewhere"), "the change made elsewhere stands");

    // Removed elsewhere: closed too, and never named by its id.
    task.apply(&mut shell, AccountsIntent::OpenAccountTask);
    task.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.clone()))));
    other.apply(&mut shell, AccountsIntent::AskRemove(id.clone()));
    other.apply(&mut shell, AccountsIntent::ConfirmRemove);
    task.take_said();
    task.refresh(&shell);
    assert!(task.task().is_none(), "a removal elsewhere closes it");
    let said = task.take_said();
    assert!(said.iter().any(|s| s == "This account was changed elsewhere, so its task was closed."), "{said:?}");
    assert!(said.iter().all(|s| !s.contains(&id)), "and no id is said: {said:?}");
    Ok(())
}

#[test]
fn a_fixed_rate_chosen_for_an_account_waits_for_its_rate_and_none_is_made_up() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (id, name) = pension(&shell.borrow().model)?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    press(&mut window, &name)?;
    let reached = tab_to(&mut window, "Invested as");
    assert!(focused_name(&window).starts_with("Invested as"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2);
    for _ in 0..6 {
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let rate = "Fixed yearly rate";
    assert!(window.by_label(rate).is_some(), "the rate is asked");
    assert!(!field_value(&window, rate).chars().any(|c| c.is_ascii_digit()), "and starts empty");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let why = "Type the fixed yearly rate.";
    assert!(task_open(&window) && shown(&window).iter().any(|t| t == why), "said beside it: {:?}", shown(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    type_into(&mut window, rate, "3");
    tab_to(&mut window, "Save the changes");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "with the rate typed it saves");
    let saved = model_of(&shell.borrow().model).accounts().iter().find(|a| a.id == id).map(|a| a.allocation);
    assert!(matches!(saved, Some(Allocation::FixedRate(r)) if r > 0.0), "the rate typed: {saved:?}");
    Ok(())
}

#[test]
fn a_balance_recorded_elsewhere_leaves_the_task_open_and_its_question_shows_the_new_balance() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, _) = pension(&shell)?;
    let mut task = model_of(&shell);
    task.apply(&mut shell, AccountsIntent::OpenAccountTask);
    task.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.clone()))));
    let mut draft = task.task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.fee += 0.001;
    task.apply(&mut shell, AccountsIntent::EditTask(draft));
    // Another view records a balance on the account, as Undo and Redo or the automation interface might.
    let mut other = model_of(&shell);
    other.apply(&mut shell, AccountsIntent::Select(id.clone()));
    let latest = other.selected().and_then(|a| a.latest()).map(|o| o.as_of).ok_or("a recorded balance")?;
    let later = retirecraft_ui::shell::results::Month { year: latest.year + 1, month: latest.month };
    let draft = BalanceDraft { as_of: later, balance: Some(123_456.0), cost_basis: None };
    other.apply(&mut shell, AccountsIntent::EditBalance(draft));
    other.apply(&mut shell, AccountsIntent::Record);
    assert!(other.problem().is_none(), "{:?}", other.problem());
    task.take_said();
    task.refresh(&shell);
    assert!(task.task().is_some(), "the task stays open: {:?}", task.take_said());
    let detail = task.task_items().into_iter().find(|i| i.key == Holding::Account(id.clone())).map(|i| i.detail);
    // Written as the question writes money, so the check holds in any locale.
    let written = money(task.currency(), 123_456.0, Style::NoMinor);
    assert!(detail.as_deref().is_some_and(|d| d.contains(&written)), "its question shows {written}: {detail:?}");
    task.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(task.task().is_none(), "the change saves: {:?}", task.task().map(|t| &t.problem));
    let saved = model_of(&shell).accounts().iter().find(|a| a.id == id).cloned().ok_or("the account")?;
    assert!(saved.observations.iter().any(|o| o.as_of == later), "and the balance recorded elsewhere stands");
    Ok(())
}
