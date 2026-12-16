//! The Accounts hub's "Add or change contributions" task (docs/ui-style-guide.md §4, #476): its tile, its task screen,
//! the one `set_policy` its confirm runs, and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::income::{control_names, shared_names};
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::sample;
use retirecraft_ui::screens::accounts::{AccountsIntent, AccountsModel, BalanceDraft, RuleKind};
use retirecraft_ui::screens::contributions_task::{
    ContributionField, ContributionKind, ContributionsIntent, DraftPart,
};
use retirecraft_ui::screens::data::{AccountPolicyItem, Boundary};
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};

/// The tile's title, which its button is named by.
const TILE: &str = "Add or change contributions";
/// The heading of the task the tile opens.
const HEADING: &str = "Accounts: add or change contributions";
/// The task's confirm button.
const SAVE: &str = "Save the contributions";

/// The screen's model, read over `shell`.
fn model_of(shell: &ShellModel) -> AccountsModel {
    let mut model = AccountsModel::default();
    model.refresh(shell);
    model
}

/// Carries out a task intent on `model`.
fn ask(model: &mut AccountsModel, shell: &mut ShellModel, intent: ContributionsIntent) {
    model.apply(shell, AccountsIntent::Contributions(intent));
}

/// The plan's policy for account `id`, as stored now.
fn stored(shell: &ShellModel, id: &str) -> Got<AccountPolicyItem> {
    model_of(shell).policy(shell, id).cloned().ok_or_else(|| "the plan has a policy for the account".into())
}

/// The id and name of the household's first account: the one the task opens on.
fn first_account(shell: &ShellModel) -> Got<(String, String)> {
    let model = model_of(shell);
    let first = model.accounts().first().ok_or("an account")?;
    Ok((first.id.clone(), first.name.clone()))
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

/// Tabs to the control named `label` and presses Enter.
fn press_by_key(window: &mut Fixture, label: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = retirecraft_ui::screens::common::read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

#[test]
fn the_tile_opens_its_task_on_the_first_account_and_cancel_gives_the_focus_back_to_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (_, name) = first_account(&shell.borrow().model)?;
    assert!(window.by_label(TILE).is_some() && !task_open(&window), "the hub offers the tile");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert_eq!(shell.borrow().model.view(), View::Accounts, "in the same menu entry");
    assert!(window.by_label("Add an account").is_none(), "the task takes the hub's place");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    // The first question is the plan's accounts: the first is chosen, and its contributions are the fields.
    assert!(window.by_label(&name).is_some(), "the account is offered by its name");
    assert!(!field_value(&window, "Contribution 1: name").is_empty(), "its contribution's fields are shown");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn edits_commit_nothing_until_confirmed_and_the_confirm_is_one_set_policy_that_one_undo_takes_back() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, name) = first_account(&shell)?;
    let before = stored(&shell, &id)?;
    let generation = shell.generation();
    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let recurring = draft.recurring.first_mut().ok_or("the sample's contribution")?;
    recurring.name = "Renamed saving".to_owned();
    recurring.value = recurring.value.map(|v| v + 0.01);
    if let Some(employer) = draft.employer.as_mut() {
        employer.share = employer.share.map(|s| s + 0.01);
    }
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::OneTime));
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let added = draft.one_time.last_mut().ok_or("the one-time contribution added")?;
    added.name = "Bonus".to_owned();
    added.amount = Some(2_000.0);
    added.date = Some(Boundary::Date(Month { year: 2027, month: 6 }));
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is edited");
    assert_eq!(stored(&shell, &id)?, before, "the plan's contributions are as they were");

    model.take_said();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert!(model.contributions_task().is_none(), "the confirm closes the task: {:?}", model.contributions_task());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains(&name)), "the live region names the account: {said:?}");
    let after = stored(&shell, &id)?;
    assert!(after.contributions.iter().any(|c| c.name == "Renamed saving"), "the edit is saved: {after:?}");
    assert!(after.one_time.iter().any(|c| c.name == "Bonus"), "and the item added: {after:?}");
    assert!(after.employer.as_ref().map(|e| e.fixed_percent) > before.employer.as_ref().map(|e| e.fixed_percent));
    assert_eq!(after.rest, before.rest, "the plan's decisions for the account are kept");
    // One command: a single Undo brings back the contributions as they were.
    shell.apply(Intent::Undo);
    assert_eq!(stored(&shell, &id)?, before, "one undo takes the whole change back");
    Ok(())
}

