//! The Income screen: its view model run headless over the England UK sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{
    Got, UK, add_form_takes_the_focus, focused_name, said_after, tab_to, uk_household, uk_shell, window,
};
use crate::overview::{disclosure, expanded, open_fold};
use crate::scenarios::rename;
use crate::uk::measured_window;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Event, Key, Modifiers, accesskit, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use craft::ui::testing::input::key_press;
use retirecraft_ops::{Session, call, edit, events, households, queries};
use retirecraft_store::Store;
use retirecraft_ui::screens::common::DatedRow;
use retirecraft_ui::screens::data::{
    Birth, Boundary, ConversionData, ConversionRuleData, EventEdge, FieldType, Growth, Kinds, StreamKind, TimelineItem,
    TimelineResult,
};
use retirecraft_ui::screens::income::{
    AnnuityDraft, AnnuityField, EntitlementDraft, EscalationKind, IncomeIntent, IncomeModel, Item, NewItem,
    PurchaseOutcome, StreamDraft, SurvivorShare, TaskField,
};
use retirecraft_ui::screens::income_view::IncomeScreen;
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::withdrawals::{WithdrawalsIntent, WithdrawalsModel};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

fn screen(shell: &mut ShellModel) -> IncomeModel {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// When the item `item` of row `label` starts and ends, if the timeline has it.
fn find_span(rows: &[DatedRow], label: &str, item: &str) -> Option<(f64, Option<f64>)> {
    let row = rows.iter().find(|r| r.label == label)?;
    row.items.iter().find(|i| i.label == item).map(|i| (i.start, i.end))
}

/// When the item `item` of row `label` starts and ends; the test fails, naming both, if the timeline lacks it.
#[track_caller]
fn span(rows: &[DatedRow], label: &str, item: &str) -> (f64, Option<f64>) {
    let found = find_span(rows, label, item);
    assert!(found.is_some(), "{label} has {item}: {rows:?}");
    found.unwrap_or_default()
}

/// The name of a stream that ends at its owner's retirement, and that owner.
fn pay_stream(model: &IncomeModel) -> Option<(String, String)> {
    model.streams().into_iter().find_map(|s| match &s.end {
        Boundary::AtRetirement(owner) => Some((s.name.clone(), owner.clone())),
        _ => None,
    })
}

#[test]
fn the_kinds_and_the_timeline_read_as_the_screens_typed_results() {
    let session = Session::without_store();
    session
        .hold(serde_json::from_value(uk_household().expect("the UK household")).expect("a household"))
        .expect("held");
    let kinds = call(&session, edit::LIST_KINDS, json!({ "household": UK })).and_then(read::<Kinds>);
    let kinds = kinds.expect("list_kinds reads as Kinds");
    assert!(kinds.entitlement_kinds.iter().all(|k| !k.label_key.is_empty() && !k.fields.fields.is_empty()));
    let timeline = call(&session, queries::LIST_TIMELINE, json!({ "household": UK, "scenario": "retire-at-60" }))
        .and_then(read::<TimelineResult>);
    let timeline = timeline.expect("list_timeline reads as TimelineResult");
    assert!(timeline.start < timeline.end && !timeline.entries.is_empty());
}

#[test]
fn the_timeline_has_a_row_for_each_person_entitlement_and_income_in_date_order() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = screen(&mut shell);
    let rows = model.timeline_rows();
    let people = model.people().len();
    let entitlements = model.entitlements().len();
    let streams = model.streams().len();
    assert!(people > 0 && entitlements > 0 && streams > 0);
    assert_eq!(rows.len(), people + entitlements + streams + model.annuities().len());
    for person in model.people() {
        let (retires, _) = span(&rows, &person.name, "Retires");
        let (dies, _) = span(&rows, &person.name, "Life expectancy reached");
        assert!(retires < dies, "{} retires before the life expectancy is reached", person.name);
    }
    // Pay ends at its owner's retirement, which the stream names.
    let (pay, owner) = pay_stream(&model).expect("pay that ends at retirement");
    let (start, end) = span(&rows, &pay, "Paid");
    let (retires, _) = span(&rows, &model.person_name(&owner), "Retires");
    assert!(end.is_some_and(|end| start < end && (end - retires).abs() < 1e-9), "{start} {end:?} {retires}");
    // Each entitlement pays from its start until its owner's life expectancy is reached, not before.
    for entitlement in model.entitlements() {
        let (start, end) = span(&rows, &entitlement.name, "Paid");
        let (dies, _) = span(&rows, &model.person_name(&entitlement.owner), "Life expectancy reached");
        assert!(end.is_some_and(|end| start < end && end > dies), "{}: {start} {end:?}", entitlement.name);
    }
}

#[test]
fn a_later_retirement_moves_the_end_of_pay_later() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let (pay, owner) = pay_stream(&model).expect("pay that ends at retirement");
    let (_, before) = span(&model.timeline_rows(), &pay, "Paid");
    let mut policy = model.person_policy(&owner).expect("a policy");
    policy.retirement = Month { year: policy.retirement.year + 3, month: policy.retirement.month };
    model.apply(&mut shell, IncomeIntent::SetPersonPolicy(owner.clone(), policy));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let (_, after) = span(&model.timeline_rows(), &pay, "Paid");
    assert!(after > before, "{before:?} then {after:?}");
    assert!(shell.unsaved());
}

/// The "Add or change an income" task's draft, while it is open.
fn task_draft(model: &IncomeModel) -> Option<StreamDraft> {
    model.income_task().map(|task| task.draft.clone())
}

#[test]
fn an_income_without_its_yearly_amount_is_not_added_and_the_task_says_and_announces_why() {
    // Moved from the hub's inline "Add an income" form to the task screen (#455).
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.streams().len();
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::OpenIncomeTask);
    let Some(mut draft) = task_draft(&model) else { panic!("the task opens") };
    draft.name = "Rent".to_owned();
    draft.amount = None;
    model.apply(&mut shell, IncomeIntent::EditIncome(draft.clone()));
    model.take_said();
    model.apply(&mut shell, IncomeIntent::ConfirmIncome);
    let problem = model.income_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((TaskField::Amount, _))), "the task says why, beside the amount: {problem:?}");
    let said = model.take_said();
    assert!(problem.is_some_and(|(_, p)| said.contains(&p)), "and announces it: {said:?}");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(task_draft(&model).is_some_and(|d| d.name == "Rent"), "the task stays open with what was typed");

    draft.amount = Some(9_000.0);
    model.apply(&mut shell, IncomeIntent::EditIncome(draft));
    model.apply(&mut shell, IncomeIntent::ConfirmIncome);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert!(model.streams().len() > before && model.streams().iter().any(|s| s.name == "Rent"));
    assert!(model.income_task().is_none(), "the task closes once the income is added");
}

#[test]
fn a_new_income_confirmed_in_the_task_is_added_through_ops_owned_as_chosen_and_on_the_timeline() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let owner = model.people().last().map(|p| p.id.clone()).expect("a person");
    model.apply(&mut shell, IncomeIntent::OpenIncomeTask);
    let Some(mut draft) = task_draft(&model) else { panic!("the task opens") };
    draft.name = "Rent".to_owned();
    draft.amount = Some(6_000.0);
    // The owner is a question in the task, not a choice made before it opens.
    draft.owner = Some(owner.clone());
    model.apply(&mut shell, IncomeIntent::EditIncome(draft));
    // Nothing reaches the household before the confirm.
    assert!(!shell.unsaved(), "the draft changes nothing");
    model.take_said();
    model.apply(&mut shell, IncomeIntent::ConfirmIncome);
    assert!(model.income_task().is_none(), "the task closes: {:?}", model.problem());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("Rent")), "and says what changed: {said:?}");
    // Through the command the CLI and MCP use: the household itself holds it.
    let got = call(shell.session(), households::GET_HOUSEHOLD, json!({ "household": UK })).expect("the household");
    let scenarios = got.pointer("/household/scenarios").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    let held: Vec<serde_json::Value> = scenarios
        .iter()
        .filter_map(|s| s["streams"].as_array())
        .flatten()
        .filter(|s| s["name"] == "Rent")
        .cloned()
        .collect();
    assert!(held.len() == 1 && held[0]["owner"] == owner.as_str(), "added once, owned as chosen: {held:?}");
    model.refresh(&mut shell);
    assert!(find_span(&model.timeline_rows(), "Rent", "Paid").is_some(), "the timeline shows it");
}

#[test]
fn changing_an_income_in_its_task_keeps_its_id_and_changes_nothing_until_confirmed() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let stream = model.streams().first().map(|s| (*s).clone()).expect("an income");
    let count = model.streams().len();
    model.apply(&mut shell, IncomeIntent::OpenIncomeTask);
    model.apply(&mut shell, IncomeIntent::ChooseIncome(Some(stream.id.clone())));
    let Some(mut draft) = task_draft(&model) else { panic!("the task opens") };
    assert_eq!(draft.amount, Some(stream.annual_amount), "choosing it fills the fields with its values");
    assert!(!model.income_task().is_some_and(|t| t.changed()), "and nothing is typed yet");
    draft.amount = Some(stream.annual_amount + 1_000.0);
    model.apply(&mut shell, IncomeIntent::EditIncome(draft));
    assert!(!shell.unsaved(), "the draft changes nothing");
    model.apply(&mut shell, IncomeIntent::ConfirmIncome);
    assert!(model.income_task().is_none(), "the task closes: {:?}", model.problem());
    model.refresh(&mut shell);
    let changed = model.streams().into_iter().find(|s| s.id == stream.id).cloned();
    assert!(changed.is_some_and(|s| s.annual_amount > stream.annual_amount), "the same income is changed");
    assert_eq!(model.streams().len(), count, "and none is added");
}

/// The entitlement form's draft, while it is open.
fn open_draft(model: &IncomeModel) -> Option<EntitlementDraft> {
    match model.new_item() {
        Some(NewItem::Entitlement(draft)) => Some(draft.clone()),
        _ => None,
    }
}

/// Opens the entitlement form on `kind`, as the screen starts a draft of that kind; `None` if the form doesn't open.
fn entitlement_draft(model: &mut IncomeModel, shell: &mut ShellModel, kind: &str) -> Option<EntitlementDraft> {
    model.apply(shell, IncomeIntent::OpenAddEntitlement);
    let mut draft = open_draft(model)?;
    draft.kind = kind.to_owned();
    model.apply(shell, IncomeIntent::EditNew(NewItem::Entitlement(draft)));
    open_draft(model)
}

/// A JSON object's fields.
fn object(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn uk_entitlements_added_with_their_decisions_give_every_scenario_those_decisions() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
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
    for (kind, name, facts, decisions) in &added {
        let mut draft = entitlement_draft(&mut model, &mut shell, kind).expect("the entitlement form opens");
        draft.name = (*name).to_owned();
        draft.pack.extend(object(facts.clone()));
        draft.policy.extend(object(decisions.clone()));
        model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Entitlement(draft)));
        model.apply(&mut shell, IncomeIntent::Add);
        assert!(model.problem().is_none(), "{name} is added: {:?}", model.problem());
        model.refresh(&mut shell);
        let shown = model.selected_entitlement().expect("the new entitlement is shown");
        assert_eq!(shown.name, *name);
        ids.push(shown.id.clone());
    }
    let scenarios = &model.reading().expect("read").household.scenarios;
    assert!(scenarios.len() > 1, "the sample has more than one scenario");
    for scenario in scenarios {
        for (id, (_, _, _, decisions)) in ids.iter().zip(&added) {
            let given = scenario.entitlements.get(id).map(|p| &p.pack);
            assert_eq!(given, Some(decisions), "{} holds the decisions about {id}", scenario.id);
        }
    }
}

