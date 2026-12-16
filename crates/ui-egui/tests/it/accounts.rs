//! The Accounts screen: its view model run headless over a UK household built through ops (docs/07 §11.7 C11), the
//! typed results it reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::RegionGuard;
use crate::outline::{headings_in_order, skipped_levels};
use crate::uk::measured_window;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, call, edit, households, sample};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::accounts::{
    AccountsIntent, AccountsModel, Adding, BalanceDraft, ContributionDraft, Place, PolicyPart, RuleKind,
};
use retirecraft_ui::screens::accounts_view::AccountsScreen;
use retirecraft_ui::screens::data::{AccountPolicyItem, ContributionRule, HouseholdResult, Kinds};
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
fn screen(shell: &ShellModel) -> AccountsModel {
    let mut model = AccountsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

fn names(model: &AccountsModel) -> Vec<String> {
    model.accounts().iter().map(|a| a.name.clone()).collect()
}

/// Opens the add form, names the account and gives it a kind and a balance, and adds it.
fn add(model: &mut AccountsModel, shell: &mut ShellModel, name: &str, balance: f64) -> Got<()> {
    model.apply(shell, AccountsIntent::OpenAdd);
    let mut draft = model.new_account().cloned().ok_or("the form opens with a draft")?;
    draft.name = name.to_owned();
    draft.kind = "uk.cash".to_owned();
    draft.balance = Some(balance);
    model.apply(shell, AccountsIntent::EditNew(draft));
    model.apply(shell, AccountsIntent::Add);
    if let Some(problem) = model.problem() {
        return Err(problem.to_owned().into());
    }
    model.refresh(shell);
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

#[test]
fn adding_an_account_lists_it_and_it_is_unsaved() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = names(&model);
    add(&mut model, &mut shell, "Rainy day", 1_000.0).expect("the account is added");
    let after = names(&model);
    assert!(after.contains(&"Rainy day".to_owned()) && after.len() > before.len(), "{after:?}");
    assert!(shell.unsaved(), "the change waits to be saved");
    assert!(model.total() > 0.0);
    assert!(model.take_said().iter().any(|s| s.contains("Rainy day")), "the addition is announced");
}

#[test]
fn an_account_without_a_name_is_not_added_and_the_screen_says_and_announces_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let before = names(&model);
    model.apply(&mut shell, AccountsIntent::OpenAdd);
    model.take_said();
    model.apply(&mut shell, AccountsIntent::Add);
    let problem = model.problem().map(str::to_owned);
    assert!(problem.is_some(), "the screen says why");
    let said = model.take_said();
    assert!(problem.is_some_and(|p| said.contains(&p)), "and announces it: {said:?}");
    model.refresh(&shell);
    assert_eq!(names(&model), before);
    assert!(!shell.unsaved());
}

#[test]
fn an_edit_the_household_refuses_is_toasted_by_the_shell_and_not_announced_again_by_the_screen() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let pension = model.accounts().iter().find(|a| a.kind == "uk.dc_workplace").cloned().expect("a workplace pension");
    // An ISA has no relief method: the pension's pack facts don't fit the new kind, so the commit is refused.
    let mut changed = pension;
    changed.kind = "uk.isa".to_owned();
    model.take_said();
    shell.take_toasts();
    model.apply(&mut shell, AccountsIntent::Update(changed));
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "the shell toasts it once: {toasts:?}");
    assert!(model.problem().is_some(), "the screen says why");
    assert!(model.take_said().is_empty(), "and does not announce it a second time");
    assert!(!shell.unsaved(), "nothing changed");
}

#[test]
fn recording_a_balance_changes_the_balance_series() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let account = model.accounts().first().cloned().expect("an account");
    let latest = account.latest().expect("a recorded balance");
    let before = model.recorded();
    model.apply(&mut shell, AccountsIntent::Select(account.id.clone()));
    let later = Month { year: latest.as_of.year + 1, month: latest.as_of.month };
    let draft = BalanceDraft { as_of: later, balance: Some(latest.balance * 2.0 + 1.0), cost_basis: None };
    model.apply(&mut shell, AccountsIntent::EditBalance(draft));
    model.apply(&mut shell, AccountsIntent::Record);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&shell);
    let after = model.recorded();
    assert!(after.months.contains(&later) && !before.months.contains(&later), "the new month is in the series");
    assert!(model.selected().is_some_and(|a| a.observations.len() > account.observations.len()));
}

