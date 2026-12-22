//! The Accounts screen: its view model run headless over a UK household built through ops (docs/07 §11.7 C11), the
//! typed results it reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).
//!
//! The screen is a hub (docs/ui-style-guide.md §2, #480): its chart, then three tiles, each opening its task. The tests
//! of the inline list, forms and details it had moved here to the task that now does each job, with the same behaviour
//! checked; the hub's own tests are at the foot.

use crate::account_task::{HEADING as ACCOUNT_HEADING, TILE as ACCOUNT_TILE, open_task, press, task_open};
use crate::hub::{hub_parts_of, screen_parts};
use crate::income::{control_names, shared_names};
use crate::outline::{headings_in_order, skipped_levels};
use crate::uk::measured_window;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, call, edit, households, sample, scenarios};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::accounts::{AccountDraft, AccountsIntent, AccountsModel, Holding, RuleKind};
use retirecraft_ui::screens::accounts_view::AccountsScreen;
use retirecraft_ui::screens::balance_task::{BalanceEntry, BalanceIntent};
use retirecraft_ui::screens::common::{commit, read_household};
use retirecraft_ui::screens::contributions_task::{
    ContributionField, ContributionKind, ContributionsIntent, DraftPart,
};
use retirecraft_ui::screens::data::{
    AccountItem, AccountPolicyItem, ContributionRule, HouseholdResult, Kinds, PolicyKind, PutAccount, RecordBalance,
    SetPolicy, args,
};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The id of the UK household the tests open: the England sample (#163).
pub const UK: &str = sample::UK_ENGLAND_COUPLE;

/// What a helper of these tests gives, or why it could not.
pub type Got<T> = Result<T, Box<dyn std::error::Error>>;

/// The England sample, as JSON: two people with a workplace pension, a SIPP, an ISA, general investments, cash
/// savings, a home and State Pension forecasts. Every figure is the sample's, invented.
pub fn uk_household() -> Got<Value> {
    let found = sample::SAMPLES.iter().find(|s| s.id == UK).ok_or("the England sample is built in")?;
    Ok(serde_json::to_value(found.household()?)?)
}

/// A data folder holding the UK household, and a shell over it with the household open.
pub fn uk_shell() -> Got<(tempfile::TempDir, ShellModel)> {
    sample_shell(UK)
}

/// A data folder holding the built-in sample `id`, and a shell over it with the household open.
pub fn sample_shell(id: &str) -> Got<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
    Store::new(dir.path()).save(&found.household()?, None)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    model.apply(Intent::Open(Source::Stored(id.to_owned())));
    if model.household() != Some(id) {
        return Err("the sample household did not open".into());
    }
    Ok((dir, model))
}

/// The screen's model, read over `shell`.
pub fn screen(shell: &ShellModel) -> AccountsModel {
    let mut model = AccountsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

fn names(model: &AccountsModel) -> Vec<String> {
    model.accounts().iter().map(|a| a.name.clone()).collect()
}

// ---- changes made elsewhere ----
//
// What a test needs changed outside the task it is about goes through the shell's one command path, as the automation
// interface, an undo or another screen would change it: the same commands the hub's old inline forms ran.

/// Runs `op` with `request` through the shell's command path.
fn elsewhere(shell: &mut ShellModel, op: &str, request: Value) -> Got<()> {
    let reading = read_household(shell).map_err(|e| e.to_string())?;
    commit(shell, Some(&reading), op, request, "Changed elsewhere.")?;
    Ok(())
}

/// Replaces account `account` with what it holds, through `update_account`.
pub fn update_elsewhere(shell: &mut ShellModel, account: &AccountItem) -> Got<()> {
    let household = shell.household().ok_or("a household")?.to_owned();
    elsewhere(shell, edit::UPDATE_ACCOUNT, args(&PutAccount { household: &household, account, policy: None }))
}

/// Records `balance` for `as_of` on account `id`, through `record_balance`.
pub fn record_elsewhere(shell: &mut ShellModel, id: &str, as_of: Month, balance: f64) -> Got<()> {
    let household = shell.household().ok_or("a household")?.to_owned();
    let request = RecordBalance { household: &household, account: id, as_of, balance, cost_basis: None };
    elsewhere(shell, edit::RECORD_BALANCE, args(&request))
}

/// Replaces the current plan's policy for account `id`, through `set_policy`.
pub fn policy_elsewhere(shell: &mut ShellModel, id: &str, policy: &AccountPolicyItem) -> Got<()> {
    let household = shell.household().ok_or("a household")?.to_owned();
    let scenario = shell.scenario().ok_or("a plan")?.to_owned();
    let policy = serde_json::to_value(policy)?;
    let request = SetPolicy { household: &household, scenario: &scenario, kind: PolicyKind::Account, id, policy };
    elsewhere(shell, scenarios::SET_POLICY, args(&request))
}

// ---- the account task's model ----

/// The account task's draft.
fn draft(model: &AccountsModel) -> Got<AccountDraft> {
    Ok(model.task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// What the account task's last confirm was refused for, in words.
fn task_problem(model: &AccountsModel) -> Option<String> {
    model.task().and_then(|t| t.problem.as_ref().map(|(_, why)| why.clone()))
}

/// Adds a cash account named `name`, the household's first person's, with `balance` recorded, through the "Add or
/// change an account" task.
pub fn add(model: &mut AccountsModel, shell: &mut ShellModel, name: &str, balance: f64) -> Got<()> {
    model.apply(shell, AccountsIntent::OpenAccountTask);
    let mut next = draft(model)?;
    next.name = name.to_owned();
    next.kind = "uk.cash".to_owned();
    next.owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    next.balance = Some(balance);
    model.apply(shell, AccountsIntent::EditTask(next));
    model.apply(shell, AccountsIntent::ConfirmTask);
    if model.task().is_some() {
        return Err(format!("{name} was not added: {:?} {:?}", task_problem(model), model.problem()).into());
    }
    model.refresh(shell);
    Ok(())
}

/// Opens the account task on account `id` and makes `edit` to its draft.
fn change(
    model: &mut AccountsModel,
    shell: &mut ShellModel,
    id: &str,
    edit: impl FnOnce(&mut AccountDraft),
) -> Got<()> {
    model.apply(shell, AccountsIntent::OpenAccountTask);
    model.apply(shell, AccountsIntent::ChooseHolding(Some(Holding::Account(id.to_owned()))));
    let mut next = draft(model)?;
    edit(&mut next);
    model.apply(shell, AccountsIntent::EditTask(next));
    Ok(())
}

/// Renames account `id` through the account task, which then closes.
fn rename(model: &mut AccountsModel, shell: &mut ShellModel, id: &str, name: &str) -> Got<()> {
    change(model, shell, id, |d| d.name = name.to_owned())?;
    model.apply(shell, AccountsIntent::ConfirmTask);
    match model.task() {
        None => Ok(()),
        Some(_) => Err(format!("the rename was refused: {:?} {:?}", task_problem(model), model.problem()).into()),
    }
}

/// The workplace pension, by its id.
fn pension_id(model: &AccountsModel) -> Got<String> {
    Ok(model.accounts().iter().find(|a| a.kind == "uk.dc_workplace").map(|a| a.id.clone()).ok_or("a pension")?)
}

/// A change the household refuses, made in the account task: the workplace pension given a relief method its pack
/// does not know. The task's fields offer only the pack's choices; the automation interface can send anything, and so
/// the refusal path is the command's.
fn refused_change(model: &mut AccountsModel, shell: &mut ShellModel) -> Got<()> {
    let id = pension_id(model)?;
    change(model, shell, &id, |d| {
        d.pack.insert("relief".to_owned(), json!("no such method"));
    })?;
    model.apply(shell, AccountsIntent::ConfirmTask);
    Ok(())
}

#[test]
fn the_household_and_kinds_read_as_the_screens_typed_results() {
    let session = Session::without_store();
    session
        .hold(serde_json::from_value(uk_household().expect("the UK household")).expect("a household"))
        .expect("held");
    let got = call(&session, households::GET_HOUSEHOLD, json!({ "household": UK })).and_then(read::<HouseholdResult>);
    let household = got.expect("get_household reads as HouseholdResult").household;
    assert!(!household.accounts.is_empty() && household.accounts.iter().all(|a| a.kind.starts_with("uk.")));
    let kinds = call(&session, edit::LIST_KINDS, json!({ "household": UK })).and_then(read::<Kinds>);
    let kinds = kinds.expect("list_kinds reads as Kinds");
    assert!(household.accounts.iter().all(|a| kinds.account_kinds.iter().any(|k| k.id == a.kind)), "every kind listed");
}

/// Moved from the inline add form (#480): added in the account task.
#[test]
fn adding_an_account_lists_it_and_it_is_unsaved() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = names(&model);
    model.take_said();
    add(&mut model, &mut shell, "Rainy day", 1_000.0).expect("the account is added");
    let after = names(&model);
    assert!(after.contains(&"Rainy day".to_owned()) && after.len() > before.len(), "{after:?}");
    assert!(shell.unsaved(), "the change waits to be saved");
    assert!(model.total() > 0.0);
    assert!(model.take_said().iter().any(|s| s.contains("Rainy day")), "the addition is announced");
}

/// Moved from the inline add form (#480): the task's confirm refuses it.
#[test]
fn an_account_without_a_name_is_not_added_and_the_screen_says_and_announces_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = names(&model);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let problem = task_problem(&model);
    assert!(problem.is_some(), "the screen says why");
    let said = model.take_said();
    assert!(problem.is_some_and(|p| said.contains(&p)), "and announces it: {said:?}");
    model.refresh(&shell);
    assert_eq!(names(&model), before);
    assert!(!shell.unsaved());
}

/// Moved from the inline details' committed edit (#480): the account task's confirm is refused by the household.
#[test]
fn an_edit_the_household_refuses_is_toasted_by_the_shell_and_not_announced_again_by_the_screen() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    model.take_said();
    shell.take_toasts();
    refused_change(&mut model, &mut shell).expect("the task opens");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "the shell toasts it once: {toasts:?}");
    assert!(model.problem().is_some(), "the screen says why");
    assert!(model.task().is_some(), "with the task left open on what was typed");
    assert!(model.take_said().is_empty(), "and does not announce it a second time");
    assert!(!shell.unsaved(), "nothing changed");
}

