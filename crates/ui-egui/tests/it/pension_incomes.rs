//! Pension incomes (the household's entitlements) in the Accounts hub's "Add or change an account" task (#461, #471
//! decision 2): its view model run headless over the England UK sample (docs/07 §11.7 C11), and what a keyboard and a
//! screen reader reach in it (C9, rule 21). The tests of the Entitlements section at the foot of the screen (#458)
//! moved here when the section's list, form and details went; each now goes through the task.

use crate::account_task::{HEADING, TILE, field_value, model_of, open_task, press, shown, task_open, type_into};
use crate::accounts::{Got, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::income::{control_names, shared_names};
use craft::egui::{Key, Modifiers};
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::sample;
use retirecraft_ui::screens::accounts::{
    AccountDraft, AccountField, AccountsIntent, AccountsModel, BalanceDraft, Holding, HoldingKind,
};
use retirecraft_ui::screens::income::IncomeModel;
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use serde_json::{Map, Value, json};

/// The England sample's State Pension of Ellis, and its name.
const SP: &str = "ellis-sp";
const SP_NAME: &str = "Ellis State Pension";

/// The Income screen's model, whose timeline shows each pension income.
fn income(shell: &mut ShellModel) -> IncomeModel {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The task's draft, while it is open.
fn draft(model: &AccountsModel) -> Got<AccountDraft> {
    Ok(model.task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// Changes the task's draft as `edit` does.
fn edit(model: &mut AccountsModel, shell: &mut ShellModel, edit: impl FnOnce(&mut AccountDraft)) -> Got<()> {
    let mut next = draft(model)?;
    edit(&mut next);
    model.apply(shell, AccountsIntent::EditTask(next));
    Ok(())
}

/// Opens the task on a new item and gives it the pension-income kind `kind`, as the kind choice does.
fn new_income(model: &mut AccountsModel, shell: &mut ShellModel, kind: &str) -> Got<()> {
    model.apply(shell, AccountsIntent::OpenAccountTask);
    edit(model, shell, |d| {
        d.kind = kind.to_owned();
        d.income = true;
    })
}

/// Opens the task on pension income `id`.
fn choose(model: &mut AccountsModel, shell: &mut ShellModel, id: &str) {
    model.apply(shell, AccountsIntent::OpenAccountTask);
    model.apply(shell, AccountsIntent::ChooseHolding(Some(Holding::PensionIncome(id.to_owned()))));
}

/// The plan shown's decisions about pension income `id`.
fn decisions(shell: &ShellModel, id: &str) -> Value {
    model_of(shell).income_policy(id)
}

/// A JSON object's fields.
fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// Opens the task's kind choice and picks the pack's pension-income kind `kind`, by keyboard: the choice lists the
/// account kinds, then the pension-income kinds, and starts on the first.
fn pick_kind(window: &mut Fixture, model: &AccountsModel, kind: &str) -> Got<()> {
    let at = model.task_kinds().iter().position(|k| k.key == HoldingKind::PensionIncome(kind.to_owned()));
    let at = at.ok_or("the kind is offered")?;
    let reached = tab_to(window, "Kind");
    assert!(focused_name(window).starts_with("Kind"), "Tab reaches the kind: {reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2);
    for _ in 0..at {
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    Ok(())
}

#[test]
fn the_question_lists_the_pension_incomes_after_the_accounts_and_the_kind_choice_offers_the_pack_s_kinds() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let model = model_of(&shell);
    let items = model.task_items();
    let first = items.iter().position(|i| matches!(i.key, Holding::PensionIncome(_))).ok_or("a pension income")?;
    assert_eq!(first, model.accounts().len(), "after every account: {items:?}");
    assert_eq!(items.len(), model.accounts().len() + model.incomes().len(), "and every pension income");
    let sp = items.iter().find(|i| i.key == Holding::PensionIncome(SP.to_owned())).ok_or("the State Pension")?;
    assert_eq!(sp.name, SP_NAME, "each by its name");
    // The kind's name is the pack's, through the catalogue: the screen names none of its own (P2).
    let kind = model.income_kinds().iter().find(|k| k.id == "uk.state_pension").ok_or("the pack's kind")?;
    assert!(sp.detail.contains(&kind.label_key), "with its kind as the detail: {}", sp.detail);
    let kinds = model.task_kinds();
    for k in model.income_kinds() {
        assert!(kinds.iter().any(|t| t.key == HoldingKind::PensionIncome(k.id.clone())), "{} is offered", k.id);
    }
    assert!(kinds.iter().any(|t| matches!(t.key, HoldingKind::Account(_))), "beside the account kinds");
    Ok(())
}

#[test]
fn uk_pension_incomes_added_with_their_decisions_give_every_plan_those_decisions() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    let added = [
        (
            "uk.state_pension",
            "Extra State Pension",
            json!({"basis": "forecast", "weekly_forecast": 100.0}),
            json!({"uprating": "prices"}),
        ),
        (
            "uk.defined_benefit",
            "Scheme pension",
            json!({"annual_pension": 6000.0, "normal_pension_age": 65, "revaluation": "prices", "indexation": "prices",
                   "commutation_factor": 12.0}),
            json!({"lump_sum": "chosen", "lump_sum_amount": 20000.0}),
        ),
    ];
    let mut ids = Vec::new();
    for (kind, name, facts, decided) in &added {
        new_income(&mut model, &mut shell, kind)?;
        edit(&mut model, &mut shell, |d| {
            d.name = (*name).to_owned();
            d.owner.clone_from(&owner);
            d.pack.extend(object(facts.clone()));
            d.policy.extend(object(decided.clone()));
        })?;
        model.take_said();
        model.apply(&mut shell, AccountsIntent::ConfirmTask);
        assert!(
            model.task().is_none(),
            "{name} is added: {:?} {:?}",
            model.task().map(|t| &t.problem),
            model.problem()
        );
        let said = model.take_said();
        assert!(said.iter().any(|s| s == &format!("Added the pension income {name}.")), "and said: {said:?}");
        let id = model_of(&shell).incomes().iter().find(|e| e.name == *name).map(|e| e.id.clone());
        ids.push(id.ok_or("the pension income is held")?);
    }
    let after = model_of(&shell);
    let scenarios = &after.reading().ok_or("read")?.household.scenarios;
    assert!(scenarios.len() > 1, "the sample has more than one plan");
    for scenario in scenarios {
        for (id, (_, _, _, decided)) in ids.iter().zip(&added) {
            let given = scenario.entitlements.get(id).map(|p| &p.pack);
            assert_eq!(given, Some(decided), "{} holds the decisions about {id}", scenario.id);
        }
    }
    Ok(())
}

#[test]
fn a_pension_income_whose_required_decision_is_unmade_is_held_and_the_task_says_which() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let before = model.incomes().len();
    let generation = shell.generation();
    new_income(&mut model, &mut shell, "uk.defined_benefit")?;
    assert!(draft(&model)?.policy.get("lump_sum").is_none(), "no lump sum is chosen for the person");
    let owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    edit(&mut model, &mut shell, |d| {
        d.name = "Scheme pension".to_owned();
        d.owner = owner;
        d.pack.extend(object(json!({"annual_pension": 6000.0, "normal_pension_age": 65})));
    })?;
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert_eq!(shell.generation(), generation, "nothing was committed");
    let problem = model.task().and_then(|t| t.problem.clone()).ok_or("the task stays open, refused")?;
    assert_eq!(problem.0, AccountField::Decisions, "for its decisions");
    assert!(problem.1.contains("Tax-free lump sum"), "the task names the decision: {}", problem.1);
    assert!(model.take_said().contains(&problem.1), "and announces it");
    assert!(model.task_alerts().contains_key("lump_sum"), "and says so beside it");

    // A choice that shows a required field of its own waits for that one too.
    edit(&mut model, &mut shell, |d| {
        d.policy.insert("lump_sum".to_owned(), json!("chosen"));
    })?;
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert_eq!(shell.generation(), generation, "still nothing was committed");
    let problem = model.task().and_then(|t| t.problem.clone()).map(|p| p.1).unwrap_or_default();
    assert!(problem.contains("Lump sum") && !problem.contains("Tax-free"), "{problem}");

    edit(&mut model, &mut shell, |d| {
        d.policy.insert("lump_sum".to_owned(), json!("none"));
    })?;
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "{:?}", model.task().map(|t| &t.problem));
    assert!(model_of(&shell).incomes().len() > before);
    Ok(())
}

#[test]
fn an_add_held_for_a_decision_is_announced_as_well_as_shown() -> Got<()> {
    // One person: the pension income is paid to them from the start.
    let (_dir, shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (mut window, shell) = window_over(shell, View::Accounts);
    let generation = shell.borrow().model.generation();
    let model = model_of(&shell.borrow().model);
    open_task(&mut window);
    // A defined benefit pension, whose lump sum is a decision the add needs (a State Pension needs none since #430).
    pick_kind(&mut window, &model, "uk.defined_benefit")?;
    assert!(window.by_label("Add the pension income").is_some(), "the confirm says what it does");
    type_into(&mut window, "Name", "Extra scheme pension");
    let reached = tab_to(&mut window, "Add the pension income");
    assert!(focused_name(&window).starts_with("Add the pension income"), "Tab reaches it: {reached:?}");
    // The decisions are in the task, each named by its label.
    for label in ["Month it starts", "Tax-free lump sum"] {
        assert!(reached.iter().any(|n| n.starts_with(label)), "Tab passes {label}: {reached:?}");
    }
    take_output(window.ctx());
    window.key(Key::Enter, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was committed");
    assert!(task_open(&window), "the task stays open");
    assert_eq!(field_value(&window, "Name"), "Extra scheme pension", "with what was typed");
    assert!(said.iter().any(|s| s.contains("Tax-free lump sum")), "the problem is announced: {said:?}");
    Ok(())
}

#[test]
fn a_new_pension_income_in_a_couple_is_paid_to_no_one_until_chosen_and_its_decisions_start_unmade() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    new_income(&mut model, &mut shell, "uk.state_pension")?;
    let started = draft(&model)?;
    assert!(started.owner.is_empty(), "no one is chosen for them: {:?}", started.owner);
    assert!(started.policy.is_empty(), "and no decision is made for them: {:?}", started.policy);
    edit(&mut model, &mut shell, |d| d.name = "Extra".to_owned())?;
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let problem = model.task().and_then(|t| t.problem.clone()).ok_or("refused")?;
    assert_eq!(problem, (AccountField::Owner, "Choose who it is paid to.".to_owned()), "said beside Paid to");
    assert!(!shell.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn changing_a_pension_income_in_its_task_saves_its_name_facts_and_decisions_and_nothing_until_confirmed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let count = model.incomes().len();
    let generation = shell.generation();
    choose(&mut model, &mut shell, SP);
    let shown = draft(&model)?;
    assert_eq!((shown.name.as_str(), shown.income), (SP_NAME, true), "the fields show the pension income chosen");
    assert_eq!(Value::Object(shown.policy.clone()), decisions(&shell, SP), "with the plan's decisions");
    edit(&mut model, &mut shell, |d| {
        d.name = "Ellis new State Pension".to_owned();
        d.pack.insert("weekly_forecast".to_owned(), json!(240.0));
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is typed");
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "the confirm closes the task: {:?}", model.task().map(|t| &t.problem));
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Changed the pension income Ellis new State Pension."), "{said:?}");
    let after = model_of(&shell);
    assert_eq!(after.incomes().len(), count, "none is added");
    let saved = after.incomes().iter().find(|e| e.id == SP).ok_or("it keeps its id")?;
    assert_eq!(saved.name, "Ellis new State Pension");
    assert_eq!(saved.pack.get("weekly_forecast"), Some(&json!(240.0)), "its facts");
    assert_eq!(decisions(&shell, SP).get("uprating"), Some(&json!("none")), "and its decision in this plan");
    Ok(())
}

#[test]
fn a_pension_income_keeps_its_kind_and_who_it_is_paid_to() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let other = model.people().iter().map(|p| p.id.clone()).find(|p| p != "ellis").ok_or("a second person")?;
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.kind = "uk.cash".to_owned();
        d.income = false;
    })?;
    let task = model.task().ok_or("the task is open")?;
    assert!(task.of_income() && task.draft.kind == "uk.state_pension", "the kind is kept: {:?}", task.draft.kind);
    edit(&mut model, &mut shell, |d| {
        d.owner = other;
        d.name = "Renamed".to_owned();
    })?;
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let saved = model_of(&shell).incomes().iter().find(|e| e.id == SP).cloned().ok_or("held")?;
    assert_eq!((saved.owner.as_str(), saved.name.as_str()), ("ellis", "Renamed"), "and who it is paid to");
    Ok(())
}

#[test]
fn removing_a_pension_income_previews_first_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let before = model.incomes().len();
    let generation = shell.generation();
    choose(&mut model, &mut shell, SP);
    model.apply(&mut shell, AccountsIntent::AskRemoveIncome(SP.to_owned()));
    assert!(model.removal().is_some_and(|r| r.name == SP_NAME) && model.removing_income(), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, AccountsIntent::CancelRemove);
    assert_eq!(model_of(&shell).incomes().len(), before, "Keep it keeps it");
    assert!(model.task().is_some(), "and the task open");
    model.apply(&mut shell, AccountsIntent::AskRemoveIncome(SP.to_owned()));
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmRemove);
    assert!(model_of(&shell).incomes().len() < before, "the confirm removes it");
    assert!(model.task().is_none(), "and closes the task");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == &format!("Removed the pension income {SP_NAME}.")), "{said:?}");
    assert!(income(&mut shell).timeline_rows().iter().all(|r| r.label != SP_NAME), "and it leaves the timeline");
    Ok(())
}