#[test]
fn removing_an_account_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&shell);
    let account = model.accounts().first().cloned().expect("an account");
    let generation = shell.generation();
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

#[test]
fn in_the_what_if_mode_an_edit_the_copy_refuses_is_not_held_and_not_announced_as_done() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&shell);
    let pension = model.accounts().iter().find(|a| a.kind == "uk.dc_workplace").cloned().expect("a workplace pension");
    // An ISA has no relief method: the pension's pack facts don't fit the new kind, so the edit is refused.
    let mut changed = pension.clone();
    changed.kind = "uk.isa".to_owned();
    model.take_said();
    shell.take_toasts();
    model.apply(&mut shell, AccountsIntent::Update(changed));
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once, as in the normal mode: {toasts:?}");
    assert!(model.problem().is_some(), "the screen says why");
    assert!(model.take_said().is_empty(), "nothing is announced as done");
    // A later edit is still held and shown: the refused one did not block the replay.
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

#[test]
fn the_accounts_screen_names_its_controls_and_the_runtime_finds_nothing_wrong() {
    let (_dir, window, shell) = window(View::Accounts).expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert!(window.by_label("Add an account").is_some(), "the add button is named by its label");
    let accounts = shell.borrow().model.household().map(str::to_owned);
    assert_eq!(accounts.as_deref(), Some(UK));
    let tree = window.tree();
    let buttons = tree.with_role(Role::Node(AccessRole::Button));
    let named: Vec<String> = buttons.iter().filter_map(|k| tree.name_of(*k).map(str::to_owned)).collect();
    assert!(named.iter().all(|n| !n.is_empty()), "every button has a name: {named:?}");
}

#[test]
fn the_keyboard_opens_the_add_form_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    let reached = tab_to(&mut window, "Add an account");
    assert!(focused_name(&window).starts_with("Add an account"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the account").is_some(), "Enter opens the form");
    assert!(focused_name(&window).starts_with("Name"), "the focus goes to its first field: {}", focused_name(&window));
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the account").is_none(), "Cancel closes the form");
    assert!(focused_name(&window).starts_with("Add an account"), "the focus goes back: {}", focused_name(&window));
}

/// Tabs to `add`, presses Enter and checks the form it opens has the focus on `first`. In a window from
/// [`measured_window`] every pass measures first, so the focus must wait for the real run (#212).
pub fn add_form_takes_the_focus(window: &mut Fixture, add: &str, first: &str) {
    let reached = tab_to(window, add);
    assert!(focused_name(window).starts_with(add), "Tab reaches {add}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(window).starts_with(first), "{add} puts the focus on {first}: {}", focused_name(window));
}

#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = AccountsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, "Add an account", "Name");
    Ok(())
}

#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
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
}

#[test]
fn a_fee_outside_its_range_is_refused_with_an_alert_and_changes_nothing() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    let generation = shell.borrow().model.generation();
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
/// left with Tab, the field reverts and a screen reader would never hear why (#317). Once, not every frame.
#[test]
fn a_fee_outside_its_range_left_with_tab_is_announced_once() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    let generation = shell.borrow().model.generation();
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

    let mut renamed = model.accounts().iter().find(|a| a.name != "Rainy day").cloned().ok_or("another account")?;
    renamed.name = "Renamed pot".to_owned();
    model.apply(&mut shell, AccountsIntent::Update(renamed));
    assert_eq!(model.problem(), None);
    // The code is in the warning's details line, under its sentence (#306).
    assert!(model.warnings().iter().any(|w| w.details.contains(SKIPPED)), "the rename warns the same, and shows it");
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

#[test]
fn a_warning_that_went_away_and_came_back_is_announced_again() -> Got<()> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    break_figures(&dir)?;
    add(&mut model, &mut shell, "Rainy day", 1_000.0)?;
    assert_eq!(warned(&model.take_said()), 1, "the first edit's warning is announced");
    // The cause is fixed: an edit of another operation returns no warning.
    std::fs::remove_file(dir.path().join("figures"))?;
    let mut renamed = model.accounts().iter().find(|a| a.name != "Rainy day").cloned().ok_or("another account")?;
    renamed.name = "Renamed pot".to_owned();
    model.apply(&mut shell, AccountsIntent::Update(renamed));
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

