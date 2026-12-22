//! Pension incomes in the Income hub's "Add or change a pension income" task (#572, the lead's ruling #570: whatever
//! pays a yearly amount goes on Income): the pack's pension-income kinds (the household's entitlements) and a pension
//! paying a fixed yearly amount (a `defined_benefit` income stream). Its view model run headless over the England UK
//! sample (docs/07 §11.7 C11), and what a keyboard and a screen reader reach in it (C9, rule 21). The tests of the
//! Accounts task's pension incomes (#461) moved here with them; the account task now holds accounts only.

use crate::account_task::{
    HEADING as ACCOUNT_HEADING, field_value, model_of as accounts_of, open_task as open_account_task, press, shown,
    type_into,
};
use crate::accounts::{Got, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::income::{control_names, shared_names};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::edit::{LIST_KINDS, REMOVE_ENTITLEMENT};
use retirecraft_ops::{Session, call, households, sample};
use retirecraft_store::Store;
use retirecraft_ui::screens::accounts::HoldingKind;
use retirecraft_ui::screens::data::{IncomeCharacter, Kinds};
use retirecraft_ui::screens::income::{IncomeIntent, IncomeModel, Item, StreamDraft};
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::pension_income::{PensionIncomeDraft, kind_name};
use retirecraft_ui::screens::pension_task::{
    PensionDraft, PensionField, PensionIntent, PensionItem, PensionKind, fixed_name, is_fixed_pension, kind_choices,
};
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use serde_json::{Map, Value, json};

/// The England sample's State Pension of Ellis, and its name.
const SP: &str = "ellis-sp";
const SP_NAME: &str = "Ellis State Pension";
/// The England sample's defined benefit pension of Ellis, whose tax-free lump sum is a decision.
const DB: &str = "ellis-db";

/// The tile's title, which its button is named by.
pub const TILE: &str = "Add or change a pension income";
/// The heading of the task the tile opens.
pub const HEADING: &str = "Income: add or change a pension income";

/// The Income screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> IncomeModel {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// Carries out `intent` of the pension task.
fn act(model: &mut IncomeModel, shell: &mut ShellModel, intent: PensionIntent) {
    model.apply(shell, IncomeIntent::Pension(intent));
}

/// The task's draft, while it is open.
fn draft(model: &IncomeModel) -> Got<PensionDraft> {
    Ok(model.pension_task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// The task's draft of a pension income of the pack's kind.
fn pack_draft(model: &IncomeModel) -> Got<PensionIncomeDraft> {
    match draft(model)? {
        PensionDraft::Pack(draft) => Ok(draft),
        PensionDraft::Fixed(_) => Err("a pension income of the pack's kind".into()),
    }
}

/// Changes the task's draft of a pension income of the pack's kind as `edit` does.
fn edit(model: &mut IncomeModel, shell: &mut ShellModel, edit: impl FnOnce(&mut PensionIncomeDraft)) -> Got<()> {
    let mut next = pack_draft(model)?;
    edit(&mut next);
    act(model, shell, PensionIntent::Edit(Box::new(PensionDraft::Pack(next))));
    Ok(())
}

/// Changes the task's draft of a pension paying a fixed yearly amount as `edit` does.
fn edit_fixed(model: &mut IncomeModel, shell: &mut ShellModel, edit: impl FnOnce(&mut StreamDraft)) -> Got<()> {
    let PensionDraft::Fixed(mut next) = draft(model)? else { return Err("a pension paying a fixed amount".into()) };
    edit(&mut next);
    act(model, shell, PensionIntent::Edit(Box::new(PensionDraft::Fixed(next))));
    Ok(())
}

/// Opens the task on a new pension income and gives it kind `kind`, as the kind choice does.
fn new_of(model: &mut IncomeModel, shell: &mut ShellModel, kind: &PensionKind) -> Got<()> {
    act(model, shell, PensionIntent::Open);
    let next = model.pension_with_kind(&draft(model)?, kind);
    act(model, shell, PensionIntent::Edit(Box::new(next)));
    assert_eq!(draft(model)?.kind(), *kind, "the kind is taken");
    Ok(())
}

/// Opens the task on a new pension income of the pack's kind `kind`.
fn new_income(model: &mut IncomeModel, shell: &mut ShellModel, kind: &str) -> Got<()> {
    new_of(model, shell, &PensionKind::Pack(kind.to_owned()))
}

/// Opens the task on pension income `id` of the pack's kind.
fn choose(model: &mut IncomeModel, shell: &mut ShellModel, id: &str) {
    act(model, shell, PensionIntent::Open);
    act(model, shell, PensionIntent::Choose(Some(PensionItem::Pack(id.to_owned()))));
}

/// The plan shown's decisions about pension income `id`.
fn decisions(shell: &mut ShellModel, id: &str) -> Value {
    model_of(shell).pension_policy(id)
}

/// A JSON object's fields.
fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// Adds the pension paying a fixed yearly amount `name`, paid to Ellis, through the task; its id.
fn add_fixed(model: &mut IncomeModel, shell: &mut ShellModel, name: &str, amount: f64) -> Got<String> {
    new_of(model, shell, &PensionKind::Fixed)?;
    edit_fixed(model, shell, |d| {
        d.name = name.to_owned();
        d.owner = Some("ellis".to_owned());
        d.amount = Some(amount);
    })?;
    act(model, shell, PensionIntent::Confirm);
    assert!(model.pension_task().is_none(), "{name} is added: {:?}", model.pension_task().map(|t| &t.problem));
    let after = model_of(shell);
    let id = after.fixed_pensions().iter().find(|s| s.name == name).map(|s| s.id.clone());
    Ok(id.ok_or("the plan holds it")?)
}

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the task screen is open: its heading is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// Opens the task's kind choice and picks kind `kind`, by keyboard: the choice starts on the first kind.
fn pick_kind(window: &mut Fixture, model: &IncomeModel, kind: &PensionKind) -> Got<()> {
    let at = model.pension_kind_choices().iter().position(|k| k.key == *kind).ok_or("the kind is offered")?;
    let reached = tab_to(window, "Kind");
    assert!(focused_name(window).starts_with("Kind"), "Tab reaches the kind: {reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2);
    for _ in 0..at {
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    Ok(())
}

/// The names of the options of the list open.
fn listed(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let options = tree.with_role(Role::Node(AccessRole::ListBoxOption));
    options.into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

#[test]
fn the_question_lists_the_pension_incomes_by_name_with_their_kind_the_pack_s_before_the_fixed_amounts() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let fixed = add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    let model = model_of(&mut shell);
    let items = model.pension_items();
    assert_eq!(items.len(), model.entitlements().len() + 1, "every pension income, of either kind: {items:?}");
    let sp = items.iter().find(|i| i.key == PensionItem::Pack(SP.to_owned())).ok_or("the State Pension")?;
    assert_eq!(sp.name, SP_NAME, "each by its name");
    // The kind's name is the pack's, through the catalogue: the screen names none of its own (P2).
    let kind = kind_name(model.pension_kinds(), "uk.state_pension");
    assert!(sp.detail.starts_with(&kind), "with its kind as the detail: {}", sp.detail);
    let works = items.iter().find(|i| i.key == PensionItem::Fixed(fixed.clone())).ok_or("the fixed pension")?;
    assert!(works.detail.starts_with(fixed_name()), "{}", works.detail);
    let at = |key: &PensionItem| items.iter().position(|i| i.key == *key);
    assert!(at(&PensionItem::Fixed(fixed)) > at(&PensionItem::Pack(SP.to_owned())), "after the pack's: {items:?}");
    Ok(())
}

/// The pack's kinds first, in its order and by its names, then the fixed yearly amount: on a UK household, and on a US
/// one made through ops, since the window offers only the packs of the build.
#[test]
fn the_kind_choice_offers_the_pack_s_kinds_in_its_order_then_a_fixed_yearly_amount_for_the_uk_and_the_us() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let model = model_of(&mut shell);
    let dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(dir.path()));
    let abroad = json!({
        "id": "abroad", "name": "Ann's plan", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, abroad)?;
    let us: Kinds = serde_json::from_value(call(&session, LIST_KINDS, json!({ "household": "abroad" }))?)?;
    let uk = model.pension_kinds().to_vec();
    assert!(!uk.is_empty() && !us.entitlement_kinds.is_empty(), "each pack has pension-income kinds");
    for (pack, kinds) in [("uk", uk.clone()), ("us", us.entitlement_kinds.clone())] {
        let offered = kind_choices(&kinds);
        let keys: Vec<PensionKind> = offered.iter().map(|k| k.key.clone()).collect();
        let mut wanted: Vec<PensionKind> = kinds.iter().map(|k| PensionKind::Pack(k.id.clone())).collect();
        wanted.push(PensionKind::Fixed);
        assert_eq!(keys, wanted, "{pack}: the pack's kinds in its order, then the fixed yearly amount");
        for (choice, kind) in offered.iter().zip(&kinds) {
            assert_eq!(choice.name, kind_name(&kinds, &kind.id), "{pack}: named as the pack names it");
            assert_ne!(choice.name, kind.id, "{pack}: not by its id");
        }
        assert_eq!(offered.last().map(|k| k.name.as_str()), Some(fixed_name()));
        assert!(offered.iter().all(|k| !k.description.is_empty()), "{pack}: each says what it does");
        let fixed = offered.last().map(|k| k.description.clone()).unwrap_or_default();
        assert!(offered.first().is_some_and(|k| k.description != fixed), "the two kinds say how they differ");
    }
    assert_ne!(us.entitlement_kinds.first().map(|k| &k.id), uk.first().map(|k| &k.id), "each pack's own kinds");
    assert_eq!(model.pension_kind_choices().len(), uk.len() + 1, "the task offers the household's pack's");
    Ok(())
}

#[test]
fn the_account_task_offers_no_pension_income_and_no_pension_income_kind() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let income = model_of(&mut shell);
    let accounts = accounts_of(&shell);
    let pension_kinds: Vec<&str> = income.pension_kinds().iter().map(|k| k.id.as_str()).collect();
    let kinds = accounts.task_kinds();
    assert!(!kinds.is_empty(), "it offers the account kinds");
    for kind in &kinds {
        let HoldingKind::Account(id) = &kind.key;
        assert!(!pension_kinds.contains(&id.as_str()), "{id} is not a pension-income kind");
    }
    let items: Vec<String> = accounts.task_items().into_iter().map(|i| i.name).collect();
    for income in income.entitlements() {
        assert!(!items.contains(&income.name), "{} is not in its question: {items:?}", income.name);
    }
    assert_eq!(items.len(), accounts.accounts().len(), "it lists the accounts only");
    Ok(())
}

#[test]
fn the_income_task_offers_no_defined_benefit_character_and_lists_no_fixed_pension() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let fixed = add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    let model = model_of(&mut shell);
    assert!(model.streams().iter().any(|s| s.id == fixed), "the plan holds it as an income stream");
    assert!(model.income_streams().iter().all(|s| s.id != fixed), "the income task does not list it");
    let (mut window, _shell) = window_over(shell, View::Income);
    let reached = tab_to(&mut window, crate::income::TILE);
    assert!(focused_name(&window).starts_with(crate::income::TILE), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Works pension").is_none(), "the income task's question has no fixed pension");
    let reached = tab_to(&mut window, "Taxed as");
    assert!(focused_name(&window).starts_with("Taxed as"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(3);
    let options = listed(&window);
    assert!(!options.is_empty(), "the list is open");
    let defined_benefit = IncomeModel::character_name(&IncomeCharacter::DefinedBenefit.code());
    assert!(!options.contains(&defined_benefit), "{defined_benefit} is not offered: {options:?}");
    Ok(())
}

#[test]
fn uk_pension_incomes_added_with_their_decisions_give_every_plan_those_decisions() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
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
        act(&mut model, &mut shell, PensionIntent::Confirm);
        assert!(
            model.pension_task().is_none(),
            "{name} is added: {:?} {:?}",
            model.pension_task().map(|t| &t.problem),
            model.problem()
        );
        let said = model.take_said();
        assert!(said.iter().any(|s| s == &format!("Added the pension income {name}.")), "and said: {said:?}");
        let id = model_of(&mut shell).entitlements().iter().find(|e| e.name == *name).map(|e| e.id.clone());
        ids.push(id.ok_or("the pension income is held")?);
    }
    let after = model_of(&mut shell);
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
    let mut model = model_of(&mut shell);
    let before = model.entitlements().len();
    let generation = shell.generation();
    new_income(&mut model, &mut shell, "uk.defined_benefit")?;
    assert!(pack_draft(&model)?.policy.get("lump_sum").is_none(), "no lump sum is chosen for the person");
    let owner = model.people().first().map(|p| p.id.clone()).ok_or("a person")?;
    edit(&mut model, &mut shell, |d| {
        d.name = "Scheme pension".to_owned();
        d.owner = owner;
        d.pack.extend(object(json!({"annual_pension": 6000.0, "normal_pension_age": 65})));
    })?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert_eq!(shell.generation(), generation, "nothing was committed");
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("the task stays open, refused")?;
    assert_eq!(problem.0, PensionField::Decisions, "for its decisions");
    assert!(problem.1.contains("Tax-free lump sum"), "the task names the decision: {}", problem.1);
    assert!(model.take_said().contains(&problem.1), "and announces it");
    assert!(model.pension_alerts().contains_key("lump_sum"), "and says so beside it");

    // A choice that shows a required field of its own waits for that one too.
    edit(&mut model, &mut shell, |d| {
        d.policy.insert("lump_sum".to_owned(), json!("chosen"));
    })?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert_eq!(shell.generation(), generation, "still nothing was committed");
    let problem = model.pension_task().and_then(|t| t.problem.clone()).map(|p| p.1).unwrap_or_default();
    assert!(problem.contains("Lump sum") && !problem.contains("Tax-free"), "{problem}");

    edit(&mut model, &mut shell, |d| {
        d.policy.insert("lump_sum".to_owned(), json!("none"));
    })?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert!(model.pension_task().is_none(), "{:?}", model.pension_task().map(|t| &t.problem));
    assert!(model_of(&mut shell).entitlements().len() > before);
    Ok(())
}

/// #580 review: a save of a pension income chosen refuses a decision its change leaves unanswered, saying which, and
/// saves nothing.
#[test]
fn saving_a_pension_income_whose_changed_decision_leaves_one_unanswered_is_refused_and_saves_nothing() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let generation = shell.generation();
    choose(&mut model, &mut shell, DB);
    // A lump sum chosen asks its amount, left empty.
    edit(&mut model, &mut shell, |d| {
        d.name = "Renamed".to_owned();
        d.policy.insert("lump_sum".to_owned(), json!("chosen"));
    })?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("the task stays open, refused")?;
    assert_eq!(problem.0, PensionField::Decisions, "for its decisions: {}", problem.1);
    assert!(problem.1.starts_with("Answer ") && problem.1.ends_with(" before saving the changes."), "{}", problem.1);
    assert!(problem.1.contains("Lump sum"), "it names the one unanswered: {}", problem.1);
    assert!(model.take_said().contains(&problem.1), "and announces it");
    assert_eq!(shell.generation(), generation, "nothing was saved, the name neither");
    Ok(())
}

/// #580 review: a save that changes nothing closes the task, changes nothing and says so, for either kind.
#[test]
fn a_save_that_changes_nothing_closes_the_task_and_says_nothing_was_changed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let fixed = add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    let generation = shell.generation();
    for which in [PensionItem::Pack(SP.to_owned()), PensionItem::Fixed(fixed)] {
        act(&mut model, &mut shell, PensionIntent::Open);
        act(&mut model, &mut shell, PensionIntent::Choose(Some(which.clone())));
        model.take_said();
        act(&mut model, &mut shell, PensionIntent::Confirm);
        assert!(model.pension_task().is_none(), "{which:?}: the task closes");
        assert_eq!(model.take_said(), vec!["Nothing was changed.".to_owned()], "{which:?}: and says so");
        assert_eq!(shell.generation(), generation, "{which:?}: nothing was committed");
    }
    Ok(())
}

#[test]
fn an_add_held_for_a_decision_is_announced_as_well_as_shown() -> Got<()> {
    // One person: the pension income is paid to them from the start.
    let (_dir, shell) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (mut window, shell) = window_over(shell, View::Income);
    let generation = shell.borrow().model.generation();
    let model = model_of(&mut shell.borrow_mut().model);
    open_task(&mut window);
    // A defined benefit pension, whose lump sum is a decision the add needs (a State Pension needs none since #430).
    pick_kind(&mut window, &model, &PensionKind::Pack("uk.defined_benefit".to_owned()))?;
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
    let mut model = model_of(&mut shell);
    new_income(&mut model, &mut shell, "uk.state_pension")?;
    let started = pack_draft(&model)?;
    assert!(started.owner.is_empty(), "no one is chosen for them: {:?}", started.owner);
    assert!(started.policy.is_empty(), "and no decision is made for them: {:?}", started.policy);
    edit(&mut model, &mut shell, |d| d.name = "Extra".to_owned())?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("refused")?;
    assert_eq!(problem, (PensionField::Owner, "Choose who it is paid to.".to_owned()), "said beside Paid to");
    assert!(!shell.unsaved(), "nothing was added");

    // The same for a pension paying a fixed yearly amount, and its name and amount are asked first.
    act(&mut model, &mut shell, PensionIntent::Close);
    new_of(&mut model, &mut shell, &PensionKind::Fixed)?;
    edit_fixed(&mut model, &mut shell, |d| d.name.clear())?;
    assert_eq!(draft(&model)?.owner(), None, "no one is chosen for it either");
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("refused")?;
    assert_eq!(problem.0, PensionField::Name, "its name first: {}", problem.1);
    edit_fixed(&mut model, &mut shell, |d| d.name = "Works pension".to_owned())?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert_eq!(model.pension_task().and_then(|t| t.problem.clone()).map(|p| p.0), Some(PensionField::Owner));
    edit_fixed(&mut model, &mut shell, |d| d.owner = Some("ellis".to_owned()))?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("refused")?;
    assert_eq!(problem, (PensionField::Amount, "Type the yearly amount.".to_owned()), "said beside the amount");
    assert!(!shell.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn changing_a_pension_income_in_its_task_saves_its_name_facts_and_decisions_and_nothing_until_confirmed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let count = model.entitlements().len();
    let generation = shell.generation();
    choose(&mut model, &mut shell, SP);
    let shown = pack_draft(&model)?;
    assert_eq!(shown.name, SP_NAME, "the fields show the pension income chosen");
    assert_eq!(Value::Object(shown.policy.clone()), decisions(&mut shell, SP), "with the plan's decisions");
    edit(&mut model, &mut shell, |d| {
        d.name = "Ellis new State Pension".to_owned();
        d.pack.insert("weekly_forecast".to_owned(), json!(240.0));
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is typed");
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let left = model.pension_task().map(|t| &t.problem);
    assert!(left.is_none(), "the confirm closes the task: {left:?}");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Changed the pension income Ellis new State Pension."), "{said:?}");
    let after = model_of(&mut shell);
    assert_eq!(after.entitlements().len(), count, "none is added");
    let saved = after.entitlements().iter().find(|e| e.id == SP).ok_or("it keeps its id")?;
    assert_eq!(saved.name, "Ellis new State Pension");
    assert_eq!(saved.pack.get("weekly_forecast"), Some(&json!(240.0)), "its facts");
    assert_eq!(decisions(&mut shell, SP).get("uprating"), Some(&json!("none")), "and its decision in this plan");
    Ok(())
}

#[test]
fn a_pension_income_keeps_its_kind_and_who_it_is_paid_to() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let other = model.people().iter().map(|p| p.id.clone()).find(|p| p != "ellis").ok_or("a second person")?;
    choose(&mut model, &mut shell, SP);
    // Another kind, of the pack or the fixed yearly amount, is not taken once it exists.
    edit(&mut model, &mut shell, |d| d.kind = "uk.defined_benefit".to_owned())?;
    let fixed = model.pension_with_kind(&draft(&model)?, &PensionKind::Fixed);
    act(&mut model, &mut shell, PensionIntent::Edit(Box::new(fixed)));
    let kept = pack_draft(&model)?;
    assert_eq!(kept.kind, "uk.state_pension", "the kind is kept");
    edit(&mut model, &mut shell, |d| {
        d.owner = other;
        d.name = "Renamed".to_owned();
    })?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let saved = model_of(&mut shell).entitlements().iter().find(|e| e.id == SP).cloned().ok_or("held")?;
    assert_eq!((saved.owner.as_str(), saved.name.as_str()), ("ellis", "Renamed"), "and who it is paid to");
    Ok(())
}

#[test]
fn a_pension_paying_a_fixed_yearly_amount_keeps_its_kind_and_saves_its_changes() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let id = add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    let held = model_of(&mut shell).streams().into_iter().find(|s| s.id == id).cloned().ok_or("held")?;
    assert!(is_fixed_pension(&held), "an income of the defined-benefit character: {}", held.character);
    act(&mut model, &mut shell, PensionIntent::Open);
    act(&mut model, &mut shell, PensionIntent::Choose(Some(PensionItem::Fixed(id.clone()))));
    let to_pack = model.pension_with_kind(&draft(&model)?, &PensionKind::Pack("uk.state_pension".to_owned()));
    act(&mut model, &mut shell, PensionIntent::Edit(Box::new(to_pack)));
    assert_eq!(draft(&model)?.kind(), PensionKind::Fixed, "the kind is kept");
    edit_fixed(&mut model, &mut shell, |d| d.amount = Some(6_000.0))?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert!(model.pension_task().is_none(), "{:?}", model.pension_task().map(|t| &t.problem));
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Changed the pension income Works pension."), "{said:?}");
    let saved = model_of(&mut shell).streams().into_iter().find(|s| s.id == id).cloned().ok_or("it keeps its id")?;
    assert!((saved.annual_amount - 6_000.0).abs() < 1e-9 && is_fixed_pension(&saved), "{saved:?}");
    Ok(())
}

/// A pension paying a fixed yearly amount added in the task is an income of the plan: on the Income timeline, in the
/// income by year and in the Cash flow, by its name.
#[test]
fn a_pension_paying_a_fixed_yearly_amount_shows_on_the_timeline_the_income_by_year_and_the_cash_flow() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    let model = model_of(&mut shell);
    assert!(model.timeline_rows().iter().any(|r| r.label == "Works pension"), "on the timeline");
    let run = shell.cash_flow().ok_or("a household and a scenario are open")?;
    run.wait();
    let landed = run.landed().ok_or("the run lands")?.clone();
    let flow = run.model().ok_or("a cash flow")?;
    let paid = flow.series.iter().any(|s| s.name == "Works pension" && s.values.iter().any(|v| *v > 0.0));
    assert!(paid, "in the cash flow");
    let yearly = model.income_by_year(&landed);
    let names: Vec<&str> = yearly.series.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"Works pension"), "the income by year: {names:?}");
    Ok(())
}