#[test]
fn in_the_what_if_mode_an_edit_is_held_and_one_the_copy_refuses_is_not() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = model_of(&shell);
    // A basis the pack doesn't have: the copy refuses it, so it is not held.
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.pack.insert("basis".to_owned(), json!("no_such_basis"));
    })?;
    model.take_said();
    shell.take_toasts();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once: {toasts:?}");
    assert!(model.problem().is_some() && model.take_said().is_empty(), "said why, and nothing announced as done");
    assert!(model.task().is_some(), "the task stays open with what was typed");

    model.apply(&mut shell, AccountsIntent::CloseTask);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name = "What-if pension".to_owned())?;
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    assert!(model_of(&shell).incomes().iter().any(|e| e.name == "What-if pension"), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    assert!(!model_of(&shell).incomes().iter().any(|e| e.name == "What-if pension") && !shell.unsaved());
    Ok(())
}

#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    let remove = "Remove the pension income";
    let reached = tab_to(&mut window, remove);
    assert!(focused_name(&window).starts_with(remove), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none() && task_open(&window), "Escape keeps it and closes the question");
    assert!(focused_name(&window).starts_with(remove), "after Escape: {}", focused_name(&window));

    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "the question is asked again");
    press(&mut window, "Keep it")?;
    assert!(window.by_label("Keep it").is_none(), "Keep it closes the question");
    assert!(focused_name(&window).starts_with(remove), "after Keep it: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was removed");
    Ok(())
}