#[test]
fn an_entitlement_whose_required_decision_is_unmade_is_held_and_the_screen_says_which() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.entitlements().len();
    let generation = shell.generation();
    let mut draft =
        entitlement_draft(&mut model, &mut shell, "uk.defined_benefit").expect("the entitlement form opens");
    assert!(draft.policy.get("lump_sum").is_none(), "no lump sum is chosen for the person");
    draft.name = "Scheme pension".to_owned();
    draft.pack.extend(object(json!({"annual_pension": 6000.0, "normal_pension_age": 65})));
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Entitlement(draft.clone())));
    model.take_said();
    model.apply(&mut shell, IncomeIntent::Add);
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.new_item().is_some(), "the form stays open");
    let problem = model.problem().unwrap_or_default().to_owned();
    assert!(problem.contains("Tax-free lump sum"), "the screen names the decision: {problem}");
    assert!(model.take_said().contains(&problem), "and announces it");

    // A choice that shows a required field of its own waits for that one too.
    draft.policy.insert("lump_sum".to_owned(), json!("chosen"));
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Entitlement(draft.clone())));
    model.apply(&mut shell, IncomeIntent::Add);
    assert_eq!(shell.generation(), generation, "still nothing was committed");
    assert!(
        model.problem().is_some_and(|p| p.contains("Lump sum") && !p.contains("Tax-free")),
        "{:?}",
        model.problem()
    );

    draft.policy.insert("lump_sum".to_owned(), json!("none"));
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Entitlement(draft)));
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert!(model.entitlements().len() > before);
}

#[test]
fn an_add_held_for_a_decision_is_announced_as_well_as_shown() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let generation = shell.borrow().model.generation();
    tab_to(&mut window, "Add an entitlement");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Name"), "the form opens on its name: {}", focused_name(&window));
    window.type_text("Extra scheme pension").key(Key::Enter, Modifiers::NONE).idle(2);
    // A defined benefit pension, whose lump sum is a decision the add needs (a State Pension needs none since #430).
    let reached = tab_to(&mut window, "Kind");
    assert!(focused_name(&window).starts_with("Kind"), "Tab reaches the kind: {reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let reached = tab_to(&mut window, "Add the entitlement");
    assert!(focused_name(&window).starts_with("Add the entitlement"), "Tab reaches Add: {reached:?}");
    // The decisions are on the form, each named by its label.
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
    assert!(window.by_label("Add the entitlement").is_some(), "the form stays open");
    assert!(said.iter().any(|s| s.contains("Tax-free lump sum")), "the problem is announced: {said:?}");
}

#[test]
fn removing_an_entitlement_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.entitlements().len();
    let added = model.entitlements().last().cloned().expect("an entitlement");
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Entitlement(added.id.clone())));
    assert!(model.removal().is_some_and(|r| r.name == added.name), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, IncomeIntent::CancelRemove);
    model.refresh(&mut shell);
    assert_eq!(model.entitlements().len(), before, "Keep it keeps it");
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Entitlement(added.id.clone())));
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.entitlements().len() < before && model.selected_entitlement().is_none(), "the confirm removes it");
    assert!(model.timeline_rows().iter().all(|r| r.label != added.name), "and it leaves the timeline");
}

/// The "Add or change an annuity purchase" task's draft, while it is open.
fn annuity_draft(model: &IncomeModel) -> Option<AnnuityDraft> {
    model.annuity_task().map(|task| task.draft.clone())
}

/// The problem the annuity task's last confirm was refused for, while it is open.
fn annuity_problem(model: &IncomeModel) -> Option<(AnnuityField, String)> {
    model.annuity_task().and_then(|task| task.problem.clone())
}

/// The place of the current plan's last annuity purchase: the one added last.
fn last_purchase(model: &IncomeModel) -> Option<usize> {
    model.annuities().len().checked_sub(1)
}

#[test]
fn an_annuity_purchase_is_on_the_timeline_and_a_fixed_rise_needs_its_rate() {
    // Moved from the hub's inline "Add an annuity purchase" form to the annuity task (#456).
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    let Some(mut draft) = annuity_draft(&model) else { panic!("the annuity task opens") };
    assert!(draft.from.is_some(), "a pension is offered");
    draft.amount = Some(0.5);
    draft.rate = Some(0.06);
    draft.escalation = EscalationKind::Fixed;
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft.clone()));
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    let problem = annuity_problem(&model);
    assert!(
        problem.is_some_and(|(f, _)| f == AnnuityField::Rise),
        "said beside the rise: {:?}",
        annuity_problem(&model)
    );
    assert_eq!(shell.generation(), generation, "no rise is made up");

    draft.escalation_rate = Some(0.03);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    assert!(model.annuity_task().is_none(), "the task closes: {:?} {:?}", model.problem(), annuity_problem(&model));
    model.refresh(&mut shell);
    let index = last_purchase(&model).expect("the purchase is added");
    let annuity = model.annuities()[index].clone();
    let rows = model.timeline_rows();
    let name = model.annuity_name(&annuity);
    let (bought, _) = span(&rows, &name, "Bought");
    let (paid, stops) = span(&rows, &name, "Income");
    assert!(bought < paid && stops.is_some_and(|s| s > paid), "income follows the purchase: {bought} {paid} {stops:?}");

    // Removed from its task, which closes, as there is nothing left in it to change.
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.apply(&mut shell, IncomeIntent::ChooseAnnuity(Some(index)));
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Annuity(index)));
    assert!(model.removal().is_some());
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.annuities().is_empty(), "the confirm removes it");
    assert!(model.annuity_task().is_none(), "and closes its task");
}

#[test]
fn in_the_what_if_mode_an_edit_is_held_and_one_the_copy_refuses_is_not() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&mut shell);
    let entitlement = model.entitlements().first().cloned().expect("an entitlement");
    // A kind the pack doesn't have: the copy refuses it, so it is not held.
    let mut wrong = entitlement.clone();
    wrong.kind = "no.such_kind".to_owned();
    model.take_said();
    shell.take_toasts();
    model.apply(&mut shell, IncomeIntent::UpdateEntitlement(wrong));
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once: {toasts:?}");
    assert!(model.problem().is_some() && model.take_said().is_empty(), "said why, and nothing announced as done");

    let mut renamed = entitlement.clone();
    renamed.name = "What-if pension".to_owned();
    model.apply(&mut shell, IncomeIntent::UpdateEntitlement(renamed));
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    model.refresh(&mut shell);
    assert!(model.entitlements().iter().any(|e| e.name == "What-if pension"), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&mut shell);
    assert!(!model.entitlements().iter().any(|e| e.name == "What-if pension") && !shell.unsaved());
}

/// Every control the window shows that a keyboard or a screen reader reaches by name: buttons, selects, number and
/// text fields and sliders, each with its name.
fn control_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    [AccessRole::Button, AccessRole::ComboBox, AccessRole::SpinButton, AccessRole::TextInput, AccessRole::Slider]
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .map(|k| tree.name_of(k).unwrap_or_default().to_owned())
        .collect()
}

/// The names that more than one control in `names` has, but for the one that is not this screen's own.
fn shared_names(mut names: Vec<String>) -> Vec<String> {
    // One name is exempt, and only this, because it is not this screen's own: "Pick a date" is the name craft's date
    // picker gives its calendar button whatever its field is; that is held for the project lead as a craft-libs finding,
    // not fixed here.
    names.retain(|n| n != "Pick a date");
    names.sort();
    let mut twice: Vec<String> =
        names.iter().zip(names.iter().skip(1)).filter(|(a, b)| a == b).map(|(a, _)| a.clone()).collect();
    twice.dedup();
    twice
}

#[test]
fn the_income_screen_names_its_controls_once_each_and_the_keyboard_reaches_them() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    assert_eq!(shell.borrow().model.household(), Some(UK));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    for label in [
        "Add an entitlement",
        "Add or change an income",
        "Add or change an annuity purchase",
        "Item shown",
        "Life expectancy",
    ] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is named by its label: {names:?}");
    }
    assert_eq!(shared_names(names), Vec::<String>::new(), "no two controls share a name");

    // The add form, opened by keyboard while an item is shown: the focus goes to its first field, the names stay
    // unique, and Cancel gives the focus back to the button that opened it. An income and an annuity purchase are added
    // in their tasks, which the tests of the task screens below cover (#455, #456).
    let (add, first) = ("Add an entitlement", "Name");
    let reached = tab_to(&mut window, add);
    assert!(focused_name(&window).starts_with(add), "Tab reaches {add}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with(first), "{add} puts the focus on {first}: {}", focused_name(&window));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open form too");
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two share a name with {add} open");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with(add), "the focus goes back to {add}: {}", focused_name(&window));
}

#[test]
fn the_add_form_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = IncomeScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    // The income task's heading takes the focus as its tile opens it, as an add form's first field did (#455).
    add_form_takes_the_focus(&mut window, TILE, HEADING);
    Ok(())
}

/// The "Add or change an income" tile's title, which its button is named by.
const TILE: &str = "Add or change an income";
/// The heading of the task the tile opens.
const HEADING: &str = "Income: add or change an income";

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Opens the income task by keyboard and chooses the income named `name` in its first question, by keyboard: Tab
/// arrives at the choice made, a new one, and the arrows move to the income.
fn choose_income(window: &mut Fixture, name: &str) {
    open_task(window);
    let reached = tab_to(window, "A new one");
    assert!(focused_name(window).starts_with("A new one"), "Tab reaches the choice: {reached:?}");
    for _ in 0..20 {
        if focused_name(window).starts_with(name) {
            break;
        }
        window.key(Key::ArrowUp, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(window).starts_with(name), "the arrows reach {name}: {}", focused_name(window));
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(window.by_label("Save the changes").is_some(), "choosing {name} offers to save its changes");
}

/// Whether the task screen is open: its confirm button for a new income is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label("Add the income").is_some()
}

#[test]
fn the_tile_opens_its_task_in_the_hub_s_place_with_the_focus_on_its_heading_and_cancel_gives_it_back() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    assert!(window.by_label("Add the income").is_none(), "the hub has no inline income form");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Add an entitlement").is_none(), "the task takes the hub's place");
    assert_eq!(shell.borrow().model.view(), View::Income, "in the same menu entry");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    let names = control_names(&window);
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two controls share a name");
    // Whose income it is, a choice made up front before, is a question in the task.
    assert!(names.iter().any(|n| n.starts_with("Belongs to")), "the owner is asked in the task: {names:?}");
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(
        focused_name(&window).starts_with("Back to Income"),
        "Tab goes on from the heading: {}",
        focused_name(&window)
    );
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
}

#[test]
fn leaving_the_task_after_typing_asks_first_and_with_nothing_typed_does_not() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    open_task(&mut window);
    let reached = tab_to(&mut window, "Name");
    assert!(focused_name(&window).starts_with("Name"), "Tab reaches Name: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("Rent").key(Key::Enter, Modifiers::NONE).idle(2);
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    if let Some(keep) = window.by_label("Keep editing") {
        window.click(&keep).idle(4);
    }
    assert!(window.by_label("Keep editing").is_none() && task_open(&window), "Keep editing keeps the task");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was added");

    // Opened again, nothing is typed: Escape closes it at once.
    open_task(&mut window);
    assert!(task_open(&window), "the task opens again, with nothing of the last draft");
    // The focus is on the heading, which is no control: Escape still closes the task.
    assert_eq!(focused_name(&window), HEADING);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));
}