#[test]
fn removing_a_pension_income_previews_first_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let before = model.entitlements().len();
    let generation = shell.generation();
    choose(&mut model, &mut shell, SP);
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Entitlement(SP.to_owned())));
    let removal = model.removal().ok_or("the preview is shown")?;
    assert!(removal.name == SP_NAME && removal.op == REMOVE_ENTITLEMENT, "{removal:?}");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, IncomeIntent::CancelRemove);
    assert_eq!(model_of(&mut shell).entitlements().len(), before, "Keep it keeps it");
    assert!(model.pension_task().is_some(), "and the task open");
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Entitlement(SP.to_owned())));
    model.take_said();
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    assert!(model_of(&mut shell).entitlements().len() < before, "the confirm removes it");
    assert!(model.pension_task().is_none(), "and closes the task");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == &format!("Removed the pension income {SP_NAME}.")), "{said:?}");
    assert!(model_of(&mut shell).timeline_rows().iter().all(|r| r.label != SP_NAME), "and it leaves the timeline");

    // A pension paying a fixed yearly amount is removed from its task too, and closes it.
    let fixed = add_fixed(&mut model, &mut shell, "Works pension", 5_000.0)?;
    act(&mut model, &mut shell, PensionIntent::Open);
    act(&mut model, &mut shell, PensionIntent::Choose(Some(PensionItem::Fixed(fixed.clone()))));
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Stream(fixed.clone())));
    assert_eq!(model.removal().map(|r| r.name.as_str()), Some("Works pension"), "asked by its name");
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    assert!(model.pension_task().is_none(), "the removal closes the task");
    assert!(model_of(&mut shell).streams().iter().all(|s| s.id != fixed), "and removes it");
    Ok(())
}