/// Moved from the inline record form (#480): recorded in "Record a balance".
#[test]
fn recording_a_balance_changes_the_balance_series() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let account = model.accounts().first().cloned().expect("an account");
    let latest = account.latest().expect("a recorded balance");
    let before = model.recorded();
    let later = Month { year: latest.as_of.year + 1, month: latest.as_of.month };
    let entry = BalanceEntry { as_of: Some(later), balance: Some(latest.balance * 2.0 + 1.0), cost_basis: None };
    for intent in [BalanceIntent::Open, BalanceIntent::Choose(account.id.clone()), BalanceIntent::Edit(entry)] {
        model.apply(&mut shell, intent.into());
    }
    model.apply(&mut shell, BalanceIntent::Confirm.into());
    assert!(model.balance_task().is_none(), "{:?}", model.balance_task().map(|t| &t.problems));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&shell);
    let after = model.recorded();
    assert!(after.months.contains(&later) && !before.months.contains(&later), "the new month is in the series");
    let now = model.accounts().iter().find(|a| a.id == account.id).cloned().expect("the account");
    assert!(now.observations.len() > account.observations.len());
}

/// Moved from the inline details' Remove (#480): asked from the account task.
#[test]
fn removing_an_account_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let account = model.accounts().first().cloned().expect("an account");
    let generation = shell.generation();
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    model.apply(&mut shell, AccountsIntent::ChooseHolding(Some(Holding::Account(account.id.clone()))));
    model.apply(&mut shell, AccountsIntent::AskRemove(account.id.clone()));
    assert!(model.removal().is_some_and(|r| r.name == account.name), "the preview is shown");
    model.refresh(&shell);
    assert!(names(&model).contains(&account.name), "the preview removed nothing");
    assert_eq!(shell.generation(), generation, "and changed nothing in the session");

    model.apply(&mut shell, AccountsIntent::CancelRemove);
    assert!(model.removal().is_none());
    model.refresh(&shell);
    assert!(names(&model).contains(&account.name), "Keep it keeps it");

    model.apply(&mut shell, AccountsIntent::AskRemove(account.id.clone()));
    model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    model.refresh(&shell);
    assert!(!names(&model).contains(&account.name), "the confirm removes it");
    assert!(shell.unsaved());
    assert!(model.task().is_none(), "and closes the task");
}

#[test]
fn in_the_what_if_mode_an_edit_is_held_shown_and_never_saved() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    assert!(shell.what_if());
    let mut model = screen(&shell);
    add(&mut model, &mut shell, "What-if savings", 500.0).expect("the account is added");
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved(), "nothing waits to be saved");
    assert!(names(&model).contains(&"What-if savings".to_owned()), "the screen shows the held edit");
    assert!(model.reading().is_some_and(|r| r.what_if.as_ref().is_some_and(|w| w.applied == 1)));

    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&shell);
    assert!(!names(&model).contains(&"What-if savings".to_owned()), "leaving the mode drops it");
    assert!(!shell.unsaved());
}

/// Moved from the inline details' committed edit (#480): the account task's confirm, refused by the copy.
#[test]
fn in_the_what_if_mode_an_edit_the_copy_refuses_is_not_held_and_not_announced_as_done() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&shell);
    model.take_said();
    shell.take_toasts();
    refused_change(&mut model, &mut shell).expect("the task opens");
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once, as in the normal mode: {toasts:?}");
    assert!(model.problem().is_some(), "the screen says why");
    assert!(model.take_said().is_empty(), "nothing is announced as done");
    // A later edit is still held and shown: the refused one did not block the replay.
    model.apply(&mut shell, AccountsIntent::CloseTask);
    add(&mut model, &mut shell, "Later savings", 100.0).expect("a later edit is taken");
    assert_eq!(shell.what_if_edits().len(), 1);
    assert!(names(&model).contains(&"Later savings".to_owned()));
}

/// The shell over the UK household, showing `view`, in a window drawn for a few frames.
pub fn window(view: View) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, model) = uk_shell()?;
    let (fixture, shell) = window_over(model, view);
    Ok((dir, fixture, shell))
}

/// `model`, showing `view`, in a window drawn for a few frames.
pub fn window_over(mut model: ShellModel, view: View) -> (Fixture, Rc<RefCell<Shell>>) {
    model.apply(Intent::Show(view));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    (fixture, shell)
}

pub fn focused_name(fixture: &Fixture) -> String {
    let tree = fixture.tree();
    tree.name_of(tree.focused_key()).unwrap_or_default().to_owned()
}

/// Tabs on until the focus is on a control whose name starts with `start`; the names passed on the way.
/// Tabs to the control named `label` and presses Enter: what a click does, for a control the task's length may have
/// put below the window, which the focus scrolls into view.
fn keyboard_press(window: &mut Fixture, label: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

pub fn tab_to(fixture: &mut Fixture, start: &str) -> Vec<String> {
    let mut reached = Vec::new();
    for _ in 0..200 {
        fixture.key(Key::Tab, Modifiers::NONE).idle(1);
        let name = focused_name(fixture);
        reached.push(name.clone());
        if name.starts_with(start) {
            break;
        }
    }
    reached
}

/// The hub's controls each named by their label, the runtime finding nothing wrong, and no two controls sharing a name
/// (#464): the inline details' duplicate "Name" is gone with them (#480).
#[test]
fn the_accounts_screen_names_its_controls_and_the_runtime_finds_nothing_wrong() {
    let (_dir, window, shell) = window(View::Accounts).expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    for tile in [ACCOUNT_TILE, BALANCE_TILE, CONTRIBUTIONS_TILE] {
        assert!(window.by_label(tile).is_some(), "{tile}'s button is named by its label");
    }
    let accounts = shell.borrow().model.household().map(str::to_owned);
    assert_eq!(accounts.as_deref(), Some(UK));
    let tree = window.tree();
    let buttons = tree.with_role(Role::Node(AccessRole::Button));
    let named: Vec<String> = buttons.iter().filter_map(|k| tree.name_of(*k).map(str::to_owned)).collect();
    assert!(named.iter().all(|n| !n.is_empty()), "every button has a name: {named:?}");
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
}

/// The "Record a balance" tile's title, which its button is named by.
const BALANCE_TILE: &str = "Record a balance";
/// The heading of the task it opens.
const BALANCE_HEADING: &str = "Accounts: record a balance";
/// The "Add or change contributions" tile's title.
const CONTRIBUTIONS_TILE: &str = "Add or change contributions";
/// The heading of the task it opens.
const CONTRIBUTIONS_HEADING: &str = "Accounts: add or change contributions";
/// The three tiles, in reading order, each with the heading of its task.
const TILES: [(&str, &str); 3] =
    [(ACCOUNT_TILE, ACCOUNT_HEADING), (BALANCE_TILE, BALANCE_HEADING), (CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING)];

/// Moved from the inline add form's open and Cancel (#480): by keyboard, each tile opens its task with the focus on
/// the task's heading, and Cancel gives the focus back to that tile, not another.
#[test]
fn the_keyboard_opens_each_task_and_cancel_gives_the_focus_back_to_its_tile() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    for (tile, heading) in TILES {
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_some(), "Enter opens its task");
        assert_eq!(focused_name(&window), heading, "the focus goes to its heading");
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_none(), "Cancel closes the task");
        assert!(focused_name(&window).starts_with(tile), "the focus goes back to {tile}: {}", focused_name(&window));
    }
}

/// Tabs to `add`, presses Enter and checks the form it opens has the focus on `first`. In a window from
/// [`measured_window`] every pass measures first, so the focus must wait for the real run (#212).
pub fn add_form_takes_the_focus(window: &mut Fixture, add: &str, first: &str) {
    let reached = tab_to(window, add);
    assert!(focused_name(window).starts_with(add), "Tab reaches {add}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(window).starts_with(first), "{add} puts the focus on {first}: {}", focused_name(window));
}

/// Moved from the inline add form (#480): each task's heading takes the focus as its tile opens it, and Cancel gives it
/// back to the tile, though every pass measures first. The account task's own test covers its tile; these are the
/// other two.
#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = AccountsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    for (tile, heading) in [(BALANCE_TILE, BALANCE_HEADING), (CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING)] {
        add_form_takes_the_focus(&mut window, tile, heading);
        window.key(Key::Escape, Modifiers::NONE).idle(4);
        assert!(focused_name(&window).starts_with(tile), "back on {tile}: {}", focused_name(&window));
    }
    Ok(())
}

/// The workplace pension's name, as the account task's first question offers it.
fn pension_name(shell: &Rc<RefCell<Shell>>) -> Got<String> {
    let model = screen(&shell.borrow().model);
    let id = pension_id(&model)?;
    Ok(model.holding_name(&Holding::Account(id)))
}

