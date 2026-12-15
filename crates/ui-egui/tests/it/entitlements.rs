//! The Entitlements section at the foot of Assets and debts (docs/07 §11.2, #458): its view model run headless over
//! the England UK sample (docs/07 §11.7 C11), and what a keyboard and a screen reader reach in it (C9, rule 21). These
//! tests moved here unchanged from the Income screen's, where the section was; only how they reach it changed.

use crate::accounts::{focused_name, tab_to, uk_shell, window};
use crate::income::{control_names, shared_names};
use craft::egui::{Key, Modifiers};
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::access::violations;
use retirecraft_ui::screens::entitlements::{EntitlementDraft, EntitlementsIntent, EntitlementsModel};
use retirecraft_ui::screens::income::IncomeModel;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use serde_json::json;

fn screen(shell: &mut ShellModel) -> EntitlementsModel {
    let mut model = EntitlementsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The Income screen's model, whose timeline shows each entitlement's income.
fn income(shell: &mut ShellModel) -> IncomeModel {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The entitlement form's draft, while it is open.
fn open_draft(model: &EntitlementsModel) -> Option<EntitlementDraft> {
    model.new_item().cloned()
}

/// Opens the entitlement form on `kind`, as the screen starts a draft of that kind; `None` if the form doesn't open.
fn entitlement_draft(model: &mut EntitlementsModel, shell: &mut ShellModel, kind: &str) -> Option<EntitlementDraft> {
    model.apply(shell, EntitlementsIntent::OpenAddEntitlement);
    let mut draft = open_draft(model)?;
    draft.kind = kind.to_owned();
    model.apply(shell, EntitlementsIntent::EditNew(draft));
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
        model.apply(&mut shell, EntitlementsIntent::EditNew(draft));
        model.apply(&mut shell, EntitlementsIntent::Add);
        assert!(model.problem().is_none(), "{name} is added: {:?}", model.problem());
        model.refresh(&shell);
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
    model.apply(&mut shell, EntitlementsIntent::EditNew(draft.clone()));
    model.take_said();
    model.apply(&mut shell, EntitlementsIntent::Add);
    assert_eq!(shell.generation(), generation, "nothing was committed");
    assert!(model.new_item().is_some(), "the form stays open");
    let problem = model.problem().unwrap_or_default().to_owned();
    assert!(problem.contains("Tax-free lump sum"), "the screen names the decision: {problem}");
    assert!(model.take_said().contains(&problem), "and announces it");

    // A choice that shows a required field of its own waits for that one too.
    draft.policy.insert("lump_sum".to_owned(), json!("chosen"));
    model.apply(&mut shell, EntitlementsIntent::EditNew(draft.clone()));
    model.apply(&mut shell, EntitlementsIntent::Add);
    assert_eq!(shell.generation(), generation, "still nothing was committed");
    assert!(
        model.problem().is_some_and(|p| p.contains("Lump sum") && !p.contains("Tax-free")),
        "{:?}",
        model.problem()
    );

    draft.policy.insert("lump_sum".to_owned(), json!("none"));
    model.apply(&mut shell, EntitlementsIntent::EditNew(draft));
    model.apply(&mut shell, EntitlementsIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&shell);
    assert!(model.entitlements().len() > before);
}

#[test]
fn an_add_held_for_a_decision_is_announced_as_well_as_shown() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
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
    model.apply(&mut shell, EntitlementsIntent::AskRemove(added.id.clone()));
    assert!(model.removal().is_some_and(|r| r.name == added.name), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, EntitlementsIntent::CancelRemove);
    model.refresh(&shell);
    assert_eq!(model.entitlements().len(), before, "Keep it keeps it");
    model.apply(&mut shell, EntitlementsIntent::AskRemove(added.id.clone()));
    model.apply(&mut shell, EntitlementsIntent::ConfirmRemove);
    model.refresh(&shell);
    assert!(model.entitlements().len() < before && model.selected_entitlement().is_none(), "the confirm removes it");
    assert!(income(&mut shell).timeline_rows().iter().all(|r| r.label != added.name), "and it leaves the timeline");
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
    model.apply(&mut shell, EntitlementsIntent::UpdateEntitlement(wrong));
    assert!(shell.what_if_edits().is_empty(), "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once: {toasts:?}");
    assert!(model.problem().is_some() && model.take_said().is_empty(), "said why, and nothing announced as done");

    let mut renamed = entitlement.clone();
    renamed.name = "What-if pension".to_owned();
    model.apply(&mut shell, EntitlementsIntent::UpdateEntitlement(renamed));
    assert_eq!(shell.what_if_edits().len(), 1, "the edit is held");
    assert!(!shell.unsaved());
    model.refresh(&shell);
    assert!(model.entitlements().iter().any(|e| e.name == "What-if pension"), "the screen shows the held edit");
    shell.apply(Intent::SetWhatIf(false));
    model.refresh(&shell);
    assert!(!model.entitlements().iter().any(|e| e.name == "What-if pension") && !shell.unsaved());
}

#[test]
fn the_removal_question_asks_again_after_it_was_answered_and_gives_the_focus_back() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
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
fn a_decision_that_hides_a_field_drops_its_value_and_the_change_is_taken() {
    let (_dir, mut window, shell) = window(View::Accounts).expect("the window opens");
    let sp = "ellis-sp";
    let policy = |shell: &mut ShellModel| screen(shell).entitlement_policy(sp);
    {
        let model = &mut shell.borrow_mut().model;
        let mut entitlements = screen(model);
        let mut fixed = entitlements.entitlement_policy(sp);
        fixed["uprating"] = json!("fixed");
        fixed["uprating_rate"] = json!(0.02);
        entitlements.apply(model, EntitlementsIntent::SetEntitlementPolicy(sp.to_owned(), fixed));
        assert!(entitlements.problem().is_none(), "{:?}", entitlements.problem());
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
fn the_entitlements_section_names_its_controls_and_its_form_opens_by_keyboard_with_no_name_shared() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let names = control_names(&window);
    assert!(names.iter().all(|n| !n.is_empty()), "every control has a name: {names:?}");
    let label = "Add an entitlement";
    assert!(names.iter().any(|n| n.starts_with(label)), "{label} is named by its label: {names:?}");
    // An entitlement shown takes the place of the account's details, so no two controls share a name.
    let reached = tab_to(&mut window, "Ellis State Pension");
    assert!(focused_name(&window).starts_with("Ellis State Pension"), "Tab reaches the entitlement: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");

    // The add form, opened by keyboard while an entitlement is shown: the focus goes to its first field, the names stay
    // unique, and Cancel gives the focus back to the button that opened it.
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
fn choosing_an_account_while_an_entitlement_is_shown_shows_the_account_in_its_place() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    let reached = tab_to(&mut window, "Ellis State Pension");
    assert!(focused_name(&window).starts_with("Ellis State Pension"), "Tab reaches the entitlement: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Remove the entitlement…").is_some(), "the entitlement is shown");
    assert!(window.by_label("Remove the account…").is_none(), "in place of the account's details");
    let reached = tab_to(&mut window, "Morgan SIPP");
    assert!(focused_name(&window).starts_with("Morgan SIPP"), "Tab reaches the account: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Remove the account…").is_some(), "the account's details are back");
    assert!(window.by_label("Remove the entitlement…").is_none(), "and the entitlement's are gone");
}

#[test]
fn no_account_can_be_added_while_the_entitlement_form_is_open() {
    let (_dir, mut window, _shell) = window(View::Accounts).expect("the window opens");
    assert!(window.by_label("Add an account").is_some(), "an account can be added to begin with");
    let reached = tab_to(&mut window, "Add an entitlement");
    assert!(focused_name(&window).starts_with("Add an entitlement"), "Tab reaches it: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the entitlement").is_some(), "the entitlement form is open");
    assert!(window.by_label("Add an account").is_none(), "and no account form is offered beside it");
}