#[test]
fn each_kind_is_added_to_the_draft_and_removed_from_it_without_changing_the_plan() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, _) = first_account(&shell)?;
    let before = stored(&shell, &id)?;
    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    let draft = |model: &AccountsModel| model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open");
    let start = draft(&model)?;
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Recurring));
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::OneTime));
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Tier));
    let grown = draft(&model)?;
    assert!(grown.recurring.len() > start.recurring.len(), "a recurring contribution is added");
    assert!(grown.one_time.len() > start.one_time.len(), "a one-time contribution is added");
    let tiers = |d: &retirecraft_ui::screens::contributions_task::ContributionsDraft| {
        d.employer.as_ref().map_or(0, |e| e.tiers.len())
    };
    assert!(tiers(&grown) > tiers(&start), "a matching tier is added");
    assert!(model.contributions_task().is_some_and(|t| t.changed()), "adding is a change to the draft");
    let (r, o) = (grown.recurring.last().ok_or("added")?.key(), grown.one_time.last().ok_or("added")?.key());
    let t = grown.employer.as_ref().and_then(|e| e.tiers.last()).ok_or("added")?.key();
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Recurring(r)));
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::OneTime(o)));
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Tier(t)));
    assert_eq!(draft(&model)?, start, "each removal takes out only the item added");
    assert!(model.contributions_task().is_some_and(|t| !t.changed()), "and nothing is left changed");

    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Employer));
    assert!(draft(&model)?.employer.is_none(), "the employer's contributions are removed");
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Employer));
    let employer = draft(&model)?.employer.ok_or("the employer's contributions are added")?;
    assert!(employer.share.is_none() && employer.tiers.is_empty(), "with no share made up: {employer:?}");
    assert_eq!(stored(&shell, &id)?, before, "the plan is unchanged by any of it");
    Ok(())
}

#[test]
fn matching_tiers_are_saved_with_the_employer_and_removing_one_keeps_the_others() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, _) = first_account(&shell)?;
    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Tier));
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Tier));
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let employer = draft.employer.as_mut().ok_or("the sample's employer")?;
    let [first, second] = employer.tiers.as_mut_slice() else { return Err("two tiers".into()) };
    (first.employee, first.matched) = (Some(0.02), Some(1.0));
    (second.employee, second.matched) = (Some(0.04), Some(0.5));
    let gone = first.key();
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    ask(&mut model, &mut shell, ContributionsIntent::Remove(DraftPart::Tier(gone)));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert!(model.contributions_task().is_none(), "saved: {:?}", model.contributions_task().map(|t| &t.problems));
    let tiers = stored(&shell, &id)?.employer.map(|e| e.tiers).unwrap_or_default();
    assert_eq!(tiers.len(), 1, "the tier removed is not saved: {tiers:?}");
    assert!(tiers.iter().all(|t| t.employee_percent > 0.02 && t.match_percent < 1.0), "the other is: {tiers:?}");
    Ok(())
}