#[test]
fn in_the_what_if_mode_an_edit_is_held_and_one_the_copy_refuses_is_not() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = model_of(&mut shell);
    // A basis the pack doesn't have: the copy refuses it, so it is not held.
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.pack.insert("basis".to_owned(), json!("no_such_basis"));
    })?;
    model.take_said();
    shell.take_toasts();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once: {toasts:?}");
    assert!(model.problem().is_some() && model.take_said().is_empty(), "said why, and nothing announced as done");
    assert!(model.pension_task().is_some(), "the task stays open with what was typed");

    act(&mut model, &mut shell, PensionIntent::Close);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name = "What-if pension".to_owned())?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    let held = |shell: &mut ShellModel| model_of(shell).entitlements().iter().any(|e| e.name == "What-if pension");
    assert!(held(&mut shell), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    assert!(!held(&mut shell) && !shell.unsaved());
    Ok(())
}

#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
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
    let (_dir, mut window, shell) = window(View::Income)?;
    {
        let shell = &mut shell.borrow_mut().model;
        let mut model = model_of(shell);
        choose(&mut model, shell, SP);
        edit(&mut model, shell, |d| {
            d.policy.insert("uprating".to_owned(), json!("fixed"));
            d.policy.insert("uprating_rate".to_owned(), json!(0.02));
        })?;
        act(&mut model, shell, PensionIntent::Confirm);
        assert!(model.pension_task().is_none(), "{:?}", model.pension_task().map(|t| &t.problem));
        assert!(decisions(shell, SP).get("uprating_rate").is_some(), "the plan holds a rate");
    }
    window.idle(2);
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    let reached = tab_to(&mut window, "How it rises each year");
    assert!(focused_name(&window).starts_with("How it rises each year"), "Tab reaches the decision: {reached:?}");
    assert!(window.by_label("Yearly rate").is_some(), "the rate is shown while a fixed rise is chosen");
    let before = decisions(&mut shell.borrow_mut().model, SP);

    // Back to rising with prices: the rate is no longer shown, so the change must not send it.
    window.key(Key::ArrowUp, Modifiers::NONE).idle(4);
    assert!(window.by_label("Yearly rate").is_none(), "it is not shown");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the change saves");
    let after = decisions(&mut shell.borrow_mut().model, SP);
    assert_ne!(after.get("uprating"), before.get("uprating"), "the change was taken: {after}");
    assert!(after.get("uprating_rate").is_none(), "the hidden rate was not sent: {after}");
    Ok(())
}