#[test]
fn a_decision_that_hides_a_field_drops_its_value_and_the_change_is_taken() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    {
        let shell = &mut shell.borrow_mut().model;
        let mut model = model_of(shell);
        choose(&mut model, shell, SP);
        edit(&mut model, shell, |d| {
            d.policy.insert("uprating".to_owned(), json!("fixed"));
            d.policy.insert("uprating_rate".to_owned(), json!(0.02));
        })?;
        model.apply(shell, AccountsIntent::ConfirmTask);
        assert!(model.task().is_none(), "{:?}", model.task().map(|t| &t.problem));
        assert!(decisions(shell, SP).get("uprating_rate").is_some(), "the plan holds a rate");
    }
    window.idle(2);
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    let reached = tab_to(&mut window, "How it rises each year");
    assert!(focused_name(&window).starts_with("How it rises each year"), "Tab reaches the decision: {reached:?}");
    assert!(window.by_label("Yearly rate").is_some(), "the rate is shown while a fixed rise is chosen");
    let before = decisions(&shell.borrow().model, SP);

    // Back to rising with prices: the rate is no longer shown, so the change must not send it.
    window.key(Key::ArrowUp, Modifiers::NONE).idle(4);
    assert!(window.by_label("Yearly rate").is_none(), "it is not shown");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the change saves");
    let after = decisions(&shell.borrow().model, SP);
    assert_ne!(after.get("uprating"), before.get("uprating"), "the change was taken: {after}");
    assert!(after.get("uprating_rate").is_none(), "the hidden rate was not sent: {after}");
    Ok(())
}