#[test]
fn an_income_added_by_keyboard_in_its_task_returns_to_the_hub_with_the_focus_on_the_tile() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let before = screen(&mut shell.borrow_mut().model).streams().len();
    open_task(&mut window);
    tab_to(&mut window, "Name");
    window.key(Key::A, Modifiers::COMMAND).type_text("Rent").key(Key::Enter, Modifiers::NONE).idle(2);
    tab_to(&mut window, "Yearly amount");
    window.key(Key::A, Modifiers::COMMAND).type_text("9000").key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, "Add the income");
    assert!(focused_name(&window).starts_with("Add the income"), "Tab reaches the confirm: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    let model = screen(&mut shell.borrow_mut().model);
    assert!(model.streams().len() > before && model.streams().iter().any(|s| s.name == "Rent"), "it is added");
}

#[test]
fn choosing_an_income_in_the_task_offers_its_changes_and_its_removal() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let first = screen(&mut shell.borrow_mut().model).streams().first().map(|s| s.name.clone()).expect("an income");
    open_task(&mut window);
    let radio = window.by_label(&first);
    assert!(radio.is_some(), "each income is offered by its name");
    if let Some(radio) = radio {
        window.click(&radio).idle(4);
    }
    assert!(window.by_label("Save the changes").is_some(), "the confirm says what it does");
    assert_eq!(field_value(&window, "Name"), first, "the fields show the income chosen");
    assert!(window.by_label("Remove the income…").is_some(), "and an income chosen can be removed");
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
}

/// The value of the field named `label`, as a screen reader hears it.
fn field_value(window: &Fixture, label: &str) -> String {
    let tree = window.tree();
    window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default()
}

/// Types `text` into the task's Name field, by keyboard, and commits it.
fn type_name(window: &mut Fixture, text: &str) {
    let reached = tab_to(window, "Name");
    assert!(focused_name(window).starts_with("Name"), "Tab reaches Name: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = retirecraft_ui::screens::common::read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

#[test]
fn a_task_closes_when_its_plan_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let stream = screen(&mut shell.borrow_mut().model).streams().first().map(|s| (*s).clone()).ok_or("an income")?;
    choose_income(&mut window, &stream.name);
    type_name(&mut window, "Renamed pay");
    let other = other_scenario(&shell.borrow().model).ok_or("another scenario")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(window.by_label("Save the changes").is_none() && !task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
    // Plans copied from one another keep their incomes' ids: the name typed is in neither.
    let names: Vec<String> = screen(&mut shell.borrow_mut().model).streams().iter().map(|s| s.name.clone()).collect();
    assert!(!names.iter().any(|n| n == "Renamed pay"), "nothing was saved into {other}: {names:?}");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed at all");
    Ok(())
}

#[test]
fn choosing_another_income_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let names: Vec<String> = screen(&mut shell.borrow_mut().model).streams().iter().map(|s| s.name.clone()).collect();
    let (first, second) = (names.first().ok_or("an income")?.clone(), names.get(1).ok_or("a second")?.clone());
    choose_income(&mut window, &first);
    type_name(&mut window, "Renamed pay");
    let radio = window.by_label(&second).ok_or("the second income's choice")?;
    window.click(&radio).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    if let Some(keep) = window.by_label("Keep editing") {
        window.click(&keep).idle(4);
    }
    assert_eq!(field_value(&window, "Name"), "Renamed pay", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with(&first), "and the choice made: {}", focused_name(&window));
    let radio = window.by_label(&second).ok_or("the second income's choice")?;
    window.click(&radio).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    assert_eq!(field_value(&window, "Name"), second, "Discard moves to the income chosen");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn a_link_to_the_task_from_another_screen_keeps_one_with_something_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_task(&mut window);
    type_name(&mut window, "Rent");
    shell.borrow_mut().model.ask_form(AddForm::Income);
    window.idle(4);
    assert_eq!(field_value(&window, "Name"), "Rent", "what was typed is kept");
    assert_eq!(focused_name(&window), HEADING, "and the task's heading takes the focus");
    // With nothing typed, the link opens it afresh.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    shell.borrow_mut().model.ask_form(AddForm::Income);
    window.idle(4);
    assert!(task_open(&window) && field_value(&window, "Name").is_empty(), "a new task opens empty");
    Ok(())
}

#[test]
fn escape_in_a_field_of_the_task_is_cancel_and_on_an_open_list_only_closes_the_list() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Income)?;
    open_task(&mut window);
    let reached = tab_to(&mut window, "Taxed as");
    assert!(focused_name(&window).starts_with("Taxed as"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(3);
    let listed = window.tree().with_role(Role::Node(AccessRole::ListBoxOption)).len();
    assert!(listed > 0, "the list is open");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closed only the list");
    type_name(&mut window, "Rent");
    assert!(focused_name(&window).starts_with("Name"), "the focus is in the field: {}", focused_name(&window));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field asks, as Cancel does");
    Ok(())
}

/// The "Add or change an annuity purchase" tile's title, which its button is named by (#456).
const ANNUITY_TILE: &str = "Add or change an annuity purchase";
/// The heading of the task that tile opens.
const ANNUITY_HEADING: &str = "Income: add or change an annuity purchase";

/// Tabs to the annuity tile's button and presses Enter, opening its task.
fn open_annuity_task(window: &mut Fixture) {
    let reached = tab_to(window, ANNUITY_TILE);
    assert!(focused_name(window).starts_with(ANNUITY_TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the annuity task is open: its confirm button, for a new purchase or a chosen one, is on the screen.
fn annuity_task_open(window: &Fixture) -> bool {
    window.by_label("Add the annuity purchase").is_some() || window.by_label("Remove the annuity purchase…").is_some()
}

/// Types `text` into the field named `label`, by keyboard, and commits it.
fn type_into_field(window: &mut Fixture, label: &str, text: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// Adds `count` purchases to the window's plan through the annuity task's model, each from another pension, so each
/// is offered by a name of its own.
fn window_purchases(window: &mut Fixture, shell: &Rc<RefCell<Shell>>, count: usize) -> Got<IncomeModel> {
    let mut model = screen(&mut shell.borrow_mut().model);
    let pensions: Vec<_> = model.pension_accounts().into_iter().cloned().collect();
    for n in 0..count {
        let pension = pensions.get(n).cloned().ok_or("a pension for each purchase")?;
        add_purchase(&mut shell.borrow_mut().model, &mut model, |_, draft| {
            draft.owner = Some(pension.owner.clone());
            draft.from = Some(pension.id.clone());
        })?;
    }
    window.idle(4);
    Ok(model)
}

#[test]
fn the_annuity_tile_opens_its_task_with_the_owner_and_the_pot_asked_and_cancel_gives_its_focus_back() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    assert!(window.by_label("Annuity rate").is_none(), "the hub has no inline annuity form");
    open_annuity_task(&mut window);
    assert!(annuity_task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), ANNUITY_HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Add an entitlement").is_none(), "the task takes the hub's place");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    let names = control_names(&window);
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two controls share a name");
    // Every field of the old form and details is in the task, whose pot it is and the pot among them.
    for label in [
        "Belongs to",
        "Bought from",
        "Bought",
        "Uses",
        "Share of the pot",
        "Annuity rate",
        "Income rises",
        "Continues after the owner's death to",
        "Guaranteed period",
        "Advanced: tax-free share",
    ] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is asked in the task: {names:?}");
    }
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!annuity_task_open(&window) && window.by_label("Keep editing").is_none(), "nothing typed: it closes");
    assert!(
        focused_name(&window).starts_with(ANNUITY_TILE),
        "the focus goes back to its tile: {}",
        focused_name(&window)
    );
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
}

#[test]
fn an_annuity_purchase_added_by_keyboard_in_its_task_returns_to_the_hub_with_the_focus_on_its_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let before = screen(&mut shell.borrow_mut().model).annuities().len();
    open_annuity_task(&mut window);
    type_into_field(&mut window, "Share of the pot", "50");
    type_into_field(&mut window, "Annuity rate", "6");
    let reached = tab_to(&mut window, "Add the annuity purchase");
    assert!(focused_name(&window).starts_with("Add the annuity purchase"), "Tab reaches the confirm: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!annuity_task_open(&window), "the task closes");
    assert!(
        focused_name(&window).starts_with(ANNUITY_TILE),
        "the focus goes back to its tile: {}",
        focused_name(&window)
    );
    let model = screen(&mut shell.borrow_mut().model);
    let after = model.annuities().len();
    assert!(after > before, "it is added: {before} then {after}");
    // The hub shows the result: the tile counts it.
    let count = format!("{after} annuity purchase");
    assert!(shown_text(&window).iter().any(|t| t.starts_with(&count)), "the tile counts it: {:?}", shown_text(&window));
    Ok(())
}

#[test]
fn a_purchase_without_its_amount_or_rate_is_not_added_and_the_task_says_why_beside_each() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.take_said();
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    let problem = annuity_problem(&model);
    assert!(problem.as_ref().is_some_and(|(f, _)| *f == AnnuityField::Amount), "beside the amount: {problem:?}");
    let said = model.take_said();
    assert!(problem.is_some_and(|(_, why)| said.contains(&why)), "and announced: {said:?}");
    let mut draft = annuity_draft(&model).ok_or("the task stays open")?;
    draft.amount = Some(0.5);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    let problem = annuity_problem(&model);
    assert!(
        problem.is_some_and(|(f, _)| f == AnnuityField::Rate),
        "then beside the rate: {:?}",
        annuity_problem(&model)
    );
    assert_eq!(shell.generation(), generation, "nothing is made up or added");
    assert!(model.annuities().is_empty());
    Ok(())
}

#[test]
fn changing_an_annuity_purchase_in_its_task_keeps_its_place_and_leaves_the_others_as_they_were() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_purchase(&mut shell, &mut model, |_, _| {})?;
    add_purchase(&mut shell, &mut model, |_, draft| draft.amount = Some(0.25))?;
    let before = model.annuities().to_vec();
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.apply(&mut shell, IncomeIntent::ChooseAnnuity(Some(0)));
    let mut draft = annuity_draft(&model).ok_or("the purchase chosen")?;
    assert_eq!(draft.rate, before.first().map(|a| a.rate), "its fields hold its values");
    draft.rate = draft.rate.map(|rate| rate * 1.5);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    assert!(model.annuity_task().is_none(), "the task closes: {:?} {:?}", model.problem(), annuity_problem(&model));
    model.refresh(&mut shell);
    let after = model.annuities().to_vec();
    assert_eq!(after.len(), before.len(), "no purchase is added or lost: {after:?}");
    let rate = |list: &[retirecraft_ui::screens::data::AnnuityItem]| list.first().map(|a| a.rate).unwrap_or_default();
    assert!(rate(&after) > rate(&before), "the one chosen changed in its place: {after:?}");
    assert_eq!(after.get(1), before.get(1), "the other is as it was");
    Ok(())
}