/// Opens the account task by keyboard on the workplace pension.
fn on_pension_task(window: &mut Fixture, shell: &Rc<RefCell<Shell>>) -> Got<()> {
    open_task(window);
    press(window, &pension_name(shell)?)?;
    assert!(window.by_label("Save the changes").is_some(), "the pension is chosen");
    Ok(())
}

/// Moved from the inline details' Remove (#480): the account task's Remove.
#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    on_pension_task(&mut window, &shell)?;
    let reached = tab_to(&mut window, "Remove the account");
    assert!(focused_name(&window).starts_with("Remove the account"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps the account and closes the question");
    assert!(focused_name(&window).starts_with("Remove the account"), "after Escape: {}", focused_name(&window));

    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let keep = window.by_label("Keep it");
    assert!(keep.is_some(), "the question is asked again");
    if let Some(keep) = keep {
        window.click(&keep).idle(4);
    }
    assert!(window.by_label("Keep it").is_none(), "Keep it closes the question");
    assert!(focused_name(&window).starts_with("Remove the account"), "after Keep it: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was removed");
    Ok(())
}

/// Moved from the inline details' fee (#480): the account task's.
#[test]
fn a_fee_outside_its_range_is_refused_with_an_alert_and_changes_nothing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let generation = shell.borrow().model.generation();
    on_pension_task(&mut window, &shell)?;
    let reached = tab_to(&mut window, "Yearly fee");
    assert!(focused_name(&window).starts_with("Yearly fee"), "Tab reaches the fee: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("150");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    assert!(!shell.borrow().model.unsaved());
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("outside what Yearly fee takes")), "the field says why: {texts:?}");
    assert!(said.iter().any(|s| s.contains("outside what Yearly fee takes")), "and announces it (#317): {said:?}");
    Ok(())
}

/// What the window announces over `frames` frames from now, after `act`.
pub fn said_after(window: &mut Fixture, frames: usize, act: impl FnOnce(&mut Fixture)) -> Vec<String> {
    take_output(window.ctx());
    act(window);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..frames {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    said
}

/// A refused value is announced as well as shown beside the field, for the help line is only the field's description:
/// left with Tab, the field reverts and a screen reader would never hear why (#317). Once, not every frame. Moved from
/// the inline details' fee to the account task's (#480).
#[test]
fn a_fee_outside_its_range_left_with_tab_is_announced_once() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let generation = shell.borrow().model.generation();
    on_pension_task(&mut window, &shell)?;
    let reached = tab_to(&mut window, "Yearly fee");
    assert!(focused_name(&window).starts_with("Yearly fee"), "Tab reaches the fee: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("150");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Tab, Modifiers::NONE);
    });
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    let refused: Vec<&String> = said.iter().filter(|s| s.contains("outside what Yearly fee takes")).collect();
    assert_eq!(refused.len(), 1, "the refusal is announced, once: {said:?}");
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&refused[0].as_str()), "in the words shown beside the field: {texts:?}");
    Ok(())
}

/// The code an edit warns with when the pack's figures could not be used, so its checks did not run.
const SKIPPED: &str = "pack_check_skipped_figures";

/// Breaks the data folder's figures, where `figures` is to be a folder, so that each edit from now on is applied with a
/// warning that the pack's checks did not run.
fn break_figures(dir: &tempfile::TempDir) -> Got<()> {
    std::fs::write(dir.path().join("figures"), "not a folder")?;
    Ok(())
}

/// How an announcement says that warning: by its sentence, the warning's own message, for a warning is announced
/// without its code (#306).
const SKIPPED_SAID: &str = "Warning: The pack's figures could not be used";

fn warned(said: &[String]) -> usize {
    said.iter().filter(|s| s.starts_with(SKIPPED_SAID)).count()
}

/// Moved from the inline form and details (#480): the add and the rename go through the account task.
#[test]
fn an_edit_that_warns_announces_the_warning_once_and_an_unrelated_edit_does_not_again() -> Got<()> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    break_figures(&dir)?;
    model.take_said();
    add(&mut model, &mut shell, "Rainy day", 1_000.0)?;
    let said = model.take_said();
    let added = said.iter().position(|s| s.contains("Rainy day"));
    assert!(added.is_some(), "the addition is announced: {said:?}");
    assert_eq!(warned(&said), 1, "and its warning, once: {said:?}");
    assert!(said.iter().all(|s| !s.contains(SKIPPED)), "its code is not read out (#306): {said:?}");
    assert!(added < said.iter().position(|s| s.starts_with(SKIPPED_SAID)), "after what the edit did: {said:?}");

    let other = model.accounts().iter().find(|a| a.name != "Rainy day").map(|a| a.id.clone()).ok_or("another")?;
    rename(&mut model, &mut shell, &other, "Renamed pot")?;
    assert_eq!(model.problem(), None);
    // The code is data for automation, not in the warning's text (#598); the sentence is.
    assert!(model.warnings().iter().all(|w| !w.details.contains(SKIPPED)), "the code is not shown");
    assert!(model.warnings().iter().any(|w| w.sentence.starts_with("The pack's figures")), "the rename warns the same");
    let said = model.take_said();
    assert!(!said.is_empty(), "the rename is announced");
    assert_eq!(warned(&said), 0, "but not the warning said already: {said:?}");
    Ok(())
}

#[test]
fn an_edits_warning_is_announced_once_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (dir, shell) = uk_shell()?;
    let shell = Rc::new(RefCell::new(shell));
    let screen = Rc::new(RefCell::new(AccountsScreen::default()));
    let (shown, over) = (screen.clone(), shell.clone());
    let mut window =
        Fixture::new(move |ui| crate::uk::measured(ui, |ui| shown.borrow_mut().show(ui, &mut over.borrow_mut())));
    window.window(vec2(1280.0, 720.0)).idle(2);
    take_output(window.ctx());
    break_figures(&dir)?;
    add(&mut screen.borrow_mut().model, &mut shell.borrow_mut(), "Rainy day", 1_000.0)?;
    // Every pass measures first: what the edit says waits for the real run, and is neither lost nor said twice.
    let mut said = Vec::new();
    for _ in 0..3 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert_eq!(warned(&said), 1, "the warning is announced once: {said:?}");
    Ok(())
}

/// Moved from the inline form and details (#480): the add and the rename go through the account task.
#[test]
fn a_warning_that_went_away_and_came_back_is_announced_again() -> Got<()> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    break_figures(&dir)?;
    add(&mut model, &mut shell, "Rainy day", 1_000.0)?;
    assert_eq!(warned(&model.take_said()), 1, "the first edit's warning is announced");
    // The cause is fixed: an edit of another operation returns no warning.
    std::fs::remove_file(dir.path().join("figures"))?;
    let other = model.accounts().iter().find(|a| a.name != "Rainy day").map(|a| a.id.clone()).ok_or("another")?;
    rename(&mut model, &mut shell, &other, "Renamed pot")?;
    assert_eq!(model.problem(), None);
    assert!(model.warnings().is_empty(), "the rename warns of nothing");
    model.take_said();
    // The cause comes back: so does the warning, and it is new again.
    break_figures(&dir)?;
    add(&mut model, &mut shell, "Second pot", 500.0)?;
    let said = model.take_said();
    assert_eq!(warned(&said), 1, "the warning is announced again: {said:?}");
    Ok(())
}

// ---- contributions, in the "Add or change contributions" task ----

/// Carries out a contributions task intent on `model`.
fn ask(model: &mut AccountsModel, shell: &mut ShellModel, intent: ContributionsIntent) {
    model.apply(shell, AccountsIntent::Contributions(intent));
}

/// The contributions task's draft.
fn contributions_draft(model: &AccountsModel) -> Got<retirecraft_ui::screens::contributions_task::ContributionsDraft> {
    Ok(model.contributions_task().map(|t| t.draft.clone()).ok_or("the contributions task is open")?)
}

/// The screen's model over `shell`, with the contributions task open on the workplace pension: the account the
/// sample's scenarios contribute to.
fn on_pension(shell: &mut ShellModel) -> Got<(AccountsModel, String)> {
    let mut model = screen(shell);
    let id = pension_id(&model)?;
    ask(&mut model, shell, ContributionsIntent::Open);
    ask(&mut model, shell, ContributionsIntent::Choose(id.clone()));
    Ok((model, id))
}

fn policy(model: &AccountsModel, shell: &ShellModel, id: &str) -> Got<AccountPolicyItem> {
    Ok(model.policy(shell, id).cloned().ok_or("the scenario has a policy for the account")?)
}

/// Moved from the inline contribution's committed edit (#480): the task's confirm runs the `set_policy`.
#[test]
fn a_changed_share_of_earnings_goes_through_set_policy_into_the_current_scenario_only() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    let mut next = contributions_draft(&model)?;
    let first = next.recurring.first_mut().ok_or("the pension has a contribution")?;
    let was = first.value.ok_or("a share")?;
    first.value = Some(was + 0.02);
    ask(&mut model, &mut shell, ContributionsIntent::Edit(next));
    model.take_said();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert_eq!(model.problem(), None);
    assert!(model.contributions_task().is_none(), "{:?}", model.contributions_task().map(|t| &t.problems));
    model.refresh(&shell);
    let after = policy(&model, &shell, &id)?;
    let share = |p: &AccountPolicyItem| match p.contributions.first().map(|c| &c.rule) {
        Some(ContributionRule::PercentOfEarnings { percent, .. }) => Some(*percent),
        _ => None,
    };
    assert!(share(&after) > share(&before), "the share rose: {after:?}");
    assert_eq!(after.rest, before.rest, "what the screen does not show is kept");
    assert!(shell.unsaved(), "the change waits to be saved");
    assert!(!model.take_said().is_empty(), "the change is announced");
    // The other scenario keeps its own.
    let other =
        model.reading().and_then(|r| r.household.scenarios.iter().find(|s| Some(s.id.as_str()) != shell.scenario()));
    let other = other.and_then(|s| s.accounts.get(&id)).ok_or("another scenario with the pension")?;
    assert_eq!(share(other), Some(was), "another scenario is untouched");
    Ok(())
}