/// The juggling of the Entitlements section's list, form and details beside the account's (#458) gave way to one task:
/// whichever item it is on, an account or a pension income, chosen or new, no two of its controls share a name.
#[test]
fn the_task_names_each_control_once_on_a_pension_income_an_account_and_a_new_pension_income() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    let model = model_of(&shell.borrow().model);
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with("Paid to ")), "who it is paid to is said: {lines:?}");
    assert!(window.by_label("Remove the pension income…").is_some(), "the pension income is chosen");
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());

    press(&mut window, "Morgan SIPP")?;
    assert!(window.by_label("Remove the account…").is_some(), "the account's fields in its place");
    assert!(window.by_label("Remove the pension income…").is_none(), "and the pension income's are gone");
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new());

    press(&mut window, "A new one")?;
    pick_kind(&mut window, &model, "uk.state_pension")?;
    let names = control_names(&window);
    assert!(names.iter().any(|n| n.starts_with("Paid to")), "a new one asks who it is paid to: {names:?}");
    assert!(window.by_label("Add the pension income").is_some(), "and is added as a pension income");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the new one too");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    assert!(!task_open(&window), "Cancel closes it");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn a_pension_income_changed_elsewhere_closes_its_task_and_a_change_to_another_item_leaves_it_open() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut task = model_of(&shell);
    choose(&mut task, &mut shell, SP);
    edit(&mut task, &mut shell, |d| d.name = "Typed here".to_owned())?;
    // Another view renames the other State Pension and records a balance: neither is what the task changes.
    let mut other = model_of(&shell);
    choose(&mut other, &mut shell, "morgan-sp");
    edit(&mut other, &mut shell, |d| d.name = "Renamed elsewhere".to_owned())?;
    other.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(other.task().is_none(), "{:?}", other.task().map(|t| &t.problem));
    let account = other.accounts().first().map(|a| a.id.clone()).ok_or("an account")?;
    other.apply(&mut shell, AccountsIntent::Select(account));
    let balance = BalanceDraft { as_of: Month { year: 2040, month: 1 }, balance: Some(1_000.0), cost_basis: None };
    other.apply(&mut shell, AccountsIntent::EditBalance(balance));
    other.apply(&mut shell, AccountsIntent::Record);
    assert!(other.problem().is_none(), "{:?}", other.problem());
    task.refresh(&shell);
    assert_eq!(task.task().map(|t| t.draft.name.as_str()), Some("Typed here"), "the task stays open, as typed");

    // Its decisions in this plan changed elsewhere: it closes.
    choose(&mut other, &mut shell, SP);
    edit(&mut other, &mut shell, |d| {
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    other.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(other.task().is_none(), "{:?}", other.task().map(|t| &t.problem));
    task.take_said();
    task.refresh(&shell);
    assert!(task.task().is_none(), "the task closes");
    let said = task.take_said();
    let closed = "This pension income was changed elsewhere, so its task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    task.apply(&mut shell, AccountsIntent::ConfirmTask);
    let kept = model_of(&shell).incomes().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(kept.as_deref(), Some(SP_NAME), "what was typed was saved nowhere");

    // Renamed elsewhere: closed too.
    choose(&mut task, &mut shell, SP);
    choose(&mut other, &mut shell, SP);
    edit(&mut other, &mut shell, |d| d.name = "Renamed again".to_owned())?;
    other.apply(&mut shell, AccountsIntent::ConfirmTask);
    task.take_said();
    task.refresh(&shell);
    assert!(task.task().is_none(), "a rename elsewhere closes it");
    let said = task.take_said();
    assert!(said.iter().any(|s| s == "This pension income was changed elsewhere, so its task was closed."), "{said:?}");
    Ok(())
}

#[test]
fn a_pension_income_named_as_an_account_is_told_apart_in_the_question_the_heading_the_announcement_and_removal()
-> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = model_of(&shell).accounts().first().map(|a| a.name.clone()).ok_or("an account")?;
    let mut model = model_of(&shell);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name.clone_from(&account))?;
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let said = model.take_said();
    let apart = format!("{account} (2)");
    assert!(said.iter().any(|s| s == &format!("Changed the pension income {apart}.")), "{said:?}");
    let names: Vec<String> = model_of(&shell).task_items().into_iter().map(|i| i.name).collect();
    assert!(names.contains(&format!("{account} (1)")) && names.contains(&apart), "the question: {names:?}");

    let (mut window, _shell) = window_over(shell, View::Accounts);
    open_task(&mut window);
    press(&mut window, &apart)?;
    assert!(shown(&window).iter().any(|t| t == &apart), "the fields' heading: {:?}", shown(&window));
    press(&mut window, "Remove the pension income…")?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with(&format!("Remove {apart}?"))), "the removal: {lines:?}");
    Ok(())
}