#[test]
fn a_purchase_removed_elsewhere_while_its_task_is_open_is_not_overwritten() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_purchase(&mut shell, &mut model, |_, _| {})?;
    add_purchase(&mut shell, &mut model, |_, draft| draft.amount = Some(0.25))?;
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.apply(&mut shell, IncomeIntent::ChooseAnnuity(Some(0)));
    let mut draft = annuity_draft(&model).ok_or("the purchase chosen")?;
    draft.rate = draft.rate.map(|rate| rate * 1.5);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    // The first purchase is removed in the same plan, as another screen's model would: the second takes its place.
    let mut other = screen(&mut shell);
    other.apply(&mut shell, IncomeIntent::AskRemove(Item::Annuity(0)));
    other.apply(&mut shell, IncomeIntent::ConfirmRemove);
    other.refresh(&mut shell);
    let left = other.annuities().to_vec();
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    let refused = annuity_problem(&model);
    assert!(refused.is_some_and(|(f, _)| f == AnnuityField::Whole), "the task says why: {:?}", annuity_problem(&model));
    assert_eq!(shell.generation(), generation, "nothing was changed");
    model.refresh(&mut shell);
    assert_eq!(model.annuities(), left.as_slice(), "the purchase now in that place is not overwritten");
    Ok(())
}

#[test]
fn leaving_the_annuity_task_after_typing_asks_first_and_discard_changes_nothing() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    open_annuity_task(&mut window);
    type_into_field(&mut window, "Annuity rate", "6");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    assert!(!annuity_task_open(&window), "Discard closes the task");
    assert!(
        focused_name(&window).starts_with(ANNUITY_TILE),
        "the focus goes back to its tile: {}",
        focused_name(&window)
    );
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    // Opened again, nothing is typed: Escape closes it at once.
    open_annuity_task(&mut window);
    assert_eq!(field_value(&window, "Annuity rate"), "", "nothing of the last draft");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!annuity_task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it at once");
}

#[test]
fn a_purchase_removed_from_its_task_closes_it_and_gives_the_focus_to_its_tile() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = window_purchases(&mut window, &shell, 1)?;
    let name = model.annuities().first().map(|a| model.annuity_name(a)).ok_or("the purchase")?;
    open_annuity_task(&mut window);
    let radio = window.by_label(&name).ok_or("each purchase is offered by its pot")?;
    window.click(&radio).idle(4);
    assert!(window.by_label("Save the changes").is_some(), "the confirm says what it does");
    assert!(shown_text(&window).iter().any(|t| t == "In the projection"), "what it did is shown in its task");
    let remove = window.by_label("Remove the annuity purchase…").ok_or("Remove is offered for a purchase chosen")?;
    window.click(&remove).idle(4);
    let confirm = window.by_label("Remove").ok_or("the removal question asks first")?;
    window.click(&confirm).idle(6);
    assert!(screen(&mut shell.borrow_mut().model).annuities().is_empty(), "the confirm removes it");
    assert!(!annuity_task_open(&window), "and closes its task");
    assert!(focused_name(&window).starts_with(ANNUITY_TILE), "the focus goes to its tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn choosing_another_purchase_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = window_purchases(&mut window, &shell, 2)?;
    let names: Vec<String> = model.annuities().iter().map(|a| model.annuity_name(a)).collect();
    let (first, second) = (names.first().ok_or("a purchase")?, names.get(1).ok_or("a second")?);
    open_annuity_task(&mut window);
    let radio = window.by_label(first).ok_or("the first purchase's choice")?;
    window.click(&radio).idle(4);
    type_into_field(&mut window, "Annuity rate", "9");
    let typed = field_value(&window, "Annuity rate");
    let radio = window.by_label(second).ok_or("the second purchase's choice")?;
    window.click(&radio).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    if let Some(keep) = window.by_label("Keep editing") {
        window.click(&keep).idle(4);
    }
    assert_eq!(field_value(&window, "Annuity rate"), typed, "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with(first.as_str()), "and the choice made: {}", focused_name(&window));
    Ok(())
}

#[test]
fn the_annuity_task_closes_when_its_plan_changes_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_annuity_task(&mut window);
    type_into_field(&mut window, "Share of the pot", "50");
    type_into_field(&mut window, "Annuity rate", "6");
    let other = other_scenario(&shell.borrow().model).ok_or("another scenario")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!annuity_task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(ANNUITY_TILE), "its tile takes the focus: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was saved into either plan");
    Ok(())
}

#[test]
fn a_link_to_the_income_task_keeps_an_annuity_task_with_something_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    open_annuity_task(&mut window);
    type_into_field(&mut window, "Annuity rate", "6");
    let typed = field_value(&window, "Annuity rate");
    shell.borrow_mut().model.ask_form(AddForm::Income);
    window.idle(4);
    assert!(annuity_task_open(&window) && !task_open(&window), "the annuity task is kept");
    assert_eq!(field_value(&window, "Annuity rate"), typed, "with what was typed");
    assert_eq!(focused_name(&window), ANNUITY_HEADING, "and its heading takes the focus");
    Ok(())
}

#[test]
fn choosing_whose_pot_it_is_offers_their_pensions() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Income)?;
    let model = screen(&mut shell.borrow_mut().model);
    open_annuity_task(&mut window);
    let was = field_value(&window, "Bought from");
    let reached = tab_to(&mut window, "Belongs to");
    assert!(focused_name(&window).starts_with("Belongs to"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let now = field_value(&window, "Bought from");
    assert_ne!(now, was, "another owner's pot is chosen");
    let owner = model.pension_accounts().into_iter().find(|a| a.name == now).map(|a| a.owner.clone());
    let first_owner = model.pension_accounts().into_iter().find(|a| a.name == was).map(|a| a.owner.clone());
    assert!(owner.is_some() && owner != first_owner, "a pension of the owner chosen: {was} then {now}");
    Ok(())
}

#[test]
fn the_annuity_tile_needs_attention_once_the_projection_makes_no_purchase() -> Got<()> {
    let (_dir, mut shell, model) = with_a_purchase()?;
    shell.purchases().ok_or("a run for the scenario")?.wait();
    shell.poll();
    assert_eq!(model.annuity_attention(shell.purchases_run()), None, "a purchase made needs nothing");
    let (_dir, mut shell, model) = with_a_purchase_from(not_a_pension)?;
    assert_eq!(model.annuity_attention(shell.purchases_run()), None, "nothing is said before the run lands");
    shell.purchases().ok_or("a run for the scenario")?.wait();
    shell.poll();
    let attention = model.annuity_attention(shell.purchases_run());
    assert!(attention.is_some_and(|a| a.contains("not made")), "{:?}", model.annuity_attention(shell.purchases_run()));
    Ok(())
}

#[test]
fn a_warning_about_the_timeline_is_shown_on_the_income_screen() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let before = shown_text(&window);
    assert!(!before.iter().any(|t| t.contains("event_before_plan_start")), "no such warning to begin with");
    // An event dated before the plan starts: working out the dates warns of it.
    let event = json!({
        "id": "past", "name": "Past move", "category": "Work", "about": null,
        "start": { "Date": { "year": 2000, "month": 1 } }, "end": null, "effects": [], "note": "",
    });
    let added = shell
        .borrow_mut()
        .model
        .command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }));
    assert!(added.is_ok(), "{added:?}");
    window.idle(4);
    let texts = shown_text(&window);
    assert!(texts.iter().any(|t| t.contains("event_before_plan_start")), "the warning is shown: {texts:?}");
    assert!(texts.iter().any(|t| t.contains("about these dates")), "under a count: {texts:?}");
}

/// The fold under the timeline that holds its notes and warnings.
const ABOUT: &str = "About this chart";

#[test]
fn the_timeline_s_warnings_are_counted_outside_its_fold_and_said_only_once_it_is_open() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Income)?;
    // The England sample's investment account has no yields entered, which working out the dates warns of.
    let code = "uk.gia_yield_not_entered";
    let texts = shown_text(&window);
    let count = texts.iter().find(|t| t.contains("warning about these dates")).cloned().unwrap_or_default();
    assert!(count.starts_with('1') && count.contains(ABOUT), "a line outside the fold counts it: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains(code)), "the warning itself is folded away: {texts:?}");
    assert_eq!(expanded(&window, ABOUT), Some(false), "the fold starts closed");
    open_fold(&mut window, ABOUT);
    let texts = shown_text(&window);
    assert!(texts.iter().any(|t| t.contains(code)), "the open fold says the warning: {texts:?}");
    Ok(())
}

/// What the window shows in words: the text it paints and the names in its accessibility tree.
fn shown_text(window: &Fixture) -> Vec<String> {
    let painted = window.texts().iter().map(|t| t.text.clone());
    let tree = window.tree();
    let named: Vec<String> =
        tree.update().nodes.iter().filter_map(|(_, node)| node.label().map(str::to_owned)).collect();
    painted.chain(named).collect()
}

#[test]
fn an_income_that_ends_before_it_starts_draws_no_bar_and_the_screen_says_so() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let mut stream = model.streams().first().map(|s| (*s).clone()).expect("an income");
    stream.start = Boundary::PlanStart;
    stream.end = Boundary::Date(Month { year: 2001, month: 1 });
    model.take_said();
    model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
    let problem = model.problem().map(str::to_owned);
    assert!(problem.as_ref().is_some_and(|p| p.contains(&stream.name)), "said after the change: {problem:?}");
    let said = model.take_said();
    assert!(problem.is_some_and(|p| said.contains(&p)), "and announced: {said:?}");
    model.refresh(&mut shell);
    assert_eq!(find_span(&model.timeline_rows(), &stream.name, "Paid"), None, "no bar is drawn");
    let words = model.undated();
    assert!(words.iter().any(|w| w.contains(&stream.name) && w.contains("ends before it starts")), "{words:?}");
}

#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let reached = tab_to(&mut window, "Ellis State Pension");
    assert!(focused_name(&window).starts_with("Ellis State Pension"), "Tab reaches the entitlement: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let reached = tab_to(&mut window, "Remove the entitlement");
    assert!(focused_name(&window).starts_with("Remove the entitlement"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps it and closes the question");
    assert!(focused_name(&window).starts_with("Remove the entitlement"), "after Escape: {}", focused_name(&window));

    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let keep = window.by_label("Keep it");
    assert!(keep.is_some(), "the question is asked again");
    if let Some(keep) = keep {
        window.click(&keep).idle(4);
    }
    assert!(window.by_label("Keep it").is_none(), "Keep it closes the question");
    assert!(focused_name(&window).starts_with("Remove the entitlement"), "after Keep it: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was removed");
}

#[test]
fn an_emptied_life_expectancy_commits_nothing_and_says_why() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let generation = shell.borrow().model.generation();
    let reached = tab_to(&mut window, "Life expectancy");
    assert!(focused_name(&window).starts_with("Life expectancy"), "Tab reaches it: {reached:?}");
    window
        .key(Key::A, Modifiers::COMMAND)
        .key(Key::Backspace, Modifiers::NONE)
        .key(Key::Enter, Modifiers::NONE)
        .idle(4);
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    assert!(!shell.borrow().model.unsaved());
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("Life expectancy needs a value")), "the field says why: {texts:?}");
}

