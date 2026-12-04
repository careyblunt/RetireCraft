//! The Income screen: its view model run headless over the England UK sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{UK, focused_name, tab_to, uk_household, uk_shell, window};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers};
use craft::ui::contract::Role;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, call, edit, queries};
use retirecraft_ui::screens::common::DatedRow;
use retirecraft_ui::screens::data::{Boundary, Kinds, TimelineResult};
use retirecraft_ui::screens::income::{EscalationKind, IncomeIntent, IncomeModel, Item, NewItem};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, ShellModel, View};
use serde_json::json;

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

#[test]
fn an_income_without_its_yearly_amount_is_not_added_and_the_screen_says_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    let before = model.streams().len();
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::OpenAddStream);
    let Some(NewItem::Stream(mut draft)) = model.new_item().cloned() else { panic!("the stream form opens") };
    draft.name = "Rent".to_owned();
    draft.amount = None;
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Stream(draft.clone())));
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_some(), "the screen says why");
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.new_item().is_some(), "the form stays open");

    draft.amount = Some(9_000.0);
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Stream(draft)));
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert!(model.streams().len() > before && model.selected_stream().is_some_and(|s| s.name == "Rent"));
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

#[test]
fn an_annuity_purchase_is_on_the_timeline_and_a_fixed_rise_needs_its_rate() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = screen(&mut shell);
    model.apply(&mut shell, IncomeIntent::OpenAddAnnuity);
    let Some(NewItem::Annuity(mut draft)) = model.new_item().cloned() else { panic!("the annuity form opens") };
    assert!(draft.from.is_some(), "a pension is offered");
    draft.amount = Some(0.5);
    draft.rate = Some(0.06);
    draft.escalation = EscalationKind::Fixed;
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Annuity(draft.clone())));
    let generation = shell.generation();
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_some() && shell.generation() == generation, "no rise is made up");

    draft.escalation_rate = Some(0.03);
    model.apply(&mut shell, IncomeIntent::EditNew(NewItem::Annuity(draft)));
    model.apply(&mut shell, IncomeIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let (index, annuity) = model.selected_annuity().map(|(i, a)| (i, a.clone())).expect("the purchase is shown");
    let rows = model.timeline_rows();
    let name = model.annuity_name(&annuity);
    let (bought, _) = span(&rows, &name, "Bought");
    let (paid, stops) = span(&rows, &name, "Income");
    assert!(bought < paid && stops.is_some_and(|s| s > paid), "income follows the purchase: {bought} {paid} {stops:?}");

    model.apply(&mut shell, IncomeIntent::AskRemove(Item::Annuity(index)));
    assert!(model.removal().is_some());
    model.apply(&mut shell, IncomeIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.annuities().is_empty(), "the confirm removes it");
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

#[test]
fn the_income_screen_names_its_controls_once_each_and_the_keyboard_reaches_them() {
    let (_dir, mut window, shell) = window(View::Income).expect("the window opens");
    assert_eq!(shell.borrow().model.household(), Some(UK));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let tree = window.tree();
    let mut names: Vec<String> = [AccessRole::Button, AccessRole::ComboBox]
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect();
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    for label in ["Add an entitlement", "Add an income", "Add an annuity purchase"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is named by its label: {names:?}");
    }
    // Two names are exempt, and only these, because neither is this screen's own. "Income" is the view's name, given
    // once by the shell's rail entry and once by its tab: exactly that pair. "Pick a date" is the name craft's date
    // picker gives its calendar button whatever its field is; that is held for the project lead as a craft-libs
    // finding, not fixed here.
    let views = names.iter().filter(|n| *n == "Income").count();
    assert_eq!(views, 2, "the view is named once by the rail and once by its tab, and no control here is: {names:?}");
    names.retain(|n| n != "Income" && n != "Pick a date");
    names.sort();
    let twice: Vec<&String> = names.windows(2).filter(|w| w[0] == w[1]).map(|w| &w[0]).collect();
    assert!(twice.is_empty(), "no two controls share a name: {twice:?}");
    let reached = tab_to(&mut window, "Add an income");
    assert!(focused_name(&window).starts_with("Add an income"), "Tab reaches Add an income: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Add the income").is_some(), "Enter opens the form");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open form too");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Add an income"), "the focus goes back: {}", focused_name(&window));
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