#[test]
fn a_share_of_earnings_is_written_with_the_regions_decimal_separator() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let mut household = uk_household()?;
    for scenario in household["scenarios"].as_array_mut().ok_or("the sample has scenarios")? {
        let Some(policy) = scenario["accounts"].get_mut("ellis-dc") else { continue };
        policy["contributions"][0]["rule"]["PercentOfEarnings"]["percent"] = json!(0.055);
        policy["employer"]["fixed_percent"] = json!(0.045);
    }
    let dir = tempfile::tempdir()?;
    Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
    shell.apply(Intent::Open(Source::Stored(UK.to_owned())));
    let model = screen(&shell);

    let _region = RegionGuard::set("de-DE");
    let (_, lines) = model.contributions(&shell, "ellis-dc").ok_or("the scenario has contributions")?;
    let texts: Vec<&str> = lines.iter().map(|l| l.what.as_str()).collect();
    for share in ["5,5", "4,5"] {
        assert!(texts.iter().any(|t| t.contains(share)), "{share} is written with a comma: {texts:?}");
    }
    assert!(texts.iter().all(|t| !t.contains("5.5") && !t.contains("4.5")), "and never with a point: {texts:?}");
    Ok(())
}

/// The screen's model over `shell`, showing the workplace pension: the account the sample's scenarios contribute to.
fn on_pension(shell: &mut ShellModel) -> Got<(AccountsModel, String)> {
    let mut model = screen(shell);
    let id = model.accounts().iter().find(|a| a.kind == "uk.dc_workplace").map(|a| a.id.clone()).ok_or("a pension")?;
    model.apply(shell, AccountsIntent::Select(id.clone()));
    Ok((model, id))
}

fn policy(model: &AccountsModel, shell: &ShellModel, id: &str) -> Got<AccountPolicyItem> {
    Ok(model.policy(shell, id).cloned().ok_or("the scenario has a policy for the account")?)
}

#[test]
fn a_changed_share_of_earnings_goes_through_set_policy_into_the_current_scenario_only() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    let mut next = before.clone();
    let first = next.contributions.first_mut().ok_or("the pension has a contribution")?;
    let ContributionRule::PercentOfEarnings { percent, .. } = &mut first.rule else { return Err("a share".into()) };
    let was = *percent;
    *percent = was + 0.02;
    model.take_said();
    model.apply(&mut shell, AccountsIntent::SetContributions(next));
    assert_eq!(model.problem(), None);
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

#[test]
fn adding_a_contribution_adds_it_and_without_a_name_it_is_refused_beside_the_contributions() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?.contributions.len();
    model.apply(&mut shell, AccountsIntent::OpenAddContribution(Adding::Recurring));
    let Some(ContributionDraft::Recurring { start, end, .. }) = model.new_contribution().cloned() else {
        return Err("the form opens with a recurring draft".into());
    };
    model.take_said();
    model.apply(&mut shell, AccountsIntent::AddContribution);
    assert!(model.problem().is_some() && model.place() == Place::Contributions, "said beside the contributions");
    assert!(!model.take_said().is_empty(), "and announced");
    assert!(!shell.unsaved(), "nothing changed");

    let draft = ContributionDraft::Recurring {
        name: "Top-up".to_owned(),
        rule: RuleKind::Amount,
        value: Some(1_200.0),
        start,
        end,
    };
    model.apply(&mut shell, AccountsIntent::EditContribution(draft));
    model.apply(&mut shell, AccountsIntent::AddContribution);
    assert_eq!(model.problem(), None);
    assert!(model.new_contribution().is_none(), "the form closes");
    model.refresh(&shell);
    let after = policy(&model, &shell, &id)?;
    assert!(after.contributions.len() > before && after.contributions.iter().any(|c| c.name == "Top-up"));
    let (_, lines) = model.contributions(&shell, &id).ok_or("a scenario")?;
    assert!(lines.iter().any(|l| l.name == "Top-up"), "it is shown in words");
    Ok(())
}