#[test]
fn a_person_s_pack_facts_are_a_form_built_from_the_pack_s_fields_and_a_typed_one_is_saved() {
    let (dir, mut window, shell) = window(View::Income).expect("the window opens");
    let kinds =
        call(shell.borrow().model.session(), edit::LIST_KINDS, json!({ "household": UK })).and_then(read::<Kinds>);
    let fields = kinds.expect("list_kinds reads as Kinds").person_fields.fields;
    assert!(!fields.is_empty(), "the UK pack keeps facts about a person");
    let (advanced, basic): (Vec<_>, Vec<_>) = fields.iter().partition(|f| f.advanced);
    assert!(!advanced.is_empty(), "the UK pack's person facts are advanced (#428)");
    let has_control = |window: &Fixture, label: &str| control_names(window).iter().any(|n| n.starts_with(label));
    // The first person is shown: a control for each basic field, named by its label, and the advanced ones folded away
    // under "Advanced", closed, for no person in the sample has a value for one.
    for field in &basic {
        assert!(has_control(&window, &field.label_key), "{} has a control", field.label_key);
    }
    assert_eq!(expanded(&window, "Advanced"), Some(false), "the fold starts closed");
    for field in &advanced {
        assert!(!has_control(&window, &field.label_key), "{} is folded away", field.label_key);
    }

    // The keyboard reaches the fold and opens it: each advanced field then has a control.
    let reached = tab_to(&mut window, "Advanced");
    assert!(focused_name(&window).starts_with("Advanced"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(expanded(&window, "Advanced"), Some(true), "Enter opens it");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "with the fold open");
    for field in &advanced {
        assert!(has_control(&window, &field.label_key), "{} has a control once open", field.label_key);
    }
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");

    // An amount typed into a money field is written to the person's pack under the field's name.
    let money = fields.iter().find(|f| matches!(f.ty, FieldType::Money { .. })).expect("a money field");
    let reached = tab_to(&mut window, &money.label_key);
    assert!(focused_name(&window).starts_with(&money.label_key), "Tab reaches it: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("1500").key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.unsaved(), "the change was made");
    let mut model = IncomeModel::default();
    model.refresh(&mut shell.borrow_mut().model);
    let person = model.people().first().expect("a person");
    let written = person.pack.get(money.name.as_str()).and_then(serde_json::Value::as_f64);
    assert_eq!(written, Some(1500.0), "{}", person.pack);

    // The user may close it again, value and all. When a value comes back to it, by Redo here, it opens on its own and
    // says so, so nothing set is hidden.
    let reached = tab_to(&mut window, "Advanced");
    assert!(focused_name(&window).starts_with("Advanced"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(expanded(&window, "Advanced"), Some(false), "the user closed it");
    shell.borrow_mut().model.apply(Intent::Undo);
    window.idle(4);
    let said = said_after(&mut window, 4, |_| shell.borrow_mut().model.apply(Intent::Redo));
    assert_eq!(expanded(&window, "Advanced"), Some(true), "a value back in it opens it");
    assert!(said.iter().any(|s| s.starts_with("Advanced")), "and it is announced: {said:?}");

    // Opened afresh over a person with a value in it, the fold starts open.
    shell.borrow_mut().model.apply(Intent::Save);
    assert!(!shell.borrow().model.unsaved(), "saved");
    let root = dir.path().to_path_buf();
    let mut reopened = ShellModel::new(move || Session::new(Store::new(root.clone())));
    reopened.apply(Intent::Open(Source::Stored(UK.to_owned())));
    reopened.apply(Intent::Show(View::Income));
    let again = Rc::new(RefCell::new(Shell::new(reopened)));
    let shown = again.clone();
    let mut fresh = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fresh.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    assert_eq!(expanded(&fresh, "Advanced"), Some(true), "a fold holding a value starts open");
}

/// A screen reader closes the fold in the same frame a value typed into it commits: the fold takes the value as its own
/// edit, not as one that came from outside it, so it stays closed and says nothing (#436 review).
#[test]
fn the_fold_closed_by_a_screen_reader_as_a_value_commits_stays_closed() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let reached = tab_to(&mut window, "Advanced");
    assert!(focused_name(&window).starts_with("Advanced"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(expanded(&window, "Advanced"), Some(true), "Enter opens it");
    let label = "Lump sum allowance used";
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches it: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("1500").idle(1);
    let header = disclosure(&window, "Advanced").expect("the fold's disclosure");
    let close = Event::AccessKitActionRequest(accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(header.node.raw()),
        data: None,
    });
    let said = said_after(&mut window, 6, |w| {
        w.frame(vec![key_press(Key::Enter, Modifiers::NONE), close]);
    });
    assert!(shell.borrow().model.unsaved(), "the value committed in that frame");
    assert_eq!(expanded(&window, "Advanced"), Some(false), "the fold stays closed");
    assert!(!said.iter().any(|s| s.starts_with("Advanced")), "and says nothing of opening: {said:?}");
}

/// The shell over the England sample with half of a pension's pot used to buy an annuity, added through the screen's
/// model, which then shows it.
fn with_a_purchase() -> Got<(tempfile::TempDir, ShellModel, IncomeModel)> {
    with_a_purchase_from(|_| None)
}

/// As [`with_a_purchase`], with the purchase made from the account `from` picks, if it picks one, in place of the
/// form's first pension.
fn with_a_purchase_from(
    from: impl Fn(&IncomeModel) -> Option<String>,
) -> Got<(tempfile::TempDir, ShellModel, IncomeModel)> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_purchase(&mut shell, &mut model, |model, draft| {
        if let Some(account) = from(model) {
            draft.from = Some(account);
        }
    })?;
    Ok((dir, shell, model))
}

/// Adds a purchase to the current plan through the annuity task, as a user confirms it: half of the first pension's pot
/// at 6%, level, once `edit` has changed the draft.
fn add_purchase(
    shell: &mut ShellModel,
    model: &mut IncomeModel,
    edit: impl FnOnce(&IncomeModel, &mut AnnuityDraft),
) -> Got<()> {
    model.apply(shell, IncomeIntent::OpenAnnuityTask);
    let mut draft = annuity_draft(model).ok_or("the annuity task opens")?;
    draft.amount = Some(0.5);
    draft.rate = Some(0.06);
    draft.escalation = EscalationKind::Level;
    edit(model, &mut draft);
    model.apply(shell, IncomeIntent::EditAnnuity(draft));
    model.apply(shell, IncomeIntent::ConfirmAnnuity);
    if let Some((_, why)) = annuity_problem(model) {
        return Err(why.into());
    }
    if let Some(problem) = model.problem() {
        return Err(problem.to_owned().into());
    }
    model.refresh(shell);
    Ok(())
}

#[test]
fn a_purchase_s_pot_before_and_after_and_the_income_it_buys_come_from_the_projection() -> Got<()> {
    let (_dir, mut shell, model) = with_a_purchase()?;
    let index = last_purchase(&model).ok_or("the purchase is added")?;
    assert_eq!(model.purchase_outcome(index, shell.purchases_run()), PurchaseOutcome::Waiting, "nothing ran yet");
    let run = shell.purchases().ok_or("a run for the scenario")?;
    run.wait();
    let landed = run.landed().cloned().ok_or("explain_purchases reads as PurchasesOut")?;
    assert!(!landed.real, "nominal");
    assert_eq!(landed.purchases.len(), model.annuities().len(), "one row per purchase: {landed:?}");
    let PurchaseOutcome::Made(row) = model.purchase_outcome(index, shell.purchases_run()) else {
        return Err(format!("{:?}", model.purchase_outcome(index, shell.purchases_run())).into());
    };
    assert_eq!(row.money, "nominal");
    assert!((row.pot_before - row.used - row.pot_after).abs() <= 0.02, "{row:?}");
    assert!(row.used > 0.0 && row.income_per_year > 0.0, "{row:?}");
    let lines = model.purchase_lines(&row);
    assert!(lines.iter().any(|l| l.contains("nominal")), "the money is named: {lines:?}");
    Ok(())
}

#[test]
fn the_income_screen_shows_what_the_purchase_did_once_the_run_lands() -> Got<()> {
    let (_dir, mut shell, mut model) = with_a_purchase()?;
    // What a purchase did is shown in its task, with the purchase chosen (#456).
    let index = last_purchase(&model).ok_or("the purchase is added")?;
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.apply(&mut shell, IncomeIntent::ChooseAnnuity(Some(index)));
    let mut screen = IncomeScreen::default();
    screen.model = model;
    let mut window = measured_window(shell, move |ui, shell| {
        shell.poll();
        screen.show(ui, shell);
    });
    let shown = |window: &Fixture| shown_text(window).iter().any(|t| t.starts_with("Pot before the purchase"));
    for _ in 0..500 {
        if shown(&window) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        window.idle(1);
    }
    let texts = shown_text(&window);
    for start in ["Pot before the purchase", "Used:", "Pot after the purchase", "Income it buys"] {
        assert!(texts.iter().any(|t| t.starts_with(start)), "{start} is shown: {texts:?}");
    }
    assert!(texts.iter().any(|t| t.contains("(nominal)")), "the money is named: {texts:?}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// A purchase made on Income that the pack refuses is named in the warnings once the purchases' run lands, though the
/// projection's own run, which only Overview starts, has not run since the edit (C8).
#[test]
fn a_refused_purchase_s_warning_is_stored_by_the_purchases_run_with_no_overview_run() -> Got<()> {
    let refused = "annuity_source_not_allowed";
    let (_dir, mut shell, model) = with_a_purchase_from(|model| {
        let pensions: Vec<&str> = model.pension_accounts().iter().map(|a| a.id.as_str()).collect();
        model.accounts().iter().find(|a| !pensions.contains(&a.id.as_str())).map(|a| a.id.clone())
    })?;
    let codes = |shell: &ShellModel| -> Vec<String> {
        let groups = shell.current_warnings().unwrap_or_default();
        groups.iter().flat_map(|(_, warnings)| warnings.iter().map(|w| w.code.clone())).collect()
    };
    assert!(!codes(&shell).iter().any(|c| c == refused), "not before the run: {:?}", codes(&shell));
    shell.purchases().ok_or("a run for the scenario")?.wait();
    shell.poll();
    let index = last_purchase(&model).ok_or("the purchase is added")?;
    assert_eq!(model.purchase_outcome(index, shell.purchases_run()), PurchaseOutcome::NotMade);
    assert!(codes(&shell).iter().any(|c| c == refused), "{:?}", codes(&shell));
    assert!(shell.warning_count().unwrap_or_default() > 0, "and the count has it");
    Ok(())
}

/// The "N new warnings" toasts and the announcements of the purchases run, made again after a poll as the window
/// makes it.
fn purchases_said(shell: &mut ShellModel) -> Got<(Vec<String>, Vec<String>)> {
    shell.poll();
    shell.take_toasts();
    shell.take_announcements();
    shell.purchases().ok_or("a run for the scenario")?.wait();
    shell.poll();
    let toasts = shell.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).map(|t| t.text).collect();
    Ok((toasts, shell.take_announcements()))
}

#[test]
fn an_edit_that_changes_no_warning_does_not_say_the_purchases_again() -> Got<()> {
    let (_dir, mut shell, _) = with_a_purchase_from(|model| {
        let pensions: Vec<&str> = model.pension_accounts().iter().map(|a| a.id.as_str()).collect();
        model.accounts().iter().find(|a| !pensions.contains(&a.id.as_str())).map(|a| a.id.clone())
    })?;
    let (toasts, _) = purchases_said(&mut shell)?;
    assert!(!toasts.is_empty(), "the refused purchase's warning is new");
    for name in ["Retire later", "Retire later still"] {
        rename(&mut shell, name)?;
        let (toasts, said) = purchases_said(&mut shell)?;
        assert!(toasts.is_empty(), "after renaming to {name}, nothing is toasted: {toasts:?}");
        assert!(said.iter().all(|s| !s.contains("new warning")), "nor announced as new: {said:?}");
    }
    Ok(())
}

/// Which account a purchase is made from so that the pack refuses it: one that is not a pension.
fn not_a_pension(model: &IncomeModel) -> Option<String> {
    let pensions: Vec<&str> = model.pension_accounts().iter().map(|a| a.id.as_str()).collect();
    model.accounts().iter().find(|a| !pensions.contains(&a.id.as_str())).map(|a| a.id.clone())
}

#[test]
fn a_warning_the_cash_flow_has_said_is_not_said_again_by_the_purchases() -> Got<()> {
    let (_dir, mut shell, _) = with_a_purchase_from(not_a_pension)?;
    shell.cash_flow().ok_or("a run for the scenario")?.wait();
    shell.poll();
    let toasted = shell.take_toasts().iter().any(|t| t.kind == ToastKind::Warnings);
    assert!(toasted, "the Cash flow run's warnings are new");
    let (toasts, said) = purchases_said(&mut shell)?;
    let found = shell.purchases_run().map(|r| r.warnings()).unwrap_or_default();
    assert!(found.iter().any(|w| w.code == "annuity_source_not_allowed"), "the purchases run has warnings: {found:?}");
    assert!(toasts.is_empty(), "each was said by the Cash flow run, so nothing is toasted: {toasts:?}");
    assert!(said.iter().all(|s| !s.contains("new warning")), "nor announced as new: {said:?}");
    Ok(())
}

#[test]
fn a_warning_said_in_every_period_is_kept_once_under_the_purchases() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // A conversion out of an ISA, which the pack does not allow: refused, with the same data, in each period it spans.
    let refused = ConversionData {
        from: "ellis-isa".to_owned(),
        to: "ellis-cash".to_owned(),
        rule: ConversionRuleData::Fixed { amount: 1000.0, growth: Growth::Inflation { floor: None, cap: None } },
        start: Boundary::PlanStart,
        end: Boundary::PlanEnd,
        pay_tax_from: None,
    };
    let mut withdrawals = WithdrawalsModel::default();
    withdrawals.refresh(&shell);
    withdrawals.apply(&mut shell, WithdrawalsIntent::SetConversions(vec![refused]));
    assert_eq!(withdrawals.problem(), None);
    let run = shell.purchases().ok_or("a run for the scenario")?;
    run.wait();
    let landed = run.landed().ok_or("the run lands")?;
    let periods = landed.warnings.iter().filter(|w| w.code == "conversion_not_allowed").count();
    assert!(periods > 1, "the refusal is said in more than one period: {periods}");
    let found = run.warnings();
    let kept = found.iter().filter(|w| w.code == "conversion_not_allowed").count();
    assert_eq!(kept, 1, "and kept once: {found:?}");
    let repeated: Vec<_> = found.iter().enumerate().filter(|(i, w)| found[..*i].contains(w)).collect();
    assert!(repeated.is_empty(), "no warning is kept twice: {repeated:?}");
    Ok(())
}

#[test]
fn a_decision_that_hides_a_field_drops_its_value_and_the_change_is_taken() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let sp = "ellis-sp";
    let policy = |shell: &mut ShellModel| screen(shell).entitlement_policy(sp);
    {
        let model = &mut shell.borrow_mut().model;
        let mut income = screen(model);
        let mut fixed = income.entitlement_policy(sp);
        fixed["uprating"] = json!("fixed");
        fixed["uprating_rate"] = json!(0.02);
        income.apply(model, IncomeIntent::SetEntitlementPolicy(sp.to_owned(), fixed));
        assert!(income.problem().is_none(), "{:?}", income.problem());
        assert!(policy(model).get("uprating_rate").is_some(), "the scenario holds a rate");
    }
    window.idle(2);
    let reached = tab_to(&mut window, "Ellis State Pension");
    assert!(focused_name(&window).starts_with("Ellis State Pension"), "Tab reaches it: {reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    let reached = tab_to(&mut window, "How it rises each year");
    assert!(focused_name(&window).starts_with("How it rises each year"), "Tab reaches the decision: {reached:?}");
    assert!(window.by_label("Yearly rate").is_some(), "the rate is shown while a fixed rise is chosen");
    let before = policy(&mut shell.borrow_mut().model);

    // Back to rising with prices: the rate is no longer shown, so the change must not send it.
    window.key(Key::ArrowUp, Modifiers::NONE).idle(4);
    let after = policy(&mut shell.borrow_mut().model);
    assert_ne!(after.get("uprating"), before.get("uprating"), "the change was taken: {after}");
    assert!(after.get("uprating_rate").is_none(), "the hidden rate was not sent: {after}");
    assert!(window.by_label("Yearly rate").is_none(), "and it is not shown");
}

#[test]
fn a_person_is_removed_after_a_preview_of_what_goes_with_them_and_one_can_then_be_added() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    assert!(!model.can_add_person(), "the couple has room for no one else");
    let gone = model.people().last().cloned().expect("a second person");
    // While they own accounts the operation refuses, and the screen says so rather than asking.
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Person(gone.id.clone())));
    assert!(model.removal().is_none() && model.problem().is_some(), "said why: {:?}", model.problem());
    remove_what_they_own(&mut shell, &gone.id).expect("their accounts and entitlements are removed");
    model.refresh(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Person(gone.id.clone())));
    let problem = model.problem().map(str::to_owned);
    let removal = model.removal().cloned().unwrap_or_else(|| panic!("the preview is shown: {problem:?}"));
    assert!(removal.name == gone.name && !removal.changes.is_empty(), "it says what goes with them: {removal:?}");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.people().iter().all(|p| p.id != gone.id), "the confirm removes them");
    assert!(model.accounts().iter().all(|a| a.owner != gone.id), "and what was theirs");

    // The household's only person stays: asking says why and previews nothing.
    let only = model.people().first().cloned().expect("one person left");
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Person(only.id.clone())));
    assert!(model.removal().is_none() && model.problem().is_some(), "{:?}", model.problem());

    // A new person needs a date of birth, a retirement month and a life expectancy: none is made up.
    assert!(model.can_add_person(), "there is room for one more");
    model.apply(&mut shell, IncomeIntent::OpenAddPerson);
    let Some(NewItem::Person(mut draft)) = model.new_item().cloned() else { panic!("the person form opens") };
    draft.name = "Robin".to_owned();
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Person(draft.clone())));
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_some() && shell.generation() == generation, "nothing is made up");
    draft.birth = Some(Birth { year: 1970, month: 3, day: 14 });
    draft.retirement = Some(Month { year: 2035, month: 3 });
    draft.life_expectancy = Some(90);
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Person(draft)));
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let added = model.selected_person().cloned().expect("the new person is shown");
    assert_eq!(added.name, "Robin");
    let scenarios = &model.reading().expect("read").household.scenarios;
    assert!(scenarios.iter().all(|s| s.people.contains_key(&added.id)), "every scenario gives them a retirement");
    assert!(
        model.timeline_rows().iter().any(|r| r.label == "Robin" && !r.items.is_empty()),
        "and they are on the timeline"
    );
}