#[test]
fn a_new_item_starts_empty_and_the_confirm_refuses_beside_each_field_left_empty() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    let reached = tab_to(&mut window, "Add a one-time contribution");
    assert!(focused_name(&window).starts_with("Add a one-time contribution"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let name = "One-time contribution 1: name";
    assert!(focused_name(&window).starts_with(name), "the item added takes the focus: {}", focused_name(&window));
    let amount = "One-time contribution 1: amount, in today's money";
    assert!(!field_value(&window, amount).chars().any(|c| c.is_ascii_digit()), "no amount is made up");
    let month = "One-time contribution 1: paid: month";
    assert!(window.by_label(month).is_some(), "the date waits for a month");
    assert!(!field_value(&window, month).chars().any(|c| c.is_ascii_digit()), "and none is made up");
    let reached = tab_to(&mut window, SAVE);
    assert!(focused_name(&window).starts_with(SAVE), "{reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    let lines = shown(&window);
    for why in
        ["Give the contribution a name.", "Type the amount to contribute.", "Type when the contribution is paid."]
    {
        assert!(lines.iter().any(|t| t == why), "{why} is said beside its field: {lines:?}");
    }
    assert!(said.iter().any(|s| s == "Give the contribution a name."), "and the first is announced: {said:?}");
    assert!(task_open(&window), "the task stays open");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");

    type_into(&mut window, name, "Bonus");
    assert!(!shown(&window).iter().any(|t| t == "Give the contribution a name."), "a field answered says no more");
    Ok(())
}

#[test]
fn a_kind_of_amount_switched_to_starts_empty_and_is_asked_for() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let item = draft.recurring.first_mut().ok_or("the sample's contribution")?;
    let key = item.key();
    (item.rule, item.value) = (RuleKind::Amount, None);
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    let generation = shell.generation();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    let task = model.contributions_task().ok_or("the task stays open")?;
    assert!(task.problem(ContributionField::RecurringValue(key)).is_some(), "the amount is asked: {:?}", task.problems);
    assert_eq!(shell.generation(), generation, "and nothing is saved");
    Ok(())
}

#[test]
fn cancel_after_typing_asks_first_and_keep_editing_keeps_what_was_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    let name = "Contribution 1: name";
    type_into(&mut window, name, "Renamed saving");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert!(task_open(&window), "Keep editing keeps the task");
    assert_eq!(field_value(&window, name), "Renamed saving", "with what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was saved");
    Ok(())
}

#[test]
fn escape_on_the_heading_closes_the_task_and_back_after_an_item_is_added_asks_first() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    assert_eq!(focused_name(&window), HEADING);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, "Add a contribution")?;
    press(&mut window, "Back to Accounts")?;
    assert!(window.by_label("Keep editing").is_some(), "an item added counts as typed: Back asks first");
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(!shell.borrow().model.unsaved(), "nothing was saved");
    Ok(())
}