#[test]
fn a_contribution_the_operation_refuses_is_said_beside_the_contributions_and_changes_nothing() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    model.apply(&mut shell, AccountsIntent::OpenAddContribution(Adding::Tier));
    // A tier must cover some of the earnings: the household's checks refuse one that covers none.
    let draft = ContributionDraft::Tier { employee_percent: Some(0.0), match_percent: Some(0.5) };
    model.apply(&mut shell, AccountsIntent::EditContribution(draft));
    shell.take_toasts();
    model.apply(&mut shell, AccountsIntent::AddContribution);
    assert!(model.problem().is_some() && model.place() == Place::Contributions, "said beside the contributions");
    assert_eq!(shell.take_toasts().len(), 1, "and toasted by the shell");
    assert!(model.new_contribution().is_some(), "the draft stays to be put right");
    model.refresh(&shell);
    assert_eq!(policy(&model, &shell, &id)?, before, "nothing changed");
    assert!(!shell.unsaved());
    Ok(())
}

#[test]
fn removing_a_contribution_asks_first_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, id) = on_pension(&mut shell)?;
    let before = policy(&model, &shell, &id)?;
    let first = before.contributions.first().map(|c| c.id.clone()).ok_or("a contribution")?;
    model.apply(&mut shell, AccountsIntent::AskRemoveContribution(PolicyPart::Recurring(first.clone())));
    assert!(model.removal().is_some(), "the question is asked");
    model.refresh(&shell);
    assert_eq!(policy(&model, &shell, &id)?, before, "asking removed nothing");
    model.apply(&mut shell, AccountsIntent::CancelRemove);
    assert!(model.removal().is_none() && model.removing().is_none());
    assert!(!shell.unsaved(), "Keep it keeps it");

    model.apply(&mut shell, AccountsIntent::AskRemoveContribution(PolicyPart::Recurring(first.clone())));
    model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    model.refresh(&shell);
    let after = policy(&model, &shell, &id)?;
    assert!(!after.contributions.iter().any(|c| c.id == first), "the confirm removes it");
    assert_eq!(after.employer, before.employer, "and nothing else");
    assert!(model.accounts().iter().any(|a| a.id == id), "the account stays");
    Ok(())
}

#[test]
fn in_the_what_if_mode_a_contribution_change_is_held_and_never_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let (mut model, id) = on_pension(&mut shell)?;
    model.apply(&mut shell, AccountsIntent::AskRemoveContribution(PolicyPart::Employer));
    model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    model.refresh(&shell);
    assert!(policy(&model, &shell, &id)?.employer.is_none(), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&shell);
    assert!(policy(&model, &shell, &id)?.employer.is_some(), "leaving the mode drops it");
    Ok(())
}

#[test]
fn the_keyboard_opens_the_contribution_form_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    add_form_takes_the_focus(&mut window, "Add a contribution", "Name");
    assert!(window.by_label("Add the contribution").is_some(), "Enter opens the form");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the contribution").is_none(), "Cancel closes the form");
    assert!(focused_name(&window).starts_with("Add a contribution"), "the focus goes back: {}", focused_name(&window));
}

#[test]
fn the_contribution_removal_question_gives_the_focus_back_to_its_remove_button() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    let reached = tab_to(&mut window, "Remove the employer's contributions");
    let remove = focused_name(&window);
    assert!(remove.starts_with("Remove the employer's contributions"), "Tab reaches it: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps it");
    assert_eq!(focused_name(&window), remove, "the focus goes back to the button that asked");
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
    let scenario = shell.scenario().ok_or("a current scenario")?;
    let request = json!({"household": UK, "scenario": scenario, "kind": "account", "id": id, "policy": policy});
    call(shell.session(), "set_policy", request)?;
    raw_policy(shell, id)
}

#[test]
fn a_change_through_the_screen_keeps_every_other_part_of_the_stored_policy() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let id = "ellis-dc";
    let before = full_policy(&shell, id)?;
    let mut model = screen(&shell);
    model.apply(&mut shell, AccountsIntent::Select(id.to_owned()));
    let mut next = policy(&model, &shell, id)?;
    next.employer.as_mut().ok_or("an employer")?.fixed_percent = 0.05;
    model.apply(&mut shell, AccountsIntent::SetContributions(next));
    assert_eq!(model.problem(), None);
    let after = raw_policy(&shell, id)?;
    let mut expected = before.clone();
    expected["employer"]["fixed_percent"] = json!(0.05);
    assert_ne!(after, before, "the one value changed");
    assert_eq!(after, expected, "and nothing else did");
    Ok(())
}