/// Whichever pension income the task is on, of the pack's kind or a fixed yearly amount, chosen or new, no two of its
/// controls share a name, and Cancel gives the focus back to the tile.
#[test]
fn the_task_names_each_control_once_on_a_pension_income_a_new_fixed_amount_and_a_new_pension_income() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = model_of(&mut shell.borrow_mut().model);
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with("Paid to ")), "who it is paid to is said: {lines:?}");
    assert!(lines.iter().any(|t| t.starts_with("Kind: ")), "and its kind, as text: {lines:?}");
    assert!(window.by_label("Remove the pension income…").is_some(), "the pension income is chosen");
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());

    press(&mut window, "A new one")?;
    pick_kind(&mut window, &model, &PensionKind::Fixed)?;
    let names = control_names(&window);
    for asked in ["Paid to", "Yearly amount"] {
        assert!(names.iter().any(|n| n.starts_with(asked)), "a fixed amount asks {asked}: {names:?}");
    }
    assert!(!names.iter().any(|n| n.starts_with("Taxed as")), "and not how it is taxed: {names:?}");
    assert!(window.by_label("Remove the pension income…").is_none(), "a new one has no removal");
    assert_eq!(shared_names(names), Vec::<String>::new());
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the fixed amount too");

    pick_kind(&mut window, &model, &PensionKind::Pack("uk.state_pension".to_owned()))?;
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
fn the_tile_opens_its_task_with_the_focus_on_its_heading_and_back_and_escape_give_it_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label(crate::income::TILE).is_none(), "the task takes the hub's place");
    assert_eq!(shell.borrow().model.view(), View::Income, "in the same menu entry");
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    let first = focused_name(&window);
    assert!(first.starts_with("Back to Income"), "Tab goes on from the heading: {first}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "Back with nothing typed closes it at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    // Escape on the heading, with nothing typed, closes it without asking.
    open_task(&mut window);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));

    // Escape in a field, after typing, asks first, as Cancel does; Keep editing keeps what was typed.
    open_task(&mut window);
    type_into(&mut window, "Name", "Typed here");
    assert!(focused_name(&window).starts_with("Name"), "the focus is in the field: {}", focused_name(&window));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape asks first");
    press(&mut window, "Keep editing")?;
    assert!(task_open(&window) && field_value(&window, "Name") == "Typed here", "and Keep editing keeps it");
    let reached = tab_to(&mut window, "Back to Income");
    assert!(focused_name(&window).starts_with("Back to Income"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Discard").is_some(), "Back asks first too");
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes it");
    assert!(focused_name(&window).starts_with(TILE), "after Discard: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn a_fixed_yearly_amount_added_by_keyboard_is_refused_beside_its_amount_then_added_with_the_focus_on_the_tile()
-> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = model_of(&mut shell.borrow_mut().model);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    pick_kind(&mut window, &model, &PensionKind::Fixed)?;
    type_into(&mut window, "Name", "Works pension");
    let reached = tab_to(&mut window, "Paid to");
    assert!(focused_name(&window).starts_with("Paid to"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2);
    let options = listed(&window);
    // The tree does not keep the list's order, so only what it offers is checked: each person, and no one yet.
    for offered in ["Ellis", "Morgan", "No one chosen"] {
        assert!(options.iter().any(|o| o.starts_with(offered)), "{offered} is offered: {options:?}");
    }
    assert_eq!(options.len(), 3, "and nothing else: {options:?}");
    window.key(Key::Escape, Modifiers::NONE).idle(2);
    // The arrows on the closed choice move between its entries.
    for _ in 0..options.len() {
        if field_value(&window, "Paid to").starts_with("Ellis") {
            break;
        }
        window.key(Key::ArrowUp, Modifiers::NONE).idle(2);
    }
    let chosen = field_value(&window, "Paid to");
    assert!(chosen.starts_with("Ellis"), "Ellis is chosen: {chosen}");
    let said = said_after(&mut window, 4, |window| {
        let reached = tab_to(window, "Add the pension income");
        assert!(focused_name(window).starts_with("Add the pension income"), "{reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(1);
    });
    assert!(said.iter().any(|s| s == "Type the yearly amount."), "the refusal is announced: {said:?}");
    assert!(task_open(&window), "the task stays open");
    assert!(shown(&window).iter().any(|t| t == "Type the yearly amount."), "and says why beside the amount");
    assert_eq!(field_value(&window, "Name"), "Works pension", "with what was typed");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was committed");

    type_into(&mut window, "Yearly amount", "5000");
    let said = said_after(&mut window, 4, |window| {
        let reached = tab_to(window, "Add the pension income");
        assert!(focused_name(window).starts_with("Add the pension income"), "{reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(1);
    });
    assert!(!task_open(&window), "the confirm closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.starts_with("Added the pension income Works pension")), "{said:?}");
    let model = model_of(&mut shell.borrow_mut().model);
    let added = model.fixed_pensions().into_iter().find(|s| s.name == "Works pension").cloned().ok_or("added")?;
    assert_eq!(added.owner.as_deref(), Some("ellis"), "paid to the person chosen");
    let TileStatus::Count(count) = model.pension_tile_status() else { return Err("the tile counts".into()) };
    assert!(count.starts_with(&format!("{} ", model.entitlements().len() + 1)), "with it: {count}");
    Ok(())
}

#[test]
fn a_pension_income_changed_elsewhere_closes_its_task_and_a_change_to_another_item_leaves_it_open() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut task = model_of(&mut shell);
    choose(&mut task, &mut shell, SP);
    edit(&mut task, &mut shell, |d| d.name = "Typed here".to_owned())?;
    // Another view renames the other State Pension and records a balance: neither is what the task changes.
    let mut other = model_of(&mut shell);
    choose(&mut other, &mut shell, "morgan-sp");
    edit(&mut other, &mut shell, |d| d.name = "Renamed elsewhere".to_owned())?;
    act(&mut other, &mut shell, PensionIntent::Confirm);
    assert!(other.pension_task().is_none(), "{:?}", other.pension_task().map(|t| &t.problem));
    let account = other.accounts().first().map(|a| a.id.clone()).ok_or("an account")?;
    crate::accounts::record_elsewhere(&mut shell, &account, Month { year: 2040, month: 1 }, 1_000.0)?;
    task.refresh(&mut shell);
    let typed = task.pension_task().map(|t| t.draft.name().to_owned());
    assert_eq!(typed.as_deref(), Some("Typed here"), "the task stays open, as typed");

    // Its decisions in this plan changed elsewhere: it closes.
    choose(&mut other, &mut shell, SP);
    edit(&mut other, &mut shell, |d| {
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    act(&mut other, &mut shell, PensionIntent::Confirm);
    assert!(other.pension_task().is_none(), "{:?}", other.pension_task().map(|t| &t.problem));
    task.take_said();
    task.refresh(&mut shell);
    assert!(task.pension_task().is_none(), "the task closes");
    let said = task.take_said();
    let closed = "This pension income was changed elsewhere, so its task was closed, and what was typed was not saved.";
    assert!(said.iter().any(|s| s == closed), "and says so: {said:?}");
    act(&mut task, &mut shell, PensionIntent::Confirm);
    let kept = model_of(&mut shell).entitlements().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(kept.as_deref(), Some(SP_NAME), "what was typed was saved nowhere");

    // Renamed elsewhere: closed too.
    choose(&mut task, &mut shell, SP);
    choose(&mut other, &mut shell, SP);
    edit(&mut other, &mut shell, |d| d.name = "Renamed again".to_owned())?;
    act(&mut other, &mut shell, PensionIntent::Confirm);
    task.take_said();
    task.refresh(&mut shell);
    assert!(task.pension_task().is_none(), "a rename elsewhere closes it");
    let said = task.take_said();
    assert!(said.iter().any(|s| s == "This pension income was changed elsewhere, so its task was closed."), "{said:?}");
    Ok(())
}

/// Two pension incomes that share a name are told apart, by their place among the task's items, wherever the task
/// names one. (An account no longer shares the question with them: see the next test.)
#[test]
fn two_pension_incomes_that_share_a_name_are_told_apart_in_the_question_the_heading_the_announcement_and_removal()
-> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let later = model.entitlements().iter().find(|e| e.id == DB).map(|e| e.name.clone()).ok_or("the DB pension")?;
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name.clone_from(&later))?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let said = model.take_said();
    let apart = format!("{later} (1)");
    assert!(said.iter().any(|s| s == &format!("Changed the pension income {apart}.")), "{said:?}");
    let names: Vec<String> = model_of(&mut shell).pension_items().into_iter().map(|i| i.name).collect();
    assert!(names.contains(&format!("{later} (2)")) && names.contains(&apart), "the question: {names:?}");

    let (mut window, _shell) = window_over(shell, View::Income);
    open_task(&mut window);
    press(&mut window, &apart)?;
    assert!(shown(&window).iter().any(|t| t == &apart), "the fields' heading: {:?}", shown(&window));
    press(&mut window, "Remove the pension income…")?;
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with(&format!("Remove {apart}?"))), "the removal: {lines:?}");
    Ok(())
}

/// Accounts and pension incomes are in tasks of their own now: an account that shares its name with a pension income
/// keeps its own name in every Accounts task, with nothing added to tell it apart.
#[test]
fn an_account_that_shares_its_name_with_a_pension_income_keeps_its_own_name_in_every_accounts_task() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = accounts_of(&shell).accounts().first().cloned().ok_or("the sample has an account")?;
    let mut model = model_of(&mut shell);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name.clone_from(&account.name))?;
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let left = model.pension_task().map(|t| &t.problem);
    assert!(left.is_none(), "the rename is saved: {left:?}");
    let accounts = accounts_of(&shell);
    let in_task = accounts.task_items().into_iter().find(|i| i.name.starts_with(&account.name)).map(|i| i.name);
    assert_eq!(in_task, Some(account.name.clone()), "the account task names it by its own name");
    let in_balance = accounts.balance_items().into_iter().find(|i| i.key == account.id).map(|i| i.name);
    assert_eq!(in_balance, Some(account.name.clone()), "Record a balance too");
    let in_contributions =
        accounts.contribution_items(&shell).into_iter().find(|i| i.key == account.id).map(|i| i.name);
    assert_eq!(in_contributions, Some(account.name), "and Add or change contributions");
    Ok(())
}

#[test]
fn a_link_from_another_screen_keeps_a_typed_pension_income_task_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_task(&mut window);
    press(&mut window, SP_NAME)?;
    type_into(&mut window, "Name", "Typed here");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(AddForm::Income);
        window.idle(4);
    });
    assert_eq!(field_value(&window, "Name"), "Typed here", "what was typed is kept");
    assert_eq!(focused_name(&window), HEADING, "the task's heading takes the focus");
    let kept = "Add or change a pension income is still open with what was typed";
    assert!(said.iter().any(|s| s.starts_with(kept)), "and the live region says why: {said:?}");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.starts_with(kept)), "and the task says why at its top: {lines:?}");
    // Another item chosen starts the draft afresh: what was kept is gone, and so is the note that it was.
    press(&mut window, "Morgan State Pension")?;
    // What was typed is asked about first.
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name"), "Morgan State Pension", "the other is chosen");
    assert!(!shown(&window).iter().any(|t| t.starts_with(kept)), "the note goes with it: {:?}", shown(&window));
    Ok(())
}