#[test]
fn a_survivor_share_is_said_to_continue_only_for_an_income_paid_at_the_owner_s_death() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let (pay, owner) = pay_stream(&model).expect("pay that ends at retirement");
    // The other person outlives the owner.
    let other = model.people().iter().find(|p| p.id != owner).map(|p| p.id.clone()).expect("a partner");
    let mut policy = model.person_policy(&other).expect("the partner's policy");
    policy.life_expectancy_age = 110;
    model.apply(&mut shell, IncomeIntent::SetPersonPolicy(other.clone(), policy));
    let mut stream = model.streams().into_iter().find(|s| s.name == pay).cloned().expect("the pay");
    stream.survivor_percentage = Some(0.5);
    stream.kind = StreamKind::DefinedBenefit;
    model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let now = |model: &IncomeModel| model.streams().into_iter().find(|s| s.id == stream.id).cloned();
    let changed = now(&model).expect("the pay");
    assert!(changed.kind == StreamKind::DefinedBenefit && changed.survivor_percentage == Some(0.5), "{changed:?}");

    // Pay that ends at retirement is not being paid at the death, so its share is not said to continue.
    assert_eq!(model.survivor_share(&changed), SurvivorShare::NotInPayment(0.5));
    let words = model.survivor_words(&changed);
    assert!(!words.contains("continues to") && words.contains("nothing will"), "{words}");

    // Paid until the death, it continues to the partner who outlives the owner.
    stream.end = Boundary::AtDeath(owner.clone());
    model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
    model.refresh(&mut shell);
    let changed = now(&model).expect("the pay");
    assert_eq!(model.survivor_share(&changed), SurvivorShare::Continues { share: 0.5, to: other.clone() });
    let words = model.survivor_words(&changed);
    assert!(words.contains("continues to") && words.contains(&model.person_name(&other)), "{words}");
}

#[test]
fn a_share_is_said_to_continue_only_when_an_income_ending_months_from_an_event_is_paid_in_the_death_month() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let (pay, owner) = pay_stream(&model).expect("pay that ends at retirement");
    let other = model.people().iter().find(|p| p.id != owner).map(|p| p.id.clone()).expect("a partner");
    let mut policy = model.person_policy(&other).expect("the partner's policy");
    policy.life_expectancy_age = 110;
    model.apply(&mut shell, IncomeIntent::SetPersonPolicy(other.clone(), policy));
    let death = match model.timeline() {
        Some(Ok(timeline)) => timeline.entries.iter().find_map(|e| match &e.item {
            TimelineItem::Death(who) if *who == owner => Some(e.when),
            _ => None,
        }),
        _ => None,
    };
    let death = death.expect("the owner's death is on the timeline");
    // Events that start some months before the death, so that an end that many months after one falls in the death
    // month itself. The months are compared whole, as the projection compares them, whatever the count.
    let counts = 1..=36;
    for count in counts.clone() {
        let index = death.year * 12 + i32::try_from(death.month).expect("a month") - 1 - count;
        let start = json!({ "Date": { "year": index.div_euclid(12), "month": index.rem_euclid(12) + 1 } });
        let event = json!({
            "id": format!("before-{count}"), "name": format!("{count} months before"), "category": "Work",
            "about": null, "start": start, "end": null, "effects": [], "note": "",
        });
        let added = shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }));
        assert!(added.is_ok(), "{added:?}");
    }
    model.refresh(&mut shell);
    let mut stream = model.streams().into_iter().find(|s| s.name == pay).cloned().expect("the pay");
    stream.survivor_percentage = Some(0.5);
    for count in counts {
        let id = format!("before-{count}");
        // It ends in the death month, so it is not paid in it: nothing continues.
        stream.end = Boundary::Event { id: id.clone(), edge: EventEdge::Start, offset_months: count };
        model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
        assert!(model.problem().is_none(), "{:?}", model.problem());
        model.refresh(&mut shell);
        let changed = model.streams().into_iter().find(|s| s.id == stream.id).cloned().expect("the pay");
        assert_eq!(model.survivor_share(&changed), SurvivorShare::NotInPayment(0.5), "ending {count} months on");
        // A month later, it is paid in the death month and continues to the partner.
        stream.end = Boundary::Event { id, edge: EventEdge::Start, offset_months: count + 1 };
        model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
        model.refresh(&mut shell);
        let changed = model.streams().into_iter().find(|s| s.id == stream.id).cloned().expect("the pay");
        let continues = SurvivorShare::Continues { share: 0.5, to: other.clone() };
        assert_eq!(model.survivor_share(&changed), continues, "ending {} months on", count + 1);
    }
}