#[test]
fn a_share_typed_into_a_contribution_with_a_step_up_keeps_the_step_up() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let before = full_policy(&shell, "ellis-dc")?;
    let (mut window, shell) = window_over(shell, View::Accounts);
    let reached = tab_to(&mut window, "Share of earnings");
    assert!(focused_name(&window).starts_with("Share of earnings"), "Tab reaches the share: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("10").key(Key::Enter, Modifiers::NONE).idle(4);
    let after = raw_policy(&shell.borrow().model, "ellis-dc")?;
    let rule = |p: &Value| p["contributions"][0]["rule"]["PercentOfEarnings"].clone();
    assert!(rule(&after)["percent"].as_f64() > rule(&before)["percent"].as_f64(), "the share changed: {after}");
    assert_eq!(rule(&after)["step_up"], rule(&before)["step_up"], "and its step-up is kept");
    Ok(())
}

#[test]
fn a_kind_switch_held_in_one_scenario_is_dropped_when_the_scenario_changes() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    // The pension's own facts have a field whose name also starts with "Amount": Tab on to the contribution's.
    let mut reached = Vec::new();
    for _ in 0..5 {
        reached.extend(tab_to(&mut window, "Amount"));
        if focused_name(&window) == "Amount" {
            break;
        }
    }
    assert_eq!(focused_name(&window), "Amount", "Tab reaches the amount's kind: {reached:?}");
    // Open the list, move to the next kind (a yearly amount) and pick it: the switch is held until it is typed.
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let amount = "Yearly amount, in today's money";
    assert!(window.by_label(amount).is_some(), "the switch is held, waiting for the amount");
    let other = {
        let model = &shell.borrow().model;
        let reading = retirecraft_ui::screens::common::read_household(model)?;
        let current = model.scenario().map(str::to_owned);
        reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| Some(s) != current.as_ref())
    };
    shell.borrow_mut().model.apply(Intent::SelectScenario(other.ok_or("another scenario")?));
    window.idle(4);
    assert!(window.by_label(amount).is_none(), "the other scenario does not show the held switch");
    assert!(window.by_label("Share of earnings").is_some(), "it shows its own share");
    Ok(())
}

#[test]
fn the_accounts_headings_nest_as_the_screen_does_and_never_skip_a_level() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (mut model, _id) = on_pension(&mut shell)?;
    model.apply(&mut shell, AccountsIntent::OpenAddContribution(Adding::OneTime));
    let Some(ContributionDraft::OneTime { date, .. }) = model.new_contribution().cloned() else {
        return Err("the form opens with a one-time draft".into());
    };
    let draft = ContributionDraft::OneTime { name: "Gift".to_owned(), amount: Some(5_000.0), date };
    model.apply(&mut shell, AccountsIntent::EditContribution(draft));
    model.apply(&mut shell, AccountsIntent::AddContribution);
    assert_eq!(model.problem(), None);
    model.refresh(&shell);
    let mut screen = AccountsScreen::default();
    screen.model = model;
    let window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    let headings = headings_in_order(&window);
    // The heading straight after `name`, and whether it sits deeper.
    let below = |name: &str| {
        let at = headings.iter().position(|(n, _)| n.starts_with(name))?;
        let (here, next) = (headings.get(at)?, headings.get(at + 1)?);
        Some((next.0.clone(), next.1 > here.1))
    };
    let balances = below("Recorded balances, in the money of each month");
    assert!(balances.as_ref().is_some_and(|(n, deeper)| n == "Record a balance" && *deeper), "{headings:?}");
    let one_time = below("One-time contributions");
    assert!(one_time.as_ref().is_some_and(|(n, deeper)| n == "Gift" && *deeper), "{headings:?}");
    assert_eq!(skipped_levels(&headings), Vec::<String>::new(), "no level skipped: {headings:?}");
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