#[test]
fn choosing_another_account_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let names: Vec<String> = model_of(&shell.borrow().model).accounts().iter().map(|a| a.name.clone()).collect();
    let (first, second) = (names.first().ok_or("an account")?.clone(), names.get(1).ok_or("a second")?.clone());
    open_task(&mut window);
    let name = "Contribution 1: name";
    type_into(&mut window, name, "Renamed saving");
    press(&mut window, &second)?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert_eq!(field_value(&window, name), "Renamed saving", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with(&first), "and the choice made: {}", focused_name(&window));
    press(&mut window, &second)?;
    press(&mut window, "Discard")?;
    assert!(window.by_label(name).is_none(), "Discard moves to the account chosen, which has no contribution");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn contributions_changed_or_an_account_removed_elsewhere_close_the_task_and_a_balance_recorded_does_not() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (id, _) = first_account(&shell)?;
    let mut task = model_of(&shell);
    ask(&mut task, &mut shell, ContributionsIntent::Open);
    ask(&mut task, &mut shell, ContributionsIntent::Add(ContributionKind::Recurring));
    // Another view records a balance on the account: the contributions are untouched, so the task stays open.
    let mut other = model_of(&shell);
    other.apply(&mut shell, AccountsIntent::Select(id.clone()));
    let latest = other.selected().and_then(|a| a.latest()).map(|o| o.as_of).ok_or("a recorded balance")?;
    let later = Month { year: latest.year + 1, month: latest.month };
    other.apply(
        &mut shell,
        AccountsIntent::EditBalance(BalanceDraft { as_of: later, balance: Some(1.0), cost_basis: None }),
    );
    other.apply(&mut shell, AccountsIntent::Record);
    assert!(other.problem().is_none(), "{:?}", other.problem());
    task.take_said();
    task.refresh(&shell);
    assert!(task.contributions_task().is_some(), "a balance recorded leaves the task open: {:?}", task.take_said());

    // A decision for the account changed elsewhere is not the task's: it stays open, and the decision is kept.
    let mut decided = stored(&shell, &id)?;
    decided.rest.insert("pack".to_owned(), serde_json::json!({ "access_method": "ufpls" }));
    other.apply(&mut shell, AccountsIntent::SetContributions(decided.clone()));
    assert_eq!(stored(&shell, &id)?.rest, decided.rest, "the decision is changed elsewhere");
    task.take_said();
    task.refresh(&shell);
    assert!(task.contributions_task().is_some(), "a decision changed leaves the task open: {:?}", task.take_said());

    // Another view changes the plan's contributions to it, as an undo or the automation interface might.
    let mut policy = stored(&shell, &id)?;
    policy.employer = None;
    other.apply(&mut shell, AccountsIntent::SetContributions(policy));
    task.take_said();
    task.refresh(&shell);
    assert!(task.contributions_task().is_none(), "a change to its contributions closes it");
    let said = task.take_said();
    let closed =
        "These contributions were changed elsewhere, so their task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    task.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Confirm));
    assert!(stored(&shell, &id)?.employer.is_none(), "the change made elsewhere stands");

    // Removed elsewhere: closed too.
    ask(&mut task, &mut shell, ContributionsIntent::Open);
    other.apply(&mut shell, AccountsIntent::AskRemove(id.clone()));
    other.apply(&mut shell, AccountsIntent::ConfirmRemove);
    task.take_said();
    task.refresh(&shell);
    assert!(task.contributions_task().is_none(), "a removal elsewhere closes it");
    let said = task.take_said();
    assert!(
        said.iter().any(|s| s == "This account was removed elsewhere, so its contributions task was closed."),
        "{said:?}"
    );
    assert!(said.iter().all(|s| !s.contains(&id)), "and no id is said: {said:?}");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let (id, _) = first_account(&shell.borrow().model)?;
    let before = stored(&shell.borrow().model, &id)?;
    open_task(&mut window);
    type_into(&mut window, "Contribution 1: name", "Renamed saving");
    let other = other_scenario(&shell.borrow().model).ok_or("another plan")?;
    let first = shell.borrow().model.scenario().map(str::to_owned).ok_or("a plan")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Contribution 1: name", "Renamed saving");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "turning what-if on closes it too");
    assert!(said.iter().any(|s| s.contains("What-if was switched on, so the task was closed")), "{said:?}");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(false));
    shell.borrow_mut().model.apply(Intent::SelectScenario(first));
    window.idle(4);
    assert_eq!(stored(&shell.borrow().model, &id)?, before, "what was typed was saved nowhere");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed at all");
    Ok(())
}

#[test]
fn no_two_controls_of_the_task_share_a_name_with_every_kind_of_item_shown() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Accounts)?;
    open_task(&mut window);
    // By keyboard: each add button is brought into view as the focus reaches it.
    for add in ["Add a contribution", "Add a one-time contribution", "Add a one-time contribution"] {
        press_by_key(&mut window, add);
    }
    // The tiers are advanced: their fold opens first.
    press_by_key(&mut window, "Advanced: matching tiers");
    press_by_key(&mut window, "Add a matching tier");
    press_by_key(&mut window, "Add a matching tier");
    let names = control_names(&window);
    assert!(names.iter().any(|n| n.starts_with("Contribution 2: name")), "two recurring contributions: {names:?}");
    assert!(names.iter().any(|n| n.starts_with("Matching tier 2:")), "and two tiers: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no name is shared (#464)");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_tile_counts_the_plan_s_contributions_and_one_saved_from_the_task_counts() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let count = |shell: &ShellModel| match model_of(shell).contributions_status(shell) {
        TileStatus::Count(said) => said.split(' ').next().and_then(|n| n.parse::<usize>().ok()),
        _ => None,
    };
    let before = count(&shell).ok_or("the sample has contributions")?;
    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Recurring));
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let added = draft.recurring.last_mut().ok_or("added")?;
    (added.name, added.value) = ("Top-up".to_owned(), Some(0.01));
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    assert!(count(&shell).ok_or("still counted")? > before, "the tile counts the one added");
    Ok(())
}