#[test]
fn the_tile_counts_the_pension_incomes_and_the_account_tile_the_accounts_only() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let model = model_of(&mut shell);
    let TileStatus::Count(said) = model.pension_tile_status() else { return Err("the sample has some".into()) };
    let incomes = model.entitlements().len();
    assert_eq!(said, format!("{incomes} pension incomes"), "the tile counts them");
    let TileStatus::Count(accounts) = accounts_of(&shell).tile_status() else {
        return Err("every sample account has a balance".into());
    };
    assert!(!accounts.contains("pension income"), "the account tile counts accounts only: {accounts}");
    Ok(())
}

#[test]
fn a_save_whose_decisions_are_refused_after_its_name_was_saved_says_so_stays_open_and_saves_them_on_retry() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let before = decisions(&mut shell, SP);
    // The pack has no such way to rise: `set_policy` refuses it once the name is saved.
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.name = "Renamed in the task".to_owned();
        d.policy.insert("uprating".to_owned(), json!("no_such_rise"));
    })?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let saved = model_of(&mut shell).entitlements().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(saved.as_deref(), Some("Renamed in the task"), "the name was saved");
    assert_eq!(decisions(&mut shell, SP), before, "the refused decision was not");
    let said = model.take_said();
    let split = "The name and facts were saved; the decisions in Retire at 60 were not: ";
    assert!(said.iter().any(|s| s.starts_with(split)), "said plainly: {said:?}");
    assert!(!said.iter().any(|s| s.starts_with("Changed the pension income")), "not as a plain change: {said:?}");
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("the task stays open")?;
    assert_eq!(problem.0, PensionField::Decisions, "beside the decisions: {}", problem.1);
    model.refresh(&mut shell);
    assert!(model.pension_task().is_some(), "its own save is no change made elsewhere");

    edit(&mut model, &mut shell, |d| {
        d.policy.insert("uprating".to_owned(), json!("none"));
    })?;
    let generation = shell.generation();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    let left = model.pension_task().map(|t| &t.problem);
    assert!(left.is_none(), "the retry saves and closes: {left:?}");
    assert_eq!(shell.generation(), generation + 1, "with one change, its decisions only");
    assert_eq!(decisions(&mut shell, SP).get("uprating"), Some(&json!("none")));
    let saved = model_of(&mut shell).entitlements().iter().find(|e| e.id == SP).map(|e| e.name.clone());
    assert_eq!(saved.as_deref(), Some("Renamed in the task"), "and the name as it was saved");
    Ok(())
}