#[test]
fn a_chart_and_a_table_each_sit_in_a_panel_titled_once_at_the_level_their_heading_had() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, _id) = on_pension(&mut shell)?;
    let mut screen = AccountsScreen::default();
    screen.model = model;
    let window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    let headings = headings_in_order(&window);
    let tree = window.tree();
    let chart = "Recorded balances by role, in the money of each month";
    let table = "Recorded balances, in the money of each month";
    // The chart's heading is a section of the screen; the account's table is under the account's form.
    for (title, level) in [(chart, 2), (table, 3)] {
        let found: Vec<&(String, Option<usize>)> = headings.iter().filter(|(name, _)| name == title).collect();
        assert_eq!(found, [&(title.to_owned(), Some(level))], "one heading, at its level: {headings:?}");
        // The panel is a group named by its title, and the title is inside it, not above it.
        let panel = tree
            .with_role(Role::GROUP)
            .into_iter()
            .find(|key| tree.name_of(*key) == Some(title))
            .ok_or("a group named by the panel's title")?;
        let inside = names_under(&window, panel);
        assert_eq!(inside.iter().filter(|name| *name == title).count(), 2, "the group and its title: {inside:?}");
    }
    let panel = tree
        .with_role(Role::GROUP)
        .into_iter()
        .find(|key| tree.name_of(*key) == Some(chart))
        .ok_or("the chart's panel")?;
    let inside = names_under(&window, panel);
    // The chart's own parts are in its panel: its toggle, and the total it adds up to.
    assert!(inside.iter().any(|name| name == &format!("Show as table: {chart}")), "{inside:?}");
    assert!(inside.iter().any(|name| name.starts_with("All accounts: ")), "{inside:?}");
    Ok(())
}

/// The names of the policy fields the new account's form asks.
fn policy_field_names(model: &AccountsModel) -> Vec<String> {
    model.new_policy_fields().map(|f| f.fields.iter().map(|f| f.name.clone()).collect()).unwrap_or_default()
}