#[test]
fn a_link_from_another_screen_keeps_a_typed_pension_income_task_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    type_into(&mut window, "Name", "Typed here");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(AddForm::Account);
        window.idle(4);
    });
    assert_eq!(field_value(&window, "Name"), "Typed here", "what was typed is kept");
    assert_eq!(focused_name(&window), HEADING, "the task's heading takes the focus");
    assert!(
        said.iter().any(|s| s.starts_with("Add or change an account is still open with what was typed")),
        "and the live region says why: {said:?}"
    );
    let kept = "Add or change an account is still open with what was typed";
    assert!(
        shown(&window).iter().any(|t| t.starts_with(kept)),
        "and the task says why at its top: {:?}",
        shown(&window)
    );
    // Another item chosen starts the draft afresh: what was kept is gone, and so is the note that it was.
    let other = model_of(&shell.borrow().model).accounts().first().map(|a| a.name.clone()).ok_or("an account")?;
    press(&mut window, &other)?;
    // What was typed is asked about first.
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name"), other, "the account is chosen");
    assert!(!shown(&window).iter().any(|t| t.starts_with(kept)), "the note goes with it: {:?}", shown(&window));
    Ok(())
}

#[test]
fn the_tile_counts_the_pension_incomes_beside_the_accounts() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let model = model_of(&shell);
    let TileStatus::Count(said) = model.tile_status() else { return Err("every sample account has a balance".into()) };
    let incomes = model.incomes().len();
    assert!(said.contains(&format!("{incomes} pension incomes")), "the tile counts them: {said}");
    assert!(said.contains(&format!("{} accounts", model.accounts().len())), "beside the accounts: {said}");
    Ok(())
}