/// Moved from the inline new contribution form (#480): added to the task's draft, refused beside its name while it
/// has none, and saved with one.
#[test]
fn adding_a_contribution_adds_it_and_without_a_name_it_is_refused_beside_the_contributions() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?.contributions.len();
    let detail = |model: &AccountsModel, shell: &ShellModel| {
        model.contribution_items(shell).into_iter().find(|i| i.key == id).map(|i| i.detail)
    };
    let words_before = detail(&model, &shell);
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Recurring));
    let mut next = contributions_draft(&model)?;
    let added = next.recurring.last().map(|c| c.key()).ok_or("the draft has the new contribution")?;
    model.take_said();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    let task = model.contributions_task().ok_or("the task stays open")?;
    assert!(task.problem(ContributionField::RecurringName(added)).is_some(), "said beside the contribution's name");
    assert!(!model.take_said().is_empty(), "and announced");
    assert!(!shell.unsaved(), "nothing changed");

    let item = next.recurring.last_mut().ok_or("the new contribution")?;
    item.name = "Top-up".to_owned();
    item.rule = RuleKind::Amount;
    item.value = Some(1_200.0);
    ask(&mut model, &mut shell, ContributionsIntent::Edit(next));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert_eq!(model.problem(), None);
    assert!(model.contributions_task().is_none(), "the task closes");
    model.refresh(&shell);
    let after = policy(&model, &shell, &id)?;
    assert!(after.contributions.len() > before && after.contributions.iter().any(|c| c.name == "Top-up"));
    // The task's first question counts the account's contributions in words ("…: 2 contributions and the
    // employer's"): the count goes up by the one added.
    let count = |words: Option<String>| {
        let words = words.unwrap_or_default();
        let after = words.rsplit_once(": ").map(|(_, s)| s.to_owned()).unwrap_or_default();
        after.split_whitespace().next().and_then(|n| n.parse::<usize>().ok())
    };
    let (was, now) = (count(words_before.clone()), count(detail(&model, &shell)));
    assert!(was.is_some_and(|w| now == Some(w + 1)), "counted in words: {words_before:?}, then {now:?}");
    Ok(())
}

/// Moved from the inline new tier form (#480): a tier the household's checks refuse, saved from the task.
#[test]
fn a_contribution_the_operation_refuses_is_said_beside_the_contributions_and_changes_nothing() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Tier));
    // A tier must cover some of the earnings: the household's checks refuse one that covers none.
    let mut next = contributions_draft(&model)?;
    let tier = next.employer.as_mut().and_then(|e| e.tiers.last_mut()).ok_or("the tier is in the draft")?;
    tier.employee = Some(0.0);
    tier.matched = Some(0.5);
    ask(&mut model, &mut shell, ContributionsIntent::Edit(next));
    shell.take_toasts();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert!(model.problem().is_some(), "said at the top of the task");
    assert_eq!(shell.take_toasts().len(), 1, "and toasted by the shell");
    let kept = model.contributions_task().and_then(|t| t.draft.employer.as_ref()).map(|e| e.tiers.len());
    assert_eq!(kept, Some(1), "the draft stays to be put right");
    model.refresh(&shell);
    assert_eq!(policy(&model, &shell, &id)?, before, "nothing changed");
    assert!(!shell.unsaved());
    Ok(())
}

/// Moved from the inline contribution's Remove and its question (#480): in the task a contribution is taken out of
/// the draft, which removes nothing; Cancel keeps it; only the confirm removes it.
#[test]
fn removing_a_contribution_asks_first_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    let first = before.contributions.first().map(|c| c.id.clone()).ok_or("a contribution")?;
    let key = contributions_draft(&model)?.recurring.first().map(|c| c.key()).ok_or("in the draft")?;
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Recurring(key)));
    model.refresh(&shell);
    assert_eq!(policy(&model, &shell, &id)?, before, "taking it out of the draft removed nothing");
    ask(&mut model, &mut shell, ContributionsIntent::Close);
    assert!(model.contributions_task().is_none());
    assert!(!shell.unsaved(), "Cancel keeps it");

    let (mut model, _) = on_pension(&mut shell)?;
    let key = contributions_draft(&model)?.recurring.first().map(|c| c.key()).ok_or("in the draft")?;
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Recurring(key)));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    model.refresh(&shell);
    let after = policy(&model, &shell, &id)?;
    assert!(!after.contributions.iter().any(|c| c.id == first), "the confirm removes it");
    assert_eq!(after.employer, before.employer, "and nothing else");
    assert!(model.accounts().iter().any(|a| a.id == id), "the account stays");
    Ok(())
}

/// Moved from the inline employer's Remove (#480): saved from the task.
#[test]
fn in_the_what_if_mode_a_contribution_change_is_held_and_never_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let (mut model, id) = on_pension(&mut shell)?;
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Employer));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    model.refresh(&shell);
    assert!(policy(&model, &shell, &id)?.employer.is_none(), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&shell);
    assert!(policy(&model, &shell, &id)?.employer.is_some(), "leaving the mode drops it");
    Ok(())
}

/// Moved from the inline new contribution form (#480): by keyboard, "Add a contribution" in the task puts the focus on
/// the new item's first field; taking it out again gives the focus back to the add button.
#[test]
fn the_keyboard_opens_the_contribution_form_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    add_form_takes_the_focus(&mut window, "Add a contribution", "Contribution 2: name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let reached = tab_to(&mut window, "Remove contribution 2");
    assert!(focused_name(&window).starts_with("Remove contribution 2"), "Tab reaches its Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Contribution 2: name").is_none(), "it is taken out of the draft");
    assert!(focused_name(&window).starts_with("Add a contribution"), "the focus goes back: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
}

/// Moved from the inline employer's Remove and its question (#480): in the task, Remove takes the employer's
/// contributions out of the draft, asking nothing since nothing is removed until the confirm, and the focus goes to
/// the control that adds them back.
#[test]
fn removing_the_employers_contributions_asks_nothing_and_gives_the_focus_to_the_button_that_adds_them_back() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let reached = tab_to(&mut window, "Remove the employer's contributions");
    let remove = focused_name(&window);
    assert!(remove.starts_with("Remove the employer's contributions"), "Tab reaches it: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "nothing is asked: nothing is removed yet");
    let back = focused_name(&window);
    assert!(back.starts_with("Add employer contributions"), "the focus goes to what adds them back: {back}");
    assert!(!shell.borrow().model.unsaved(), "nothing was removed");
}

/// The pension's policy in the current scenario, as `get_household` gives it: the stored JSON, not the screen's mirror.
fn raw_policy(shell: &ShellModel, id: &str) -> Got<Value> {
    let got = call(shell.session(), households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    let scenario = shell.scenario().ok_or("a current scenario")?;
    let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
    let found = scenarios.iter().find(|s| s.get("id") == Some(&json!(scenario))).ok_or("the current scenario")?;
    Ok(found.get("accounts").and_then(|a| a.get(id)).cloned().ok_or("the account's policy")?)
}

/// Gives the pension, in the current scenario, a policy with every shape a contribution can take: a share with a
/// yearly step-up, an amount with a fixed rise, the rules' maximum, a one-time amount with a fixed rise at an age, two
/// matching tiers and the pack's access method. Set through `set_policy` itself, as the CLI would.
fn full_policy(shell: &ShellModel, id: &str) -> Got<Value> {
    let policy = json!({
        "contributions": [
            {"id": "ellis-saving", "name": "Ellis contribution",
             "rule": {"PercentOfEarnings": {"percent": 0.08, "step_up": {"points_per_year": 0.01, "cap": 0.12}}},
             "start": "PlanStart", "end": {"AtRetirement": "ellis"}},
            {"id": "top-up", "name": "Top-up",
             "rule": {"FlatAmount": {"amount": 1200.0, "growth": {"Fixed": 0.02}}},
             "start": "PlanStart", "end": {"AtAge": [{"Person": "ellis"}, 60]}},
            {"id": "most", "name": "The most allowed", "rule": "PackMaximum",
             "start": "PlanStart", "end": {"AtRetirement": "ellis"}}
        ],
        "one_time": [
            {"id": "bonus", "name": "Bonus", "amount": 5000.0, "growth": {"Fixed": 0.03},
             "date": {"AtAge": [{"Person": "ellis"}, 58]}}
        ],
        "employer": {"fixed_percent": 0.04, "tiers": [
            {"employee_percent": 0.03, "match_percent": 1.0},
            {"employee_percent": 0.02, "match_percent": 0.5}
        ]},
        "pack": {"access_method": "drawdown"}
    });
    stored_policy(shell, id, policy)
}

/// Gives account `id`, in the current scenario, `policy` through `set_policy` itself, as the CLI would, and reads it
/// back as stored.
fn stored_policy(shell: &ShellModel, id: &str, policy: Value) -> Got<Value> {
    let scenario = shell.scenario().ok_or("a current scenario")?;
    let request = json!({"household": UK, "scenario": scenario, "kind": "account", "id": id, "policy": policy});
    call(shell.session(), "set_policy", request)?;
    raw_policy(shell, id)
}

/// Moved from the inline employer's committed edit (#480): saved from the task.
#[test]
fn a_change_through_the_screen_keeps_every_other_part_of_the_stored_policy() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let id = "ellis-dc";
    let before = full_policy(&shell, id)?;
    let (mut model, _) = on_pension(&mut shell)?;
    let mut next = contributions_draft(&model)?;
    next.employer.as_mut().ok_or("an employer")?.share = Some(0.05);
    ask(&mut model, &mut shell, ContributionsIntent::Edit(next));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert_eq!(model.problem(), None);
    assert!(model.contributions_task().is_none(), "{:?}", model.contributions_task().map(|t| &t.problems));
    let after = raw_policy(&shell, id)?;
    let mut expected = before.clone();
    expected["employer"]["fixed_percent"] = json!(0.05);
    assert_ne!(after, before, "the one value changed");
    assert_eq!(after, expected, "and nothing else did");
    Ok(())
}