/// A Workplace pension added through the form is given the policy answered in it in every scenario (#421). Its access
/// method is optional since #430 (uk.md §23.2), so nothing is said beside it before it is answered.
#[test]
fn a_workplace_pension_is_added_through_the_form_with_its_access_method_in_every_scenario() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAdd);
    let mut draft = model.new_account().cloned().ok_or("the form opens with a draft")?;
    draft.name = "New workplace pension".to_owned();
    draft.kind = "uk.dc_workplace".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(policy_field_names(&model).contains(&"access_method".to_owned()), "the form asks how money is taken out");
    assert!(model.policy_alerts().is_empty(), "nothing is said beside a field before an add is asked for");

    let mut draft = model.new_account().cloned().ok_or("the draft stays")?;
    draft.policy.insert("access_method".to_owned(), json!("ufpls"));
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(model.policy_alerts().is_empty(), "an answered field says nothing more");
    model.apply(&mut shell, AccountsIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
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

/// An account whose kind needs a policy field, added through the form (#421): before the field is answered the add is
/// refused and the form says so beside the field; answered, every scenario is given it. The test pack's pension with a
/// decision has such a field; no country pack does since #430.
#[test]
fn an_account_whose_kind_needs_a_policy_field_waits_for_it_and_says_so_beside_it() -> Got<()> {
    const PAYOUT: &str = "How it pays out";
    let (_dir, mut shell) = sample_shell(sample::ID)?;
    let mut model = screen(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAdd);
    let mut draft = model.new_account().cloned().ok_or("the form opens with a draft")?;
    draft.name = "Decided pension".to_owned();
    draft.kind = "flat.decided_pension".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(policy_field_names(&model).contains(&"payout".to_owned()), "the form asks how it pays out");
    assert!(model.policy_alerts().is_empty(), "nothing is said beside a field before an add is asked for");

    model.apply(&mut shell, AccountsIntent::Add);
    assert!(model.problem().is_some_and(|p| p.contains(PAYOUT)), "the add waits for it: {:?}", model.problem());
    let alert = model.policy_alerts().remove("payout");
    assert!(alert.as_deref().is_some_and(|a| a.contains(PAYOUT)), "and says so beside the field: {alert:?}");
    assert!(!shell.unsaved(), "nothing was added");

    let mut draft = model.new_account().cloned().ok_or("the draft stays")?;
    draft.policy.insert("payout".to_owned(), json!("income"));
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(model.policy_alerts().is_empty(), "an answered field says nothing more");
    assert!(model.problem().is_none(), "and the notice above the form goes: {:?}", model.problem());
    model.apply(&mut shell, AccountsIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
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

/// The form asks the policy fields of the kind chosen, and a new kind brings its own, starting unanswered.
#[test]
fn changing_the_new_accounts_kind_swaps_its_policy_fields() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAdd);
    let mut draft = model.new_account().cloned().ok_or("the form opens with a draft")?;
    draft.name = "Swapped".to_owned();
    draft.kind = "uk.dc_workplace".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    let mut draft = model.new_account().cloned().ok_or("the draft")?;
    draft.kind = "uk.sipp".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(model.policy_alerts().is_empty(), "a newly chosen kind says nothing before an add is asked for");
    let mut draft = model.new_account().cloned().ok_or("the draft")?;
    draft.policy.insert("access_method".to_owned(), json!("drawdown"));
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    let pension = policy_field_names(&model);
    assert!(pension.contains(&"access_method".to_owned()), "{pension:?}");

    let mut draft = model.new_account().cloned().ok_or("the draft")?;
    draft.kind = "uk.gia".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    let gia = policy_field_names(&model);
    assert!(!gia.is_empty() && !gia.contains(&"access_method".to_owned()), "the GIA's own fields: {gia:?}");
    let kept = model.new_account().map(|d| d.policy.clone()).unwrap_or_default();
    assert!(!kept.contains_key("access_method"), "the pension's answer is not carried over: {kept:?}");

    let mut draft = model.new_account().cloned().ok_or("the draft")?;
    draft.kind = "uk.isa".to_owned();
    model.apply(&mut shell, AccountsIntent::EditNew(draft));
    assert!(model.new_policy_fields().is_none(), "an ISA has no policy fields to ask");
    Ok(())
}

/// The label of the UK pension kinds' policy field `access_method`, optional and advanced since #430.
const ACCESS: &str = "How money is taken out";

/// By keyboard alone: the form folds the pension's access method under "Advanced", since it has a stated default (#430,
/// uk.md §23.2); Tab reaches its fold and opens it to show the field, and an add without an answer adds the pension.
#[test]
fn a_workplace_pension_is_added_by_keyboard_with_its_access_method_folded_away() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    add_form_takes_the_focus(&mut window, "Add an account", "Name");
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
    assert!(window.by_label("Add the account").is_none(), "the form closes");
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
/// The account shown may have a field labelled `field` too, so the fold is open once Enter adds one, not takes it away.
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
/// The fold of a new account's advanced decisions in every scenario.
const DECISIONS_FOLD: &str = "Advanced: decisions in every scenario";

/// What is typed into a policy field belongs to the kind it was typed for: after the kind changes and comes back, or
/// the form is closed and opened again, the field shows only what the draft holds, which is what an add sends.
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
        let mut draft = screen.borrow().model.new_account().cloned().ok_or("the form is open")?;
        draft.kind = kind.to_owned();
        apply(AccountsIntent::EditNew(draft));
        Ok(())
    };
    let dividends = "Dividend yield";
    let held = |screen: &Rc<RefCell<AccountsScreen>>| {
        screen.borrow().model.new_account().and_then(|d| d.policy.get("dividend_yield").cloned())
    };
    apply(AccountsIntent::OpenAdd);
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
    apply(AccountsIntent::CloseAdd);
    window.idle(4);
    apply(AccountsIntent::OpenAdd);
    window.idle(4);
    let drawdown = "Amount already in drawdown";
    reveal(&mut window, SETTINGS_FOLD, drawdown);
    let reached = tab_to(&mut window, drawdown);
    assert!(focused_name(&window).starts_with(drawdown), "Tab reaches the field: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("500").key(Key::Enter, Modifiers::NONE).idle(4);
    let typed = |screen: &Rc<RefCell<AccountsScreen>>| {
        screen.borrow().model.new_account().and_then(|d| d.pack.get("crystallised").cloned())
    };
    assert!(typed(&screen).is_some(), "the typed amount is in the draft");
    apply(AccountsIntent::CloseAdd);
    window.idle(4);
    apply(AccountsIntent::OpenAdd);
    window.idle(4);
    assert_eq!(typed(&screen), None, "a reopened form starts afresh");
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