#[test]
fn a_save_whose_decisions_are_refused_after_its_name_was_saved_says_so_stays_open_and_saves_them_on_retry() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let before = decisions(&shell, SP);
    // The pack has no such way to rise: `set_policy` refuses it once the name is saved.
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.name = "Renamed in the task".to_owned();
        d.policy.insert("uprating".to_owned(), json!("no_such_rise"));
    })?;
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    let saved = model_of(&shell).incomes().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(saved.as_deref(), Some("Renamed in the task"), "the name was saved");
    assert_eq!(decisions(&shell, SP), before, "the refused decision was not");
    let said = model.take_said();
    let split = "The name and facts were saved; the decisions in Retire at 60 were not: ";
    assert!(said.iter().any(|s| s.starts_with(split)), "said plainly: {said:?}");
    assert!(!said.iter().any(|s| s.starts_with("Changed the pension income")), "not as a plain change: {said:?}");
    let problem = model.task().and_then(|t| t.problem.clone()).ok_or("the task stays open")?;
    assert_eq!(problem.0, AccountField::Decisions, "beside the decisions: {}", problem.1);
    model.refresh(&shell);
    assert!(model.task().is_some(), "its own save is no change made elsewhere");

    edit(&mut model, &mut shell, |d| {
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    let generation = shell.generation();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "the retry saves and closes: {:?}", model.task().map(|t| &t.problem));
    assert_eq!(shell.generation(), generation + 1, "with one change, its decisions only");
    assert_eq!(decisions(&shell, SP).get("uprating"), Some(&json!("none")));
    let saved = model_of(&shell).incomes().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(saved.as_deref(), Some("Renamed in the task"), "and the name as it was saved");
    Ok(())
}