/// Moved from the inline contribution's share (#480): typed in the task and saved.
#[test]
fn a_share_typed_into_a_contribution_with_a_step_up_keeps_the_step_up() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let before = full_policy(&shell, "ellis-dc")?;
    let (mut window, shell) = window_over(shell, View::Accounts);
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let share = "Contribution 1: share of earnings";
    let reached = tab_to(&mut window, share);
    assert!(focused_name(&window).starts_with(share), "Tab reaches the share: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("10").key(Key::Enter, Modifiers::NONE).idle(4);
    keyboard_press(&mut window, "Save the contributions");
    let after = raw_policy(&shell.borrow().model, "ellis-dc")?;
    let rule = |p: &Value| p["contributions"][0]["rule"]["PercentOfEarnings"].clone();
    assert!(rule(&after)["percent"].as_f64() > rule(&before)["percent"].as_f64(), "the share changed: {after}");
    assert_eq!(rule(&after)["step_up"], rule(&before)["step_up"], "and its step-up is kept");
    Ok(())
}

/// Moved from the inline contribution's kind of amount (#480): a switch held in the task, waiting for its amount, is
/// not carried into another scenario. The task belongs to its plan, so it closes; opened again, it shows the plan's
/// own share.
#[test]
fn a_kind_switch_held_in_one_scenario_is_dropped_when_the_scenario_changes() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let kind = "Contribution 1: amount";
    let reached = tab_to(&mut window, kind);
    assert_eq!(focused_name(&window), kind, "Tab reaches the amount's kind: {reached:?}");
    // Open the list, move to the next kind (a yearly amount) and pick it: the switch is held until it is typed.
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let amount = "Contribution 1: yearly amount, in today's money";
    assert!(window.by_label(amount).is_some(), "the switch is held, waiting for the amount");
    let other = {
        let model = &shell.borrow().model;
        let reading = read_household(model)?;
        let current = model.scenario().map(str::to_owned);
        reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| Some(s) != current.as_ref())
    };
    shell.borrow_mut().model.apply(Intent::SelectScenario(other.ok_or("another scenario")?));
    window.idle(4);
    assert!(window.by_label(amount).is_none(), "the other scenario does not show the held switch");
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    assert!(window.by_label(amount).is_none(), "nor does the task opened in it");
    assert!(window.by_label("Contribution 1: share of earnings").is_some(), "it shows its own share");
    Ok(())
}

/// The heading straight after the one whose name starts with `name` in `headings`, and whether it sits deeper.
fn below(headings: &[(String, Option<usize>)], name: &str) -> Option<(String, bool)> {
    let at = headings.iter().position(|(n, _)| n.starts_with(name))?;
    let (here, next) = (headings.get(at)?, headings.get(at + 1)?);
    Some((next.0.clone(), next.1 > here.1))
}

/// The screen over a fresh England household, with `prep` done to its model first, in a window whose every pass
/// measures first.
fn screen_with(prep: impl FnOnce(&mut AccountsModel, &mut ShellModel) -> Got<()>) -> Got<(tempfile::TempDir, Fixture)> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    prep(&mut model, &mut shell)?;
    let mut screen = AccountsScreen::default();
    screen.model = model;
    Ok((dir, measured_window(shell, move |ui, shell| screen.show(ui, shell))))
}

/// Moved from the inline details (#480): the hub and each task screen nest their headings and never skip a level; a
/// one-time contribution sits under "One-time contributions", and a balance's fields come straight after the account's
/// recorded balances.
#[test]
fn the_accounts_headings_nest_as_the_screen_does_and_never_skip_a_level() -> Got<()> {
    let (_dir, window) = screen_with(|_, _| Ok(()))?;
    let hub = headings_in_order(&window);
    // The chart's folded "About this chart" sits a level too deep, as on every hub with a folded chart: craft-ui's
    // Section has no level setting (#356): exempt only that heading, at level 4. Every other heading must still nest.
    let skipped: Vec<String> =
        skipped_levels(&hub).into_iter().filter(|s| !s.ends_with("then (\"About this chart\", Some(4))")).collect();
    assert_eq!(skipped, Vec::<String>::new(), "the hub skips no level but #356's: {hub:?}");

    let (_dir, window) = screen_with(|model, shell| {
        let id = pension_id(model)?;
        ask(model, shell, ContributionsIntent::Open);
        ask(model, shell, ContributionsIntent::Choose(id));
        ask(model, shell, ContributionsIntent::Add(ContributionKind::OneTime));
        Ok(())
    })?;
    let contributions = headings_in_order(&window);
    let one_time = below(&contributions, "One-time contributions");
    assert!(
        one_time.as_ref().is_some_and(|(n, deeper)| n == "One-time contribution 1" && *deeper),
        "{contributions:?}"
    );
    assert_eq!(skipped_levels(&contributions), Vec::<String>::new(), "no level skipped: {contributions:?}");

    let (_dir, window) = screen_with(|model, shell| {
        let id = pension_id(model)?;
        model.apply(shell, BalanceIntent::Open.into());
        model.apply(shell, BalanceIntent::Choose(id).into());
        Ok(())
    })?;
    let balances = headings_in_order(&window);
    let fields = below(&balances, "Recorded balances of ");
    assert!(fields.as_ref().is_some_and(|(n, _)| n.starts_with("New balance for ")), "{balances:?}");
    assert_eq!(skipped_levels(&balances), Vec::<String>::new(), "no level skipped: {balances:?}");

    let (_dir, window) = screen_with(|model, shell| {
        model.apply(shell, AccountsIntent::OpenAccountTask);
        Ok(())
    })?;
    let account = headings_in_order(&window);
    assert_eq!(skipped_levels(&account), Vec::<String>::new(), "no level skipped: {account:?}");
    Ok(())
}

/// The names of the nodes under `key` in the tree of `window`, its own included.
fn names_under(window: &Fixture, key: craft::ui::runtime::egui::access::NodeKey) -> Vec<String> {
    let tree = window.tree();
    let mut names = Vec::new();
    let mut pending = vec![key];
    while let Some(key) = pending.pop() {
        names.push(tree.name_of(key).unwrap_or_default().to_owned());
        pending.extend(tree.seen_children_of(key));
    }
    names
}

/// The group named `title` in `window`, and the names under it, its own included.
fn panel_names(window: &Fixture, title: &str) -> Got<Vec<String>> {
    let tree = window.tree();
    let panel = tree
        .with_role(Role::GROUP)
        .into_iter()
        .find(|key| tree.name_of(*key) == Some(title))
        .ok_or_else(|| format!("a group named by the panel's title, {title}"))?;
    Ok(names_under(window, panel))
}

/// The chart's title, grouped by role.
const CHART: &str = "Recorded balances by role, in the money of each month";

/// Moved from the inline details' table (#480): the chart is the hub's output, at level 2; an account's recorded
/// balances are a table in "Record a balance", at level 3, under the task's heading. Each sits in a panel titled once.
/// The chart's panel holds its own parts: its toggle, the total it adds up to and "Group balances", a way of viewing
/// it, outside "About this chart" (#480).
#[test]
fn a_chart_and_a_table_each_sit_in_a_panel_titled_once_at_the_level_their_heading_had() -> Got<()> {
    let (_dir, hub) = screen_with(|_, _| Ok(()))?;
    let mut table = String::new();
    let (_dir, task) = screen_with(|model, shell| {
        let id = pension_id(model)?;
        table = format!("Recorded balances of {}, in the money of each month", model.account_name(&id));
        model.apply(shell, BalanceIntent::Open.into());
        model.apply(shell, BalanceIntent::Choose(id).into());
        Ok(())
    })?;
    for (window, title, level) in [(&hub, CHART, 2), (&task, table.as_str(), 3)] {
        let headings = headings_in_order(window);
        let found: Vec<&(String, Option<usize>)> = headings.iter().filter(|(name, _)| name == title).collect();
        assert_eq!(found, [&(title.to_owned(), Some(level))], "one heading, at its level: {headings:?}");
        // The panel is a group named by its title, and the title is inside it, not above it.
        let inside = panel_names(window, title)?;
        assert_eq!(inside.iter().filter(|name| *name == title).count(), 2, "the group and its title: {inside:?}");
    }
    let inside = panel_names(&hub, CHART)?;
    assert!(inside.iter().any(|name| name == &format!("Show as table: {CHART}")), "{inside:?}");
    assert!(inside.iter().any(|name| name.starts_with("All accounts: ")), "{inside:?}");
    assert!(inside.iter().any(|name| name.starts_with("Group balances")), "{inside:?}");
    assert!(inside.iter().any(|name| name == "About this chart"), "{inside:?}");
    Ok(())
}