#[test]
fn a_share_is_not_said_to_continue_from_an_event_month_the_timeline_cuts_to_the_plan() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let (pay, owner) = pay_stream(&model).expect("pay that ends at retirement");
    let other = model.people().iter().find(|p| p.id != owner).map(|p| p.id.clone()).expect("a partner");
    let mut policy = model.person_policy(&other).expect("the partner's policy");
    policy.life_expectancy_age = 110;
    model.apply(&mut shell, IncomeIntent::SetPersonPolicy(other.clone(), policy));
    let (plan, death) = match model.timeline() {
        Some(Ok(timeline)) => (
            timeline.start,
            timeline.entries.iter().find_map(|e| match &e.item {
                TimelineItem::Death(who) if *who == owner => Some(e.when),
                _ => None,
            }),
        ),
        _ => panic!("the timeline is read"),
    };
    let death = death.expect("the owner's death is on the timeline");
    let index = |m: Month| m.year * 12 + i32::try_from(m.month).expect("a month") - 1;
    // One event starts years before the plan; the other ends long after it. The timeline cuts both to the plan, and
    // one that never ends and started before the plan it leaves out.
    let events = [
        json!({
            "id": "before", "name": "Started before", "category": "Work", "about": null,
            "start": { "Date": { "year": plan.year - 2, "month": 1 } }, "end": { "For": { "months": 120 } },
            "effects": [], "note": "",
        }),
        json!({
            "id": "after", "name": "Ends after", "category": "Work", "about": null,
            "start": { "Date": { "year": plan.year + 1, "month": 1 } }, "end": { "For": { "months": 1200 } },
            "effects": [], "note": "",
        }),
        json!({
            "id": "open", "name": "Never ends", "category": "Work", "about": null,
            "start": { "Date": { "year": plan.year - 2, "month": 1 } }, "end": null, "effects": [], "note": "",
        }),
    ];
    for event in events {
        let added = shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }));
        assert!(added.is_ok(), "{added:?}");
    }
    model.refresh(&mut shell);
    assert!(model.open_events().contains(&"open".to_owned()), "nothing is dated from the end of one that never ends");
    let mut stream = model.streams().into_iter().find(|s| s.name == pay).cloned().expect("the pay");
    stream.survivor_percentage = Some(0.5);
    let before = index(death) - (plan.year - 2) * 12;
    let after = index(death) - ((plan.year + 1) * 12 + 1200);
    for (id, edge, offset) in [("before", EventEdge::Start, before), ("after", EventEdge::End, after)] {
        // It ends in the death month, so it is not paid in it: nothing continues.
        stream.end = Boundary::Event { id: id.to_owned(), edge, offset_months: offset };
        model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
        assert!(model.problem().is_none(), "{:?}", model.problem());
        model.refresh(&mut shell);
        let changed = model.streams().into_iter().find(|s| s.id == stream.id).cloned().expect("the pay");
        assert_eq!(model.survivor_share(&changed), SurvivorShare::NotInPayment(0.5), "from the event {id}");
        // A month later, it is paid in the death month and continues to the partner.
        stream.end = Boundary::Event { id: id.to_owned(), edge, offset_months: offset + 1 };
        model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
        model.refresh(&mut shell);
        let changed = model.streams().into_iter().find(|s| s.id == stream.id).cloned().expect("the pay");
        let continues = SurvivorShare::Continues { share: 0.5, to: other.clone() };
        assert_eq!(model.survivor_share(&changed), continues, "from the event {id}");
    }
}

#[test]
fn an_annuity_s_survivor_waits_for_its_share_and_its_survivor_and_guarantee_are_kept() {
    // Moved from the hub's inline form and the purchase's details to the annuity task (#456).
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    let Some(mut draft) = annuity_draft(&model) else { panic!("the annuity task opens") };
    let from = draft.from.clone().expect("a pension is offered");
    let owner = model.accounts().iter().find(|a| a.id == from).map(|a| a.owner.clone()).expect("its owner");
    assert_eq!(draft.owner.as_ref(), Some(&owner), "the task asks whose pot it is, and starts at the pot's owner");
    let heir = model.people().iter().find(|p| p.id != owner).map(|p| p.id.clone()).expect("a partner");
    draft.amount = Some(0.5);
    draft.rate = Some(0.06);
    draft.survivor = Some(heir.clone());
    draft.guarantee_years = Some(5);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft.clone()));
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    let problem = annuity_problem(&model);
    assert!(
        problem.is_some_and(|(f, _)| f == AnnuityField::Share),
        "said beside the share: {:?}",
        annuity_problem(&model)
    );
    assert_eq!(shell.generation(), generation, "no share is made up");

    draft.survivor_share = Some(0.5);
    model.apply(&mut shell, IncomeIntent::EditAnnuity(draft));
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    assert!(model.annuity_task().is_none(), "the task closes: {:?} {:?}", model.problem(), annuity_problem(&model));
    model.refresh(&mut shell);
    let index = last_purchase(&model).expect("the purchase is added");
    let annuity = model.annuities()[index].clone();
    assert_eq!(annuity.survivor, Some((heir, 0.5)));
    assert_eq!(annuity.guarantee_years, Some(5));

    // Chosen in the task again, its fields hold its values; emptied there, they are saved as none.
    model.apply(&mut shell, IncomeIntent::OpenAnnuityTask);
    model.apply(&mut shell, IncomeIntent::ChooseAnnuity(Some(index)));
    let mut changed = annuity_draft(&model).expect("the purchase chosen");
    assert_eq!((changed.survivor_share, changed.guarantee_years), (Some(0.5), Some(5)), "{changed:?}");
    changed.survivor = None;
    changed.survivor_share = None;
    changed.guarantee_years = None;
    model.apply(&mut shell, IncomeIntent::EditAnnuity(changed));
    model.apply(&mut shell, IncomeIntent::ConfirmAnnuity);
    model.refresh(&mut shell);
    let kept = model.annuities().get(index).cloned().expect("the purchase");
    assert!(kept.survivor.is_none() && kept.guarantee_years.is_none(), "{kept:?}");
}

#[test]
fn a_start_anchored_to_a_milestone_or_an_event_is_placed_and_named() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let event = json!({
        "id": "move", "name": "Move abroad", "category": "Work", "about": null,
        "start": { "Date": { "year": 2030, "month": 1 } }, "end": null, "effects": [], "note": "",
    });
    let added = shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }));
    assert!(added.is_ok(), "{added:?}");
    let mut model = screen(&mut shell);
    let milestone = model.milestones().first().cloned().expect("the pack sets a milestone");
    let mut stream = model.streams().first().map(|s| (*s).clone()).expect("an income");
    let paid = |model: &IncomeModel, name: &str| {
        let rows = model.timeline_rows();
        rows.iter().find(|r| r.label == name).and_then(|r| r.items.first().cloned()).expect("a bar")
    };

    stream.start = Boundary::Milestone { who: milestone.who.clone(), code: milestone.code.clone() };
    stream.end = Boundary::PlanEnd;
    model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let bar = paid(&model, &stream.name);
    assert!(!bar.when.contains(&milestone.code), "the milestone is named, not coded: {}", bar.when);

    stream.start = Boundary::Event { id: "move".to_owned(), edge: EventEdge::Start, offset_months: 12 };
    model.apply(&mut shell, IncomeIntent::UpdateStream(stream.clone()));
    model.refresh(&mut shell);
    let bar = paid(&model, &stream.name);
    assert!(bar.when.contains("Move abroad"), "the event is named: {}", bar.when);
    assert!(bar.start > 2030.0, "a year after the event starts: {}", bar.start);
}

#[test]
fn a_start_is_set_by_keyboard_to_months_before_a_death() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    let stream = screen(&mut shell.borrow_mut().model).streams().first().map(|s| (*s).clone()).expect("an income");
    // Moved from the hub's income details to the task screen (#455).
    choose_income(&mut window, &stream.name);
    let reached = tab_to(&mut window, "Starts");
    assert!(focused_name(&window).starts_with("Starts"), "Tab reaches its start: {reached:?}");
    let months = "Starts: months before the death";
    for _ in 0..30 {
        if window.by_label(months).is_some() {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
    }
    assert!(window.by_label(months).is_some(), "months before a death are offered");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    let reached = tab_to(&mut window, months);
    assert!(focused_name(&window).starts_with(months), "Tab reaches it: {reached:?}");
    window.type_text("24").key(Key::Enter, Modifiers::NONE).idle(4);
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "Tab reaches the confirm: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let model = screen(&mut shell.borrow_mut().model);
    let start = model.streams().into_iter().find(|s| s.id == stream.id).map(|s| s.start.clone());
    assert!(matches!(start, Some(Boundary::BeforeDeath { months: 24, .. })), "{start:?}");
}

#[test]
fn a_person_is_added_by_keyboard_once_there_is_room() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let gone = model.people().last().map(|p| p.id.clone()).ok_or("a second person")?;
    remove_what_they_own(&mut shell, &gone)?;
    model.refresh(&mut shell);
    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Person(gone)));
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    let mut screen = IncomeScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, "Add a person", "Name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Add a person"), "the focus goes back: {}", focused_name(&window));

    // Adding the second person fills the household: "Add a person" is gone, and the focus goes to the person added.
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Name"), "the form opens again: {}", focused_name(&window));
    window.type_text("Robin").key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, "Date of birth");
    assert!(focused_name(&window).starts_with("Date of birth"), "Tab reaches the birth date: {reached:?}");
    window.type_text("1970-02-01").key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, "Retirement month");
    assert!(focused_name(&window).starts_with("Retirement month"), "Tab reaches the retirement: {reached:?}");
    window.type_text("2035-02").key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, "Life expectancy");
    assert!(focused_name(&window).starts_with("Life expectancy"), "Tab reaches the age: {reached:?}");
    window.type_text("90").key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, "Add the person");
    assert!(focused_name(&window).starts_with("Add the person"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(6);
    assert!(window.by_label("Add a person").is_none(), "the household is full");
    let focused = focused_name(&window);
    assert!(focused.starts_with("Robin"), "the focus is on the person added: {focused}");
    Ok(())
}

/// Removes the accounts and entitlements person `who` owns, which keep a person from being removed.
fn remove_what_they_own(shell: &mut ShellModel, who: &str) -> Got<()> {
    let model = screen(shell);
    let accounts = model.accounts().iter().filter(|a| a.owner == who).map(|a| (edit::REMOVE_ACCOUNT, a.id.clone()));
    let entitlements =
        model.entitlements().iter().filter(|e| e.owner == who).map(|e| (edit::REMOVE_ENTITLEMENT, e.id.clone()));
    for (op, id) in accounts.chain(entitlements).collect::<Vec<_>>() {
        shell.command(op, json!({ "household": UK, "id": id, "confirm": true }))?;
    }
    Ok(())
}

/// A shared event, as stored: a year from the start of 2030.
fn shared_event(id: &str, name: &str) -> serde_json::Value {
    json!({
        "id": id, "name": name, "category": "Work", "about": null,
        "start": { "Date": { "year": 2030, "month": 1 } }, "end": { "For": { "months": 12 } }, "effects": [], "note": "",
    })
}

/// The England sample, open, with two shared events, "Long trip" and "Move abroad", the scenario it opens on switching
/// the trip off. With `set`, its first income already starts with the trip, as a file can hold it: the core refuses to
/// set such a date, or to switch off an event a date is set to. The income's id is returned too.
fn with_a_switched_off_event(set: bool) -> Got<(tempfile::TempDir, ShellModel, String)> {
    let mut household = uk_household()?;
    let events = json!([shared_event("trip", "Long trip"), shared_event("move", "Move abroad")]);
    household.as_object_mut().ok_or("a household")?.insert("events".to_owned(), events);
    let scenario = household.pointer_mut("/scenarios/0").ok_or("a scenario")?;
    scenario["event_overrides"] = json!({ "trip": { "enabled": false } });
    let first = scenario["id"].as_str().ok_or("a scenario")?.to_owned();
    let stream = scenario.pointer_mut("/streams/0").ok_or("an income")?;
    let income = stream["id"].as_str().ok_or("an income")?.to_owned();
    if set {
        stream["start"] = json!({ "Event": { "id": "trip", "edge": "Start", "offset_months": 0 } });
        stream["end"] = json!("PlanEnd");
    }
    let dir = tempfile::tempdir()?;
    retirecraft_store::Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(retirecraft_store::Store::new(root.clone())));
    shell.apply(Intent::Open(retirecraft_ui::shell::Source::Stored(UK.to_owned())));
    if shell.scenario() != Some(first.as_str()) {
        return Err(format!("the household opens on {first}: {:?}", shell.scenario()).into());
    }
    Ok((dir, shell, income))
}