/// Renames pension income `id` to `name` through the task, as a user does.
fn rename_income(model: &mut AccountsModel, shell: &mut ShellModel, id: &str, name: &str) -> Got<()> {
    choose(model, shell, id);
    edit(model, shell, |d| d.name = name.to_owned())?;
    model.apply(shell, AccountsIntent::ConfirmTask);
    assert!(model.task().is_none(), "the rename is saved: {:?}", model.task().map(|t| &t.problem));
    Ok(())
}

#[test]
fn an_account_that_shares_its_name_with_a_pension_income_is_named_alike_in_every_accounts_task() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&shell);
    let account = model.accounts().first().cloned().ok_or("the sample has an account")?;
    rename_income(&mut model, &mut shell, SP, &account.name)?;
    model.refresh(&shell);
    let apart = format!("{} (1)", account.name);
    let in_task = model.task_items().into_iter().find(|i| i.key == Holding::Account(account.id.clone()));
    assert_eq!(in_task.map(|i| i.name), Some(apart.clone()), "the account task tells the two apart");
    let in_balance = model.balance_items().into_iter().find(|i| i.key == account.id).map(|i| i.name);
    assert_eq!(in_balance, Some(apart.clone()), "Record a balance names the account as the account task does");
    let in_contributions = model.contribution_items(&shell).into_iter().find(|i| i.key == account.id).map(|i| i.name);
    assert_eq!(in_contributions, Some(apart), "and so does Add or change contributions");
    Ok(())
}

#[test]
fn in_the_what_if_mode_a_split_save_says_the_name_and_facts_were_held_not_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = model_of(&shell);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.name = "Renamed in the task".to_owned();
        d.policy.insert("uprating".to_owned(), json!("no_such_rise"));
    })?;
    model.take_said();
    model.apply(&mut shell, AccountsIntent::ConfirmTask);
    assert_eq!(shell.what_if_edits().len(), 1, "the name is held as a what-if edit");
    assert!(!shell.unsaved(), "and nothing waits to be saved");
    let said = model.take_said();
    let held = "The name and facts were held as a what-if edit; the decisions in Retire at 60 were not: ";
    assert!(said.iter().any(|s| s.starts_with(held)), "said as held, not saved: {said:?}");
    assert!(!said.iter().any(|s| s.contains("were saved")), "never as saved: {said:?}");
    let problem = model.task().and_then(|t| t.problem.clone()).ok_or("the task stays open")?;
    assert!(problem.1.starts_with(held), "beside the decisions too: {}", problem.1);
    Ok(())
}