/// The names of the decisions the account task asks of its new account.
fn decision_names(model: &AccountsModel) -> Vec<String> {
    let fields = model.task().and_then(|task| model.task_decisions(task));
    fields.map(|f| f.fields.iter().map(|f| f.name.clone()).collect()).unwrap_or_default()
}

/// Opens the account task on a new account named `name` of `kind`, the household's first person's.
fn new_of_kind(model: &mut AccountsModel, shell: &mut ShellModel, name: &str, kind: &str) -> Got<()> {
    model.apply(shell, AccountsIntent::OpenAccountTask);
    let mut next = draft(model)?;
    next.name = name.to_owned();
    next.kind = kind.to_owned();
    next.owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    model.apply(shell, AccountsIntent::EditTask(next));
    Ok(())
}

/// A Workplace pension added through the task is given the policy answered in it in every scenario (#421). Its access
/// method is optional since #430 (uk.md §23.2), so nothing is said beside it before it is answered. Moved from the
/// inline add form (#480).
#[test]
fn a_workplace_pension_is_added_through_the_form_with_its_access_method_in_every_scenario() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    new_of_kind(&mut model, &mut shell, "New workplace pension", "uk.dc_workplace")?;
    assert!(decision_names(&model).contains(&"access_method".to_owned()), "the task asks how money is taken out");
    assert!(model.task_alerts().is_empty(), "nothing is said beside a field before an add is asked for");

    let mut next = draft(&model)?;
    next.policy.insert("access_method".to_owned(), json!("ufpls"));
    model.apply(&mut shell, AccountsIntent::EditTask(next));
    assert!(model.task_alerts().is_empty(), "an answered field says nothing more");
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "{:?} {:?}", task_problem(&model), model.problem());
    model.refresh(&shell);
    let id = model.accounts().iter().find(|a| a.name == "New workplace pension").map(|a| a.id.clone());
    let id = id.ok_or("the pension is listed")?;
    let got = call(shell.session(), households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
    assert!(!scenarios.is_empty());
    for scenario in scenarios {
        let method = scenario.pointer(&format!("/accounts/{id}/pack/access_method"));
        assert_eq!(method, Some(&json!("ufpls")), "{:?}", scenario.get("id"));
    }
    Ok(())
}

/// An account whose kind needs a policy field, added through the task (#421): before the field is answered the confirm
/// is refused and the task says so beside the field; answered, every scenario is given it. The test pack's pension
/// with a decision has such a field; no country pack does since #430. Moved from the inline add form (#480).
#[test]
fn an_account_whose_kind_needs_a_policy_field_waits_for_it_and_says_so_beside_it() -> Got<()> {
    const PAYOUT: &str = "How it pays out";
    let (_dir, mut shell) = sample_shell(sample::ID)?;
    let mut model = screen(&shell);
    new_of_kind(&mut model, &mut shell, "Decided pension", "flat.decided_pension")?;
    assert!(decision_names(&model).contains(&"payout".to_owned()), "the task asks how it pays out");
    assert!(model.task_alerts().is_empty(), "nothing is said beside a field before an add is asked for");

    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let problem = task_problem(&model);
    assert!(problem.as_ref().is_some_and(|p| p.contains(PAYOUT)), "the add waits for it: {problem:?}");
    let alert = model.task_alerts().remove("payout");
    assert!(alert.as_deref().is_some_and(|a| a.contains(PAYOUT)), "and says so beside the field: {alert:?}");
    assert!(!shell.unsaved(), "nothing was added");

    let mut next = draft(&model)?;
    next.policy.insert("payout".to_owned(), json!("income"));
    model.apply(&mut shell, AccountsIntent::EditTask(next));
    assert!(model.task_alerts().is_empty(), "an answered field says nothing more");
    assert!(task_problem(&model).is_none(), "and the notice at the top of the task goes: {:?}", task_problem(&model));
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "{:?} {:?}", task_problem(&model), model.problem());
    model.refresh(&shell);
    let id = model.accounts().iter().find(|a| a.name == "Decided pension").map(|a| a.id.clone());
    let id = id.ok_or("the pension is listed")?;
    let got = call(shell.session(), households::GET_HOUSEHOLD, json!({ "household": sample::ID }))?;
    let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
    assert!(!scenarios.is_empty());
    for scenario in scenarios {
        let payout = scenario.pointer(&format!("/accounts/{id}/pack/payout"));
        assert_eq!(payout, Some(&json!("income")), "{:?}", scenario.get("id"));
    }
    Ok(())
}

/// The task asks the decisions of the kind chosen, and a new kind brings its own, starting unanswered. Moved from the
/// inline add form (#480).
#[test]
fn changing_the_new_accounts_kind_swaps_its_policy_fields() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    new_of_kind(&mut model, &mut shell, "Swapped", "uk.dc_workplace")?;
    let to_kind = |model: &mut AccountsModel, shell: &mut ShellModel, kind: &str| -> Got<()> {
        let mut next = draft(model)?;
        next.kind = kind.to_owned();
        model.apply(shell, AccountsIntent::EditTask(next));
        Ok(())
    };
    to_kind(&mut model, &mut shell, "uk.sipp")?;
    assert!(model.task_alerts().is_empty(), "a newly chosen kind says nothing before an add is asked for");
    let mut next = draft(&model)?;
    next.policy.insert("access_method".to_owned(), json!("drawdown"));
    model.apply(&mut shell, AccountsIntent::EditTask(next));
    let pension = decision_names(&model);
    assert!(pension.contains(&"access_method".to_owned()), "{pension:?}");

    to_kind(&mut model, &mut shell, "uk.gia")?;
    let gia = decision_names(&model);
    assert!(!gia.is_empty() && !gia.contains(&"access_method".to_owned()), "the GIA's own fields: {gia:?}");
    let kept = draft(&model)?.policy;
    assert!(!kept.contains_key("access_method"), "the pension's answer is not carried over: {kept:?}");

    to_kind(&mut model, &mut shell, "uk.isa")?;
    assert!(decision_names(&model).is_empty(), "an ISA has no policy fields to ask");
    Ok(())
}

/// The label of the UK pension kinds' policy field `access_method`, optional and advanced since #430.
const ACCESS: &str = "How money is taken out";