#[test]
fn in_the_what_if_mode_a_split_save_says_the_name_and_facts_were_held_not_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = model_of(&mut shell);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| {
        d.name = "Renamed in the task".to_owned();
        d.policy.insert("uprating".to_owned(), json!("no_such_rise"));
    })?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Confirm);
    assert_eq!(shell.what_if_edits().len(), 1, "the name is held as a what-if edit");
    assert!(!shell.unsaved(), "and nothing waits to be saved");
    let said = model.take_said();
    let held = "The name and facts were held as a what-if edit; the decisions in Retire at 60 were not: ";
    assert!(said.iter().any(|s| s.starts_with(held)), "said as held, not saved: {said:?}");
    assert!(!said.iter().any(|s| s.contains("were saved")), "never as saved: {said:?}");
    let problem = model.pension_task().and_then(|t| t.problem.clone()).ok_or("the task stays open")?;
    assert!(problem.1.starts_with(held), "beside the decisions too: {}", problem.1);
    Ok(())
}

/// The account task's line on where a pension income goes, and its link (#573): it opens Income's pension task on a new
/// pension income, with the focus on its heading, which is said. Opening the Income hub alone fails it.
#[test]
fn the_account_task_s_link_opens_the_pension_task_on_a_new_one_with_its_heading_focused_and_said() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    open_account_task(&mut window);
    let line = "A pension that pays a yearly amount";
    assert!(shown(&window).iter().any(|t| t.starts_with(line)), "the task says where: {:?}", shown(&window));
    let link = "Add a pension income on Income";
    let reached = tab_to(&mut window, link);
    assert!(focused_name(&window).starts_with(link), "Tab reaches the link: {reached:?}");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert_eq!(shell.borrow().model.view(), View::Income, "the link opens Income");
    assert!(task_open(&window), "with the pension task open, not the hub alone: {:?}", shown(&window));
    assert!(window.by_label("Add the pension income").is_some(), "on a new pension income: {:?}", shown(&window));
    assert_eq!(focused_name(&window), HEADING, "the task's heading takes the focus");
    assert!(said.iter().any(|s| s.starts_with(HEADING)), "and is said: {said:?}");
    Ok(())
}