#[test]
fn only_events_on_in_the_scenario_are_offered_and_each_gives_a_projection_with_every_reference_found() -> Got<()> {
    let (_dir, mut shell, income) = with_a_switched_off_event(false)?;
    let mut model = screen(&mut shell);
    let offered: Vec<String> = model.events().iter().map(|(id, _)| id.clone()).collect();
    assert!(offered.contains(&"move".to_owned()), "an event on in the scenario is offered: {offered:?}");
    assert!(!offered.contains(&"trip".to_owned()), "one it switches off is not: {offered:?}");
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    for id in offered {
        let mut stream = model.streams().into_iter().find(|s| s.id == income).cloned().ok_or("the income")?;
        stream.start = Boundary::Event { id: id.clone(), edge: EventEdge::Start, offset_months: 0 };
        stream.end = Boundary::PlanEnd;
        model.apply(&mut shell, IncomeIntent::UpdateStream(stream));
        assert!(model.problem().is_none(), "starting with {id} is taken: {:?}", model.problem());
        let args = json!({ "household": UK, "scenario": scenario, "method": "deterministic" });
        let projected = call(shell.session(), retirecraft_ops::project::NAME, args)?;
        let warnings = projected["warnings"].as_array().ok_or("the projection's warnings")?;
        let unknown =
            |w: &&serde_json::Value| w["code"] == "unknown_reference" || w["data"]["code"] == "unknown_reference";
        let found: Vec<_> = warnings.iter().filter(unknown).collect();
        assert!(found.is_empty(), "starting with {id}, every reference is found: {found:?}");
    }
    Ok(())
}

#[test]
fn an_income_with_no_date_within_the_plan_is_counted_outside_the_closed_fold() -> Got<()> {
    let (_dir, shell, _income) = with_a_switched_off_event(true)?;
    let mut screen = IncomeScreen::default();
    let window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    assert_eq!(expanded(&window, ABOUT), Some(false), "the fold is closed");
    let texts = shown_text(&window);
    let count = texts.iter().find(|t| t.contains(ABOUT) && t.starts_with(|c: char| c.is_ascii_digit()));
    let count = count.cloned().unwrap_or_default();
    assert!(count.contains("1 item with no date within the plan"), "the line outside counts it: {texts:?}");
    Ok(())
}

#[test]
fn a_date_set_to_an_event_the_scenario_switches_off_is_named_and_said_but_not_offered() -> Got<()> {
    let (_dir, mut shell, income) = with_a_switched_off_event(true)?;
    let name = screen(&mut shell).streams().into_iter().find(|s| s.id == income).map(|s| s.name.clone());
    let name = name.ok_or("the income")?;
    let mut screen = IncomeScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    // What the projection says of it is shown with the timeline, on the hub, in the chart's notes (the lead, 2026-12-15).
    open_fold(&mut window, ABOUT);
    let texts = shown_text(&window);
    let said = |part: &str| texts.iter().any(|t| t.contains(part));
    assert!(said(&format!("{name}: no date within the plan")), "the income is said to have no date: {texts:?}");
    assert!(said("could not be worked out"), "and why: {texts:?}");
    // Moved from the hub's income details to the task screen (#455).
    choose_income(&mut window, &name);
    let reached = tab_to(&mut window, "Starts");
    assert!(focused_name(&window).starts_with("Starts"), "Tab reaches its start: {reached:?}");
    let tree = window.tree();
    let value = tree.value_of(tree.focused_key()).map(str::to_owned).unwrap_or_default();
    assert!(value.contains("Long trip"), "the date is shown in words, naming the event: {value:?}");

    // The open list draws only the rows in view: its keys step through them all, and Escape closes it unchanged.
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    window.key(Key::Home, Modifiers::NONE).idle(2);
    let mut options = std::collections::BTreeSet::new();
    for _ in 0..80 {
        let tree = window.tree();
        options.extend(
            tree.with_role(Role::Node(AccessRole::ListBoxOption))
                .into_iter()
                .map(|k| tree.name_of(k).unwrap_or_default().to_owned()),
        );
        if options.iter().any(|o| o.contains("The end of the plan")) {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    assert!(options.iter().any(|o| o.contains("Move abroad")), "an event on in the scenario is offered: {options:?}");
    let switched_off = |o: &&String| o.starts_with("Months from") && o.contains("Long trip");
    assert!(!options.iter().any(|o| switched_off(&o)), "the switched-off one is not: {options:?}");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(options.iter().any(|o| o.contains("The end of the plan")), "every row was reached: {options:?}");
    Ok(())
}

#[test]
fn a_detached_copy_of_a_shared_event_is_offered_once_under_its_own_name() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let added = shell.command(
        events::ADD_EVENT,
        json!({ "household": UK, "scope": "household", "event": shared_event("trip", "Long trip") }),
    );
    assert!(added.is_ok(), "{added:?}");
    // The copy takes the shared event's id, and the scenario switches the shared one off (§5.9).
    let detached =
        shell.command(events::DETACH_EVENT, json!({ "household": UK, "scenario": scenario, "event": "trip" }));
    assert!(detached.is_ok(), "{detached:?}");
    let mut copy = shared_event("trip", "Long trip, here");
    copy["start"] = json!({ "Date": { "year": 2031, "month": 1 } });
    let renamed = shell.command(
        events::UPDATE_EVENT,
        json!({ "household": UK, "scope": "scenario", "scenario": scenario, "event": copy }),
    );
    assert!(renamed.is_ok(), "{renamed:?}");
    let model = screen(&mut shell);
    let trips: Vec<&(String, String)> = model.events().iter().filter(|(id, _)| id == "trip").collect();
    assert_eq!(trips.len(), 1, "the id is offered once: {trips:?}");
    assert!(trips.iter().all(|(_, name)| name == "Long trip, here"), "as the copy the plan holds: {trips:?}");
    Ok(())
}

/// A form of two choices, each with a field it shows: an advanced growth choice set to "A fixed rate" with its yearly
/// rate, and a basic choice set to "Another" with its amount. Drawn over `buffers`, which the test may reach.
fn growth_form(buffers: Rc<RefCell<retirecraft_ui::screens::fields::Buffers>>) -> Fixture {
    use retirecraft_ui::screens::data::{ChoiceSpec, CmpOp, Condition, FieldSet, FieldSpec, FieldValue};
    use retirecraft_ui::screens::fields::pack_form;
    let field = |name: &str, label: &str, ty, advanced, shown_when| FieldSpec {
        name: name.to_owned(),
        label_key: label.to_owned(),
        ty,
        required: false,
        shown_when,
        help_key: None,
        unit_key: None,
        advanced,
    };
    let choice = |code: &str, label: &str| ChoiceSpec { code: code.to_owned(), label_key: label.to_owned() };
    let when = |field: &str, code: &str| {
        Some(Condition { field: field.to_owned(), op: CmpOp::Eq, value: FieldValue::Choice(code.to_owned()) })
    };
    let growth = FieldType::Choice(vec![choice("prices", "With inflation"), choice("fixed", "A fixed rate")]);
    let basis = FieldType::Choice(vec![choice("one", "One"), choice("other", "Another")]);
    let rate = FieldType::Rate { min: Some(0.0), max: Some(1.0) };
    let money = FieldType::Money { min: Some(0.0), max: None };
    let fields = FieldSet {
        fields: vec![
            field("basis", "Basis", basis, false, None),
            field("amount", "Other amount", money, false, when("basis", "other")),
            field("growth", "Growth", growth, true, None),
            field("rate", "Yearly rate", rate, false, when("growth", "fixed")),
        ],
    };
    let values = json!({ "basis": "other", "amount": 100.0, "growth": "fixed", "rate": 0.03 });
    let mut window = Fixture::new(move |ui| {
        pack_form(ui, "db", &fields, &values, &mut buffers.borrow_mut(), "GBP");
    });
    window.overrides(key_overrides()).window(vec2(800.0, 600.0)).idle(4);
    window
}

/// Closes the fold "Advanced" by keyboard, long enough for its closing animation to end.
fn close_the_fold(window: &mut Fixture) {
    assert_eq!(expanded(window, "Advanced"), Some(true), "the fold holds a value, so it starts open");
    let reached = tab_to(window, "Advanced");
    assert!(focused_name(window).starts_with("Advanced"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(30);
    assert_eq!(expanded(window, "Advanced"), Some(false), "Enter closes it");
}

/// A field that only an advanced field's answer shows is folded with that field (#430): the yearly rate of a UK growth
/// choice set to "A fixed rate" closes with the fold, rather than standing above it, apart from its choice. A field a
/// basic answer shows stays with the basic fields.
#[test]
fn a_field_shown_by_an_advanced_answer_is_folded_with_it() {
    let mut window = growth_form(Rc::default());
    let has = |window: &Fixture, label: &str| control_names(window).iter().any(|n| n.starts_with(label));
    assert!(has(&window, "Yearly rate"), "the rate is shown with its choice: {:?}", control_names(&window));
    close_the_fold(&mut window);
    assert!(!has(&window, "Yearly rate"), "the rate is folded away with its choice: {:?}", control_names(&window));
    assert!(has(&window, "Other amount"), "a basic answer's field is not: {:?}", control_names(&window));
}

/// A fold the user closed opens on its own, and says so, when one of its fields newly has a problem, though it already
/// held a value (#428, #430 review): the user picks "A fixed rate", closes the fold, and an add then finds the rate
/// wanting.
#[test]
fn a_closed_fold_opens_when_a_field_in_it_newly_has_a_problem() {
    let buffers = Rc::new(RefCell::new(retirecraft_ui::screens::fields::Buffers::default()));
    let mut window = growth_form(buffers.clone());
    close_the_fold(&mut window);
    take_output(window.ctx());
    buffers.borrow_mut().alert("db/rate", "Yearly rate needs a value.".to_owned());
    let mut said = Vec::new();
    for _ in 0..30 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert_eq!(expanded(&window, "Advanced"), Some(true), "the fold opens");
    assert!(said.iter().any(|s| s.starts_with("Advanced")), "and says so: {said:?}");
}