#[test]
fn with_no_account_the_tile_needs_one_first_and_its_task_links_to_the_account_task() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let mut model = model_of(&shell);
    for id in model.accounts().iter().map(|a| a.id.clone()).collect::<Vec<_>>() {
        model.apply(&mut shell, AccountsIntent::AskRemove(id));
        model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    }
    let model = model_of(&shell);
    assert!(model.accounts().is_empty(), "every account is removed");
    assert!(matches!(model.contributions_status(&shell), TileStatus::Needs(_)), "the tile needs an account first");
    let generation = shell.generation();
    let (mut window, shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    assert!(task_open(&window), "the task still opens, and says why nothing can be saved");
    let reached = tab_to(&mut window, SAVE);
    assert!(focused_name(&window).starts_with(SAVE), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(task_open(&window), "its confirm refuses");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.contains("so nothing was saved")), "and says why: {lines:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "and saves nothing");
    press(&mut window, "Add an account")?;
    assert!(window.by_label("Accounts: add or change an account").is_some(), "the link opens the account task");
    Ok(())
}

#[test]
fn an_account_sharing_its_name_is_named_apart_in_the_announcement() -> Got<()> {
    let (_dir, mut shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (_, name) = first_account(&shell)?;
    // A second account of the same name, added through the account task.
    let mut model = model_of(&shell);
    model.apply(&mut shell, AccountsIntent::OpenAccountTask);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the account task is open")?;
    draft.kind = "uk.cash".to_owned();
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the account task is open")?;
    draft.name = name.clone();
    model.apply(&mut shell, AccountsIntent::EditTask(draft));
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "the second account is added: {:?}", model.task().map(|t| &t.problem));
    let second = model_of(&shell).accounts().iter().filter(|a| a.name == name).nth(1).map(|a| a.id.clone());
    let second = second.ok_or("two accounts of one name")?;

    let mut model = model_of(&shell);
    ask(&mut model, &mut shell, ContributionsIntent::Open);
    ask(&mut model, &mut shell, ContributionsIntent::Choose(second));
    ask(&mut model, &mut shell, ContributionsIntent::Add(ContributionKind::Employer));
    let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    if let Some(employer) = draft.employer.as_mut() {
        employer.share = Some(0.03);
    }
    ask(&mut model, &mut shell, ContributionsIntent::Edit(draft));
    model.take_said();
    ask(&mut model, &mut shell, ContributionsIntent::Confirm);
    let said = model.take_said();
    let apart = format!("{name} (2)");
    assert!(said.iter().any(|s| s.contains(&apart)), "the announcement names it apart: {said:?}");
    Ok(())
}

#[test]
fn a_link_to_add_an_account_keeps_a_typed_contributions_task_and_says_why_nothing_opened() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    let name = "Contribution 1: name";
    type_into(&mut window, name, "Renamed saving");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(retirecraft_ui::screens::needs::AddForm::Account);
        window.idle(2);
    });
    assert!(task_open(&window), "the typed task is kept");
    assert_eq!(field_value(&window, name), "Renamed saving", "with what was typed");
    assert!(window.by_label("Accounts: add or change an account").is_none(), "the account task does not open");
    let why = "Add or change contributions is still open with what was typed: save the contributions or cancel them, then add the account.";
    assert!(said.iter().any(|s| s == why), "and says why: {said:?}");
    assert!(shown(&window).iter().any(|t| t == why), "at the top of the task too");
    assert!(focused_name(&window).starts_with(HEADING), "and its heading takes the focus: {}", focused_name(&window));
    Ok(())
}