/// The pension task's line on where a pension pot goes, and its link (#573): it opens Assets and debts' account task on
/// a new account, with the focus on its heading, which is said. Opening the hub alone fails it.
#[test]
fn the_pension_task_s_link_opens_the_account_task_on_a_new_one_with_its_heading_focused_and_said() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_task(&mut window);
    let line = "A pension pot or retirement account, with a balance you draw from, is added on Assets and debts.";
    assert!(shown(&window).iter().any(|t| t == line), "the task says where: {:?}", shown(&window));
    let link = "Add a pension pot or retirement account on Assets and debts";
    let reached = tab_to(&mut window, link);
    assert!(focused_name(&window).starts_with(link), "Tab reaches the link: {reached:?}");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert_eq!(shell.borrow().model.view(), View::Accounts, "the link opens Assets and debts");
    assert!(window.by_label(ACCOUNT_HEADING).is_some(), "with the account task open: {:?}", shown(&window));
    assert!(window.by_label("Add the account").is_some(), "on a new account: {:?}", shown(&window));
    assert_eq!(focused_name(&window), ACCOUNT_HEADING, "the task's heading takes the focus");
    assert!(said.iter().any(|s| s.starts_with(ACCOUNT_HEADING)), "and is said: {said:?}");
    Ok(())
}