/// By keyboard alone: the task folds the pension's access method under "Advanced", since it has a stated default
/// (#430, uk.md §23.2); Tab reaches its fold and opens it to show the field, and an add without an answer adds the
/// pension. Moved from the inline add form (#480), on a one-person household, so whose it is needs no answer.
#[test]
fn a_workplace_pension_is_added_by_keyboard_with_its_access_method_folded_away() -> Got<()> {
    let (_dir, shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (mut window, shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    let reached = tab_to(&mut window, "Name");
    assert!(focused_name(&window).starts_with("Name"), "Tab reaches the name: {reached:?}");
    window.type_text("Keyboard pension").key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(window.by_label(ACCESS).is_none(), "the default kind, a workplace pension, folds {ACCESS} away");
    // The kind's own facts come first, their relief method in a fold of its own; the decisions' fold is the next.
    for _ in 0..2 {
        let reached = tab_to(&mut window, "Advanced");
        assert!(focused_name(&window).starts_with("Advanced"), "Tab reaches a fold: {reached:?}");
    }
    window.key(Key::Enter, Modifiers::NONE).idle(30);
    assert!(window.by_label(ACCESS).is_some(), "Enter opens it, showing {ACCESS}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());

    let reached = tab_to(&mut window, "Add the account");
    assert!(focused_name(&window).starts_with("Add the account"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the task closes");
    assert!(shell.borrow().model.unsaved(), "the pension was added without an answer");
    Ok(())
}

/// The value the field labelled `label` shows, as the accessibility tree reads it.
fn shown_value(window: &Fixture, label: &str) -> Option<String> {
    window.by_label(label).and_then(|f| window.tree().value_of(f.node).map(str::to_owned))
}

/// How many controls are named `name`.
fn named_count(window: &Fixture, name: &str) -> usize {
    let tree = window.tree();
    tree.keys().into_iter().filter(|k| tree.name_of(*k) == Some(name)).count()
}

/// Opens the fold titled `fold` by keyboard, leaving the focus on it: a fold of advanced fields starts closed (#432).
/// The screen may have a field labelled `field` too, so the fold is open once Enter adds one, not takes it away.
fn reveal(window: &mut Fixture, fold: &str, field: &str) {
    let reached = tab_to(window, fold);
    assert!(focused_name(window).starts_with(fold), "Tab reaches {fold}: {reached:?}");
    let before = named_count(window, field);
    window.key(Key::Enter, Modifiers::NONE).idle(30);
    if named_count(window, field) < before {
        window.key(Key::Enter, Modifiers::NONE).idle(30);
    }
    assert!(named_count(window, field) > 0, "{fold} shows {field}");
}

/// The fold of a new account's settings and its kind's advanced facts.
const SETTINGS_FOLD: &str = "Advanced: new account";
/// The fold of a new account's advanced decisions in every plan.
const DECISIONS_FOLD: &str = "Advanced: decisions in every plan";

/// What is typed into a policy field belongs to the kind it was typed for: after the kind changes and comes back, or
/// the task is closed and opened again, the field shows only what the draft holds, which is what a confirm sends.
/// Moved from the inline add form (#480).
#[test]
fn a_policy_field_typed_for_one_kind_is_not_shown_after_the_kind_changes_or_the_form_reopens() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let shell = Rc::new(RefCell::new(shell));
    let screen = Rc::new(RefCell::new(AccountsScreen::default()));
    let (drawn, on) = (screen.clone(), shell.clone());
    let mut window = Fixture::new(move |ui| drawn.borrow_mut().show(ui, &mut on.borrow_mut()));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let apply = |intent: AccountsIntent| screen.borrow_mut().model.apply(&mut shell.borrow_mut(), intent);
    let to_kind = |kind: &str| -> Got<()> {
        let mut next = draft(&screen.borrow().model)?;
        next.kind = kind.to_owned();
        apply(AccountsIntent::EditTask(next));
        Ok(())
    };
    let dividends = "Dividend yield";
    let held = |screen: &Rc<RefCell<AccountsScreen>>| {
        screen.borrow().model.task().and_then(|t| t.draft.policy.get("dividend_yield").cloned())
    };
    apply(AccountsIntent::OpenAccountTask);
    to_kind("uk.gia")?;
    window.idle(4);
    reveal(&mut window, DECISIONS_FOLD, dividends);
    let reached = tab_to(&mut window, dividends);
    assert!(focused_name(&window).starts_with(dividends), "Tab reaches the field: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("3").key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(held(&screen).is_some(), "the typed yield is in the draft");

    to_kind("uk.isa")?;
    window.idle(4);
    to_kind("uk.gia")?;
    window.idle(4);
    assert_eq!(held(&screen), None, "the draft starts afresh with the kind");
    reveal(&mut window, DECISIONS_FOLD, dividends);
    let shown = shown_value(&window, dividends).unwrap_or_default();
    assert!(!shown.contains('3'), "so the field shows nothing typed for the old draft: {shown:?}");

    // Closed and opened again on the same kind: the pension's own facts start afresh too.
    apply(AccountsIntent::CloseTask);
    window.idle(4);
    apply(AccountsIntent::OpenAccountTask);
    window.idle(4);
    let drawdown = "Amount already in drawdown";
    reveal(&mut window, SETTINGS_FOLD, drawdown);
    let reached = tab_to(&mut window, drawdown);
    assert!(focused_name(&window).starts_with(drawdown), "Tab reaches the field: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("500").key(Key::Enter, Modifiers::NONE).idle(4);
    let typed = |screen: &Rc<RefCell<AccountsScreen>>| {
        screen.borrow().model.task().and_then(|t| t.draft.pack.get("crystallised").cloned())
    };
    assert!(typed(&screen).is_some(), "the typed amount is in the draft");
    apply(AccountsIntent::CloseTask);
    window.idle(4);
    apply(AccountsIntent::OpenAccountTask);
    window.idle(4);
    assert_eq!(typed(&screen), None, "a reopened task starts afresh");
    reveal(&mut window, SETTINGS_FOLD, drawdown);
    let shown = shown_value(&window, drawdown).unwrap_or_default();
    assert!(!shown.contains("500"), "and shows nothing typed before it closed: {shown:?}");

    // A field two kinds share (#423): typed on the workplace pension, it does not follow the switch to a SIPP.
    let reached = tab_to(&mut window, drawdown);
    assert!(focused_name(&window).starts_with(drawdown), "Tab reaches the field: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("500").key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(typed(&screen).is_some(), "the typed amount is in the draft");
    to_kind("uk.sipp")?;
    window.idle(4);
    reveal(&mut window, SETTINGS_FOLD, drawdown);
    assert!(window.by_label(drawdown).is_some(), "a SIPP asks it too");
    assert_eq!(typed(&screen), None, "the SIPP's draft starts afresh");
    let shown = shown_value(&window, drawdown).unwrap_or_default();
    assert!(!shown.contains("500"), "and its field shows nothing typed for the pension: {shown:?}");
    Ok(())
}

// ---- the hub (docs/ui-style-guide.md §2, §7, #480) ----

/// The hub's output and tiles, as the tree has them: the chart's panel, then each tile's.
fn accounts_hub(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, "Recorded balances by", &[ACCOUNT_TILE, BALANCE_TILE, CONTRIBUTIONS_TILE])
}

#[test]
fn the_hub_holds_the_chart_then_its_three_tiles_and_nothing_else() -> Got<()> {
    let (_dir, window, _shell) = window(View::Accounts)?;
    let (chart, tiles) = accounts_hub(&window)?;
    assert!(tiles.iter().all(|(_, tile)| tile.top() >= chart.bottom()), "the tiles are under the chart");
    let parts = screen_parts(&window, "Accounts")?;
    let label = Some(Role::Node(AccessRole::Label));
    let group = Some(Role::Node(AccessRole::Group));
    // The pair's tabs and the screen's own heading, which every screen of the pair has, then its notices, which are
    // text alone, then the chart and the three tiles.
    let frame = |(role, name): &&(Option<Role>, String)| {
        (*role == Some(Role::Node(AccessRole::TabList)) && name == "Assets and debts views")
            || (*role == Some(Role::Node(AccessRole::Heading)) && name == "Accounts")
    };
    let mut rest = parts.iter().skip_while(frame);
    let after_notices: Vec<&(Option<Role>, String)> = rest.by_ref().skip_while(|(role, _)| *role == label).collect();
    let shown: Vec<String> = after_notices.iter().map(|(role, name)| format!("{role:?} {name}")).collect();
    assert_eq!(after_notices.len(), 4, "the chart and three tiles, and nothing else: {shown:?}");
    let chart_first =
        after_notices.first().is_some_and(|(role, name)| *role == group && name.starts_with("Recorded balances by"));
    assert!(chart_first, "the chart comes first: {shown:?}");
    assert!(after_notices.iter().skip(1).all(|(role, _)| *role == group), "then groups: {shown:?}");
    let tiles_then: Vec<&str> = after_notices.iter().skip(1).map(|(_, name)| name.as_str()).collect();
    assert_eq!(tiles_then, [ACCOUNT_TILE, BALANCE_TILE, CONTRIBUTIONS_TILE], "in reading order: {shown:?}");
    Ok(())
}

/// The lead's ruling: at the reference window size, 1920×1080, the tiles are seen without scrolling (ui-style-guide
/// §2).
#[test]
fn the_tiles_are_in_view_without_scrolling_at_1920_by_1080() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Accounts)?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (_, tiles) = accounts_hub(&window)?;
    assert_eq!(tiles.len(), 3, "the three tiles are drawn: {tiles:?}");
    // In view means inside the screen's own region, above the status bar, not merely inside the window (#498 review).
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Accounts"))
        .and_then(|k| tree.bounds_of(k))
        .ok_or("the screen's region")?;
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert!(tiles.iter().all(|(_, tile)| tile.bottom() <= region.bottom()), "each ends in view: {tiles:?} {region:?}");
    Ok(())
}

#[test]
fn each_tile_opens_its_own_task_in_the_hub_s_place_and_back_gives_the_focus_to_it() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Accounts)?;
    for (tile, heading) in TILES {
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert_eq!(focused_name(&window), heading, "{tile} opens its own task");
        assert!(accounts_hub(&window).is_err(), "the task takes the hub's place");
        let reached = tab_to(&mut window, "Back to Accounts");
        assert!(focused_name(&window).starts_with("Back to Accounts"), "Tab reaches Back: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(focused_name(&window).starts_with(tile), "Back gives the focus to {tile}: {}", focused_name(&window));
    }
    Ok(())
}

#[test]
fn the_keyboard_goes_from_the_chart_to_each_tile_in_reading_order() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Accounts)?;
    let (chart, tiles) = accounts_hub(&window)?;
    // Where each Tab lands on the screen, from the top bar round to the first tile's second visit.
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
    let on_chart: Vec<usize> =
        landed.iter().enumerate().filter(|(_, (_, rect))| chart.contains_rect(*rect)).map(|(at, _)| at).collect();
    // A tile's button is named by its title (it can scroll into view as it takes the focus, so not found by place).
    assert_eq!(tiles.len(), 3, "three tiles are drawn: {tiles:?}");
    let tile_at = |title: &str| landed.iter().position(|(name, _)| name.starts_with(title));
    let names: Vec<&str> = landed.iter().map(|(n, _)| n.as_str()).collect();
    let (Some(first), Some(last)) = (on_chart.first(), on_chart.last()) else {
        return Err(format!("Tab reaches the chart: {names:?}").into());
    };
    let at: Vec<usize> = [ACCOUNT_TILE, BALANCE_TILE, CONTRIBUTIONS_TILE]
        .iter()
        .map(|t| tile_at(t).ok_or_else(|| format!("Tab reaches {t}: {names:?}")))
        .collect::<Result<_, _>>()?;
    let reached: Vec<&str> = on_chart.iter().filter_map(|at| names.get(*at).copied()).collect();
    assert!(reached.iter().any(|n| n.starts_with("Group balances")), "the grouping is in the chart: {reached:?}");
    assert!(on_chart.len() > 1, "the chart's own controls are reached: {names:?}");
    assert!(*last < at[0] && at[0] < at[1] && at[1] < at[2], "the chart, then the tiles in reading order: {names:?}");
    // Nothing else is reached between them.
    let between: Vec<&str> = (*first..=at[2])
        .filter(|i| !on_chart.contains(i) && !at.contains(i))
        .filter_map(|i| names.get(i).copied())
        .collect();
    assert_eq!(between, Vec::<&str>::new(), "{names:?}");
    Ok(())
}

/// "Group balances" is a way of viewing the output, in its panel: chosen by keyboard, the chart is grouped by owner,
/// the focus stays on the choice, and nothing in the household changes.
#[test]
fn group_balances_regroups_the_chart_by_keyboard_and_changes_nothing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let generation = shell.borrow().model.generation();
    let reached = tab_to(&mut window, "Group balances");
    assert!(focused_name(&window).starts_with("Group balances"), "Tab reaches the choice: {reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let owner = "Recorded balances by owner, in the money of each month";
    assert!(panel_names(&window, owner).is_ok(), "the chart is grouped by owner");
    assert!(panel_names(&window, CHART).is_err(), "and no longer by role");
    assert!(focused_name(&window).starts_with("Group balances"), "the focus stays: {}", focused_name(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing in the household changed");
    Ok(())
}

/// "About this chart" holds the chart's notes, closed at first: the line on reading it, and each account it leaves
/// out for having no balance recorded (rule 15).
#[test]
fn about_this_chart_holds_its_notes_and_names_an_account_left_off_the_chart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let mut next = draft(&model)?;
    next.name = "Unrecorded".to_owned();
    next.owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    model.apply(&mut shell, AccountsIntent::EditTask(next));
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "added with no balance: {:?}", task_problem(&model));
    let (mut window, _shell) = window_over(shell, View::Accounts);
    let left_off = "Unrecorded has no balance recorded, so it is not on the chart.";
    assert!(!shown_texts(&window).iter().any(|t| t == left_off), "the fold starts closed");
    press(&mut window, "About this chart")?;
    let texts = shown_texts(&window);
    assert!(texts.iter().any(|t| t == left_off), "open, it names the account: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Each line is a series")), "and says how to read the chart: {texts:?}");
    Ok(())
}

/// The texts the window shows.
fn shown_texts(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The contributions task's "About contributions" fold holds the two lines the inline contributions said (#480):
/// that the rules' limits apply when projected, and that a contribution's yearly rise is kept as it is. Closed at
/// first; a line outside it says so when the account's contributions rise in a way the task does not show.
#[test]
fn about_contributions_holds_the_limits_and_the_yearly_rise_and_a_line_outside_says_when_it_applies() -> Got<()> {
    let limits = "The rules' yearly limits apply when the plan is projected.";
    let rise = "How a contribution rises each year is kept as it is";
    let applies = "A contribution here changes each year in a way this task keeps but does not show";
    let (_dir, mut window, shell) = window(View::Accounts)?;
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let texts = shown_texts(&window);
    assert!(!texts.iter().any(|t| t == limits), "the fold starts closed: {texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with(applies)), "the sample's share has no step-up: {texts:?}");
    keyboard_press(&mut window, "About contributions");
    let texts = shown_texts(&window);
    assert!(texts.iter().any(|t| t == limits), "the limits: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with(rise)), "and the yearly rise: {texts:?}");
    assert!(!shell.borrow().model.unsaved());

    let (_dir, shell) = uk_shell()?;
    full_policy(&shell, "ellis-dc")?;
    let (mut window, _shell) = window_over(shell, View::Accounts);
    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let texts = shown_texts(&window);
    assert!(texts.iter().any(|t| t.starts_with(applies)), "a step-up is said outside the fold: {texts:?}");
    Ok(())
}

/// With no plan the contributions tile stays, saying it needs a plan first, and its task says why, refuses its confirm
/// for that reason, and links to Plans, where a plan is made (rule 15). The link gives Plans' heading the focus and
/// says the view, and leaves no focus waiting on Accounts (rule 21, #497 review).
#[test]
fn with_no_plan_the_contributions_tile_says_it_needs_one_and_its_task_links_to_plans() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let mut household = uk_household()?;
    household["scenarios"] = json!([]);
    let dir = tempfile::tempdir()?;
    Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
    shell.apply(Intent::Open(Source::Stored(UK.to_owned())));
    assert_eq!(shell.scenario(), None, "the household has no plan");
    let (mut window, shell) = window_over(shell, View::Accounts);
    let (_, tiles) = accounts_hub(&window)?;
    assert!(tiles.iter().any(|(name, _)| name == CONTRIBUTIONS_TILE), "the tile stays: {tiles:?}");
    let texts = shown_texts(&window);
    assert!(texts.iter().any(|t| t == "Needs a plan first"), "and says what it needs: {texts:?}");

    add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
    let texts = shown_texts(&window);
    assert!(texts.iter().any(|t| t.starts_with("The household has no plan")), "the task says why: {texts:?}");
    // Its confirm is refused for the plan it lacks, not as though the plan held no contributions.
    keyboard_press(&mut window, "Save the contributions");
    let texts = shown_texts(&window);
    let refused = "The household has no plan, so nothing was saved.";
    assert!(texts.iter().any(|t| t.starts_with(refused)), "the confirm says why: {texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("This plan holds no contributions")), "and nothing else: {texts:?}");

    // The link takes the focus away with it: Plans' heading takes it, and the view is said (rule 21).
    let reached = tab_to(&mut window, "Go to Plans");
    assert!(focused_name(&window).starts_with("Go to Plans"), "Tab reaches the link: {reached:?}");
    let said = said_after(&mut window, 6, |w| {
        w.key(Key::Enter, Modifiers::NONE);
    });
    assert_eq!(shell.borrow().model.view(), View::Scenarios, "the link goes to Plans");
    let title = View::Scenarios.title();
    assert_eq!(focused_name(&window), title, "the screen's heading takes the focus");
    assert!(said.iter().any(|s| s == title), "and its title is said: {said:?}");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");

    // Coming back to Accounts later, no focus is waiting to jump to the contributions tile.
    shell.borrow_mut().model.apply(Intent::Show(View::Accounts));
    window.idle(6);
    let focus = focused_name(&window);
    assert!(!focus.starts_with(CONTRIBUTIONS_TILE), "nothing jumps to the tile: {focus}");
    Ok(())
}

/// The line outside "About contributions" is said for each way a contribution can change each year that the task keeps
/// but does not show, each alone in the plan: a share with a yearly step-up, an amount with a fixed rise, and a one-time
/// amount that is flat or rises at a fixed rate. An amount that grows with prices alone, as the task sets a new one, says nothing (#480 review).
#[test]
fn the_line_outside_about_contributions_is_said_for_each_kept_yearly_change_and_not_for_prices() -> Got<()> {
    let applies = "A contribution here changes each year in a way this task keeps but does not show";
    let recurring = |growth: Value| {
        json!({"contributions": [{"id": "top-up", "name": "Top-up",
            "rule": {"FlatAmount": {"amount": 1200.0, "growth": growth}},
            "start": "PlanStart", "end": {"AtRetirement": "ellis"}}],
            "one_time": [], "pack": {"access_method": "drawdown"}})
    };
    let one_time = |growth: Value| {
        json!({"one_time": [{"id": "bonus", "name": "Bonus", "amount": 5000.0, "growth": growth,
            "date": {"AtAge": [{"Person": "ellis"}, 58]}}],
            "contributions": [], "pack": {"access_method": "drawdown"}})
    };
    let prices = json!({"Inflation": {"floor": null, "cap": null}});
    let share = json!({"contributions": [{"id": "saving", "name": "Saving",
        "rule": {"PercentOfEarnings": {"percent": 0.05, "step_up": {"points_per_year": 0.01, "cap": 0.08}}},
        "start": "PlanStart", "end": {"AtRetirement": "ellis"}}],
        "one_time": [], "pack": {"access_method": "drawdown"}});
    let cases = [
        ("a share with a yearly step-up", share, true),
        ("an amount with a fixed rise", recurring(json!({"Fixed": 0.02})), true),
        ("a one-time amount that is flat", one_time(json!("None")), true),
        ("a one-time amount with a fixed rise", one_time(json!({"Fixed": 0.03})), true),
        ("an amount that grows with prices", recurring(prices.clone()), false),
        ("a one-time amount that grows with prices", one_time(prices), false),
    ];
    for (what, policy, said) in cases {
        let (_dir, shell) = uk_shell()?;
        stored_policy(&shell, "ellis-dc", policy)?;
        let (mut window, _shell) = window_over(shell, View::Accounts);
        add_form_takes_the_focus(&mut window, CONTRIBUTIONS_TILE, CONTRIBUTIONS_HEADING);
        let texts = shown_texts(&window);
        assert_eq!(texts.iter().any(|t| t.starts_with(applies)), said, "{what}: {texts:?}");
    }
    Ok(())
}

/// #595: the chart's groups are named in the household's pack's words: the US pack's for US accounts, and the UK pack
/// keeps its own. The screen names none itself.
#[test]
fn the_accounts_chart_groups_use_the_household_s_packs_names() -> Got<()> {
    let series = |id: &str| -> Got<Vec<String>> {
        let (_dir, shell) = sample_shell(id)?;
        Ok(screen(&shell).recorded().series.into_iter().map(|(name, _)| name).collect())
    };
    let us = series(sample::US_ILLINOIS_COUPLE)?;
    for named in ["Tax-deferred retirement accounts", "Roth accounts", "Health savings accounts"] {
        assert!(us.iter().any(|n| n == named), "{named} in {us:?}");
    }
    assert!(!us.iter().any(|n| n == "Pensions" || n == "Tax-free savings"), "no UK words for US accounts: {us:?}");
    let uk = series(UK)?;
    for named in ["Pensions", "Tax-free savings"] {
        assert!(uk.iter().any(|n| n == named), "{named} in {uk:?}");
    }
    assert!(!uk.iter().any(|n| n == "Roth accounts"), "{uk:?}");
    Ok(())
}