/// The tile names every kind the pack offers, so a state benefit is not left unnamed (#601), and no signpost says one
/// country's word for a balance alone: the pension task's and the annuity tile's say both.
#[test]
fn the_pension_tile_names_the_pack_s_kinds_and_the_signposts_say_both_words_for_a_balance() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = model_of(&mut shell.borrow_mut().model);
    let names: Vec<String> = model.pension_kinds().iter().map(|k| kind_name(model.pension_kinds(), &k.id)).collect();
    assert!(names.len() > 1, "the pack has pension-income kinds: {names:?}");
    let hub = shown(&window);
    let tile = hub.iter().find(|t| t.starts_with("Adds or changes a pension income")).ok_or("the tile's line")?;
    for name in &names {
        assert!(tile.contains(name.as_str()), "the tile names {name}: {tile}");
    }
    open_task(&mut window);
    let mut texts = hub;
    texts.extend(shown(&window));
    let pots: Vec<&String> = texts.iter().filter(|t| t.contains("pension pot")).collect();
    assert!(!pots.is_empty(), "the signposts say where a balance goes: {texts:?}");
    assert!(pots.iter().all(|t| t.contains("retirement account")), "none says only one country's word: {pots:?}");
    Ok(())
}

/// A link to the pension task while another Income task holds something typed keeps that task, puts the focus on its
/// heading and says why, at its top and in the live region, as a link to the income task does (#573).
#[test]
fn the_account_task_s_link_keeps_a_typed_income_task_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let reached = tab_to(&mut window, crate::income::TILE);
    assert!(focused_name(&window).starts_with(crate::income::TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    type_into(&mut window, "Name", "Typed here");
    shell.borrow_mut().model.apply(Intent::Show(View::Accounts));
    window.idle(4);
    open_account_task(&mut window);
    let link = "Add a pension income on Income";
    let reached = tab_to(&mut window, link);
    assert!(focused_name(&window).starts_with(link), "Tab reaches the link: {reached:?}");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert_eq!(shell.borrow().model.view(), View::Income, "the link opens Income");
    assert_eq!(field_value(&window, "Name"), "Typed here", "what was typed is kept");
    let heading = "Income: add or change an income";
    assert_eq!(focused_name(&window), heading, "the kept task's heading takes the focus");
    let kept = "Add or change an income is still open with what was typed";
    assert!(said.iter().any(|s| s.starts_with(kept)), "the live region says why: {said:?}");
    assert!(shown(&window).iter().any(|t| t.starts_with(kept)), "and the task's top: {:?}", shown(&window));
    Ok(())
}

/// Whichever Income task holds something typed, a link to the pension task keeps it and says why, naming it (#573).
#[test]
fn a_link_to_the_pension_task_keeps_whichever_task_holds_something_typed_and_names_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // The pension task itself.
    let mut model = model_of(&mut shell);
    choose(&mut model, &mut shell, SP);
    edit(&mut model, &mut shell, |d| d.name = "Typed here".to_owned())?;
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Open);
    assert_eq!(pack_draft(&model)?.name, "Typed here", "what was typed is kept");
    let kept = "Add or change a pension income is still open with what was typed";
    assert!(model.pension_task().and_then(|t| t.kept.as_deref()).is_some_and(|k| k.starts_with(kept)), "at its top");
    assert!(model.take_said().iter().any(|s| s.starts_with(kept)), "and in the live region");
    // The annuity task.
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    let mut draft = model.annuity_task().map(|t| t.draft.clone()).ok_or("the annuity task is open")?;
    draft.rate = Some(0.05);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    model.take_said();
    act(&mut model, &mut shell, PensionIntent::Open);
    assert!(model.pension_task().is_none(), "the pension task does not open over it");
    let kept = "Add or change an annuity purchase is still open with what was typed";
    assert!(model.annuity_task().and_then(|t| t.kept.as_deref()).is_some_and(|k| k.starts_with(kept)), "at its top");
    assert!(model.take_said().iter().any(|s| s.starts_with(kept)), "and in the live region");
    Ok(())
}
