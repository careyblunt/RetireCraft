//! The event editor's effects: added, changed, moved and removed through its view model over the England sample (docs/07
//! §5.9, §11.7 C5, C11), and what a keyboard and a screen reader reach in them (C9, rule 21).

use crate::accounts::{Got, UK, focused_name, tab_to, uk_shell};
use craft::egui::accesskit::{Live, Role as AccessRole};
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, call, edit, events, households};
use retirecraft_store::Store;
use retirecraft_ui::screens::data::{
    Boundary, EffectData, EventData, EventEdge, EventEndData, EventScope, FieldSet, Growth, Kinds, PropertyUse,
    SpendingClass, StreamDirection, Who,
};
use retirecraft_ui::screens::event_fields::{Anchors, EditorState, event_fields};
use retirecraft_ui::screens::events::{EffectDraft, EventKey, EventsIntent, EventsModel, LoanDraft, NewEffect};
use retirecraft_ui::screens::events_view::EventsScreen;
use retirecraft_ui::screens::home_debts::RepaymentKind;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The England sample's first person.
const ELLIS: &str = "ellis";

/// A shared event about Ellis from the plan's start, for two years, with spending of each amount in `amounts` a year.
fn event(id: &str, amounts: &[f64]) -> Value {
    let effects: Vec<Value> = amounts
        .iter()
        .map(|amount| {
            json!({ "Flow": {
                "direction": "Expense", "annual_amount": amount,
                "growth": { "Inflation": { "floor": null, "cap": null } },
                "class": "Essential", "character": "Earnings", "counterparty": null,
            } })
        })
        .collect();
    json!({
        "id": id, "name": "Course fees", "category": "Education", "about": { "Person": ELLIS }, "start": "PlanStart",
        "end": { "For": { "months": 24 } }, "effects": effects, "note": "",
    })
}

/// The England sample with the shared event `id` spending each of `amounts`, and the editor over it showing that event.
fn with_event(id: &str, amounts: &[f64]) -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
    let (dir, mut shell) = uk_shell()?;
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event(id, amounts) }))?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::Select(EventKey { scope: EventScope::Household, id: id.to_owned() }));
    if model.editable().is_none() {
        return Err("the event is shown".into());
    }
    Ok((dir, shell, model))
}

/// The yearly amounts of the shared event's effects as stored, in order.
fn amounts(model: &EventsModel) -> Vec<f64> {
    let effects = model.editable().map(|e| e.effects.clone()).unwrap_or_default();
    effects
        .iter()
        .filter_map(|e| match e {
            EffectData::Flow { annual_amount, .. } => Some(*annual_amount),
            EffectData::LumpSum { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

#[test]
fn an_effect_added_to_an_event_goes_after_its_others_and_one_missing_its_amount_is_not() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0]).expect("the event is shown");
    model.apply(&mut shell, EventsIntent::OpenAddEffect);
    let draft = model.new_effect().cloned().expect("the form opens with a draft");

    // No amount yet: nothing is sent, and the screen says why.
    let generation = shell.generation();
    model.apply(&mut shell, EventsIntent::AddEffect);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(model.problem().is_some() && model.new_effect().is_some(), "the form stays open and says why");

    let mut draft = draft.with_kind(NewEffect::PaymentOut);
    draft.amount = Some(1_200.0);
    model.apply(&mut shell, EventsIntent::EditEffect(Box::new(draft)));
    model.apply(&mut shell, EventsIntent::AddEffect);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert!(model.new_effect().is_none(), "the form closes");
    let effects = model.editable().map(|e| e.effects.clone()).unwrap_or_default();
    assert_eq!(effects.len(), 2, "the event has one more effect: {effects:?}");
    assert!(
        matches!(&effects[0], EffectData::Flow { annual_amount, .. } if *annual_amount == 5_000.0),
        "the first is as it was"
    );
    assert!(
        matches!(&effects[1], EffectData::LumpSum { amount, direction: StreamDirection::Expense, .. } if *amount == 1_200.0),
        "the new one is last"
    );
}

#[test]
fn removing_an_effect_asks_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0]).expect("the event is shown");
    let generation = shell.generation();
    model.apply(&mut shell, EventsIntent::AskRemoveEffect(0));
    let asked = model.effect_removal().cloned().expect("the question is asked");
    assert_eq!(asked.index, 0);
    assert!(!asked.changes.is_empty(), "it says a shared event changes in every scenario");
    assert_eq!(shell.generation(), generation, "asking changed nothing");
    model.apply(&mut shell, EventsIntent::CancelRemoveEffect);
    assert!(model.effect_removal().is_none());
    assert_eq!(shell.generation(), generation, "keeping it changed nothing");

    model.apply(&mut shell, EventsIntent::AskRemoveEffect(0));
    model.apply(&mut shell, EventsIntent::ConfirmRemoveEffect);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert_eq!(amounts(&model), vec![7_000.0], "only the effect asked about is gone");
}

#[test]
fn removing_an_effect_the_event_no_longer_has_where_it_was_asked_removes_nothing() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0]).expect("the event is shown");
    model.apply(&mut shell, EventsIntent::AskRemoveEffect(0));
    // The effects change order before the confirm: the one asked about is now second.
    model.apply(&mut shell, EventsIntent::MoveEffect { index: 0, earlier: false });
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::ConfirmRemoveEffect);
    model.refresh(&mut shell);
    assert_eq!(amounts(&model).len(), 2, "nothing was removed");
    assert!(model.problem().is_some(), "the screen says why");
}

#[test]
fn moving_an_effect_changes_the_order_the_event_holds_and_a_move_past_either_end_changes_nothing() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0]).expect("the event is shown");
    model.apply(&mut shell, EventsIntent::MoveEffect { index: 1, earlier: true });
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    assert_eq!(amounts(&model), vec![7_000.0, 5_000.0], "the second is now first");

    let generation = shell.generation();
    model.apply(&mut shell, EventsIntent::MoveEffect { index: 0, earlier: true });
    model.apply(&mut shell, EventsIntent::MoveEffect { index: 1, earlier: false });
    assert_eq!(shell.generation(), generation, "nothing was sent");
}

#[test]
fn a_new_events_yearly_amount_keeps_how_it_grows_whether_it_is_essential_and_its_counterparty() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenAdd(EventScope::Household));
    let draft = model.new_event().cloned().expect("a draft");
    let mut effect = EffectDraft::new(NewEffect::Spending);
    effect.amount = Some(3_000.0);
    effect.growth = Growth::Fixed(0.02);
    effect.class = SpendingClass::Discretionary;
    effect.counterparty = Some(Who::Person(ELLIS.to_owned()));
    let mut draft = draft.with_effect(effect);
    draft.name = "Help for Ellis".to_owned();
    draft.start = Boundary::PlanStart;
    draft.end = Some(EventEndData::For { months: 12 });
    model.apply(&mut shell, EventsIntent::EditNew(draft));
    model.apply(&mut shell, EventsIntent::Add);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let added: Option<EventData> = model.editable().cloned();
    let effect = added.and_then(|e| e.effects.first().cloned());
    assert!(
        matches!(
            &effect,
            Some(EffectData::Flow { growth: Growth::Fixed(rate), class: SpendingClass::Discretionary, counterparty: Some(Who::Person(who)), .. })
                if *rate > 0.0 && who == ELLIS
        ),
        "the event holds what the form set: {effect:?}"
    );
}

/// The shell over the England sample with a shared event of two effects, showing the event editor, in a window drawn
/// for a few frames.
fn window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_with(event("fees", &[9_000.0, 2_000.0]))
}

/// The shell over the England sample with the shared event `event` added, showing the event editor, in a window drawn
/// for a few frames.
fn window_with(event: Value) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    let added = json!({ "household": UK, "scope": "household", "event": event });
    model.command(events::ADD_EVENT, added)?;
    model.apply(Intent::Show(View::Events));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, fixture, shell))
}

/// The names of the window's buttons, toggles and fields that more than one control has.
fn duplicate_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let roles = [AccessRole::Button, AccessRole::TextInput, AccessRole::ComboBox, AccessRole::CheckBox];
    let mut seen = std::collections::BTreeSet::new();
    roles
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .filter(|n| !seen.insert(n.clone()))
        .collect()
}

#[test]
fn each_effects_fields_and_buttons_have_names_of_their_own_and_the_keyboard_adds_and_removes_one() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    for name in ["Effect 1: Rises", "Effect 2: Spending is", "Effect 2: Paid to or by", "Move effect 2 earlier"] {
        assert!(window.by_label(name).is_some(), "{name} is drawn");
    }

    let reached = tab_to(&mut window, "Add an effect");
    assert!(focused_name(&window).starts_with("Add an effect"), "Tab reaches Add an effect: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the effect").is_some(), "Enter opens the form");
    assert!(
        focused_name(&window).starts_with("New effect: What it does"),
        "the focus is on the form's first field: {}",
        focused_name(&window)
    );
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open form too");
    let reached = tab_to(&mut window, "Cancel the new effect");
    assert!(focused_name(&window).starts_with("Cancel the new effect"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the effect").is_none(), "Cancel closes the form");
    assert!(focused_name(&window).starts_with("Add an effect"), "the focus goes back: {}", focused_name(&window));

    let reached = tab_to(&mut window, "Remove effect 1");
    assert!(focused_name(&window).starts_with("Remove effect 1"), "Tab reaches Remove effect 1: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps the effect and closes the question");
    assert!(focused_name(&window).starts_with("Remove effect 1"), "after Escape: {}", focused_name(&window));
}

/// Adds the effect `draft` to the event shown, through its form; the problem it was refused with, if it was.
fn add_effect(model: &mut EventsModel, shell: &mut ShellModel, draft: EffectDraft) -> Result<(), String> {
    model.apply(shell, EventsIntent::OpenAddEffect);
    model.apply(shell, EventsIntent::EditEffect(Box::new(draft)));
    model.apply(shell, EventsIntent::AddEffect);
    match model.problem() {
        Some(problem) => Err(problem.to_owned()),
        None => {
            model.refresh(shell);
            Ok(())
        }
    }
}

#[test]
fn every_kind_of_effect_can_be_added_and_a_purchase_plans_a_new_property_and_loan_of_its_own() {
    let (_dir, mut shell, mut model) = with_event("move", &[]).expect("the event is shown");
    let mut scale = EffectDraft::new(NewEffect::ScaleStream);
    scale.stream = Some("ellis-pay".to_owned());
    scale.factor = Some(0.5);
    let mut pause = EffectDraft::new(NewEffect::ScaleContribution);
    pause.account = Some("ellis-dc".to_owned());
    pause.factor = Some(0.0);
    let mut sale = EffectDraft::new(NewEffect::SellProperty);
    sale.property = Some("home".to_owned());
    sale.share = Some(1.0);
    sale.costs = Some(8_000.0);
    sale.account = Some("ellis-cash".to_owned());
    let mut purchase = EffectDraft::new(NewEffect::BuyProperty);
    purchase.name = "Home".to_owned();
    purchase.usage = PropertyUse::MainHome;
    purchase.amount = Some(300_000.0);
    purchase.costs = Some(12_000.0);
    let mut loan = LoanDraft::new("Mortgage".to_owned());
    loan.amount = Some(100_000.0);
    loan.rate = Some(0.05);
    loan.repayment = RepaymentKind::Term;
    loan.ends = Some(Month { year: 2045, month: 1 });
    purchase.loan = Some(loan);
    for draft in [scale, pause, sale, purchase] {
        add_effect(&mut model, &mut shell, draft).expect("the effect is added");
    }
    let planned = model.editable().map(|e| e.effects.clone()).unwrap_or_default();
    let Some(EffectData::BuyProperty { property, loan: Some(loan), .. }) = planned.last().cloned() else {
        panic!("the purchase is last, with its loan: {planned:?}");
    };
    let mut overpay = EffectDraft::new(NewEffect::Overpay);
    overpay.liability = Some(loan.id.clone());
    overpay.clear_in_full = false;
    overpay.amount = Some(5_000.0);
    add_effect(&mut model, &mut shell, overpay).expect("an overpayment of the planned loan is added");

    let effects = model.editable().map(|e| e.effects.clone()).unwrap_or_default();
    let kinds: Vec<&str> = effects
        .iter()
        .map(|e| match e {
            EffectData::ScaleStream { .. } => "scale stream",
            EffectData::ScaleContribution { .. } => "scale contribution",
            EffectData::SellProperty { .. } => "sell",
            EffectData::BuyProperty { .. } => "buy",
            EffectData::Overpay { .. } => "overpay",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["scale stream", "scale contribution", "sell", "buy", "overpay"], "each in the order added");
    assert_ne!(
        property.id, "home",
        "the new property gets an id of its own, not that of the home it shares a name with"
    );
    let shares: f64 = property.owners.iter().map(|(_, share)| share).sum();
    assert!((shares - 1.0).abs() < 1e-9 && property.owners.len() > 1, "owned by everyone: {:?}", property.owners);
}

#[test]
fn a_scaling_without_its_stream_is_not_added_and_the_screen_says_why() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0]).expect("the event is shown");
    let generation = shell.generation();
    let mut scale = EffectDraft::new(NewEffect::ScaleStream);
    scale.factor = Some(0.5);
    let refused = add_effect(&mut model, &mut shell, scale);
    assert!(refused.is_err(), "it is refused");
    assert_eq!(shell.generation(), generation, "nothing was sent");
}

/// The shell over the England sample with a shared event that scales Ellis's pay and buys a property with a loan,
/// showing the event editor, in a window drawn for a few frames.
fn window_of_kinds() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    let mut event = event("move", &[]);
    let effects = json!([
        { "ScaleStream": { "stream": "ellis-pay", "factor": 0.5 } },
        { "BuyProperty": {
            "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [[ELLIS, 1.0]],
                "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
            "price": 200000.0, "costs": 5000.0, "from": null,
            "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 100000.0, "annual_rate": 0.05,
                "repayment": { "Term": { "ends": { "year": 2045, "month": 1 } } } },
        } },
    ]);
    if let Some(slot) = event.get_mut("effects") {
        *slot = effects;
    }
    model.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    model.apply(Intent::Show(View::Events));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, fixture, shell))
}

#[test]
fn the_other_kinds_fields_have_names_of_their_own_and_the_keyboard_reaches_the_loan() {
    let (_dir, mut window, _shell) = window_of_kinds().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    for name in ["Effect 1: Stream", "Effect 1: Multiplied by", "Effect 2: Price", "Effect 2: Loan name"] {
        assert!(window.by_label(name).is_some(), "{name} is drawn");
    }
    assert!(window.by_label("This effect can't be changed on this screen yet.").is_none());
    let reached = tab_to(&mut window, "Effect 2: Remove the loan");
    assert!(focused_name(&window).starts_with("Effect 2: Remove the loan"), "Tab reaches it: {reached:?}");
}

/// A purchase of `name` with a loan of `name` and " loan", as a new effect's draft.
fn purchase_of(name: &str) -> EffectDraft {
    let mut purchase = EffectDraft::new(NewEffect::BuyProperty);
    purchase.name = name.to_owned();
    purchase.amount = Some(200_000.0);
    purchase.costs = Some(5_000.0);
    let mut loan = LoanDraft::new(format!("{name} loan"));
    loan.amount = Some(100_000.0);
    loan.rate = Some(0.05);
    loan.ends = Some(Month { year: 2045, month: 1 });
    purchase.loan = Some(loan);
    purchase
}

#[test]
fn a_purchase_takes_no_id_another_scenarios_own_event_already_plans() {
    let (_dir, mut shell, mut model) = with_event("move", &[]).expect("the event is shown");
    let current = shell.scenario().map(str::to_owned).expect("a scenario");
    let other = shell.scenarios().iter().find(|s| s.id != current).map(|s| s.id.clone()).expect("a second scenario");
    // The other scenario's own event buys a "Flat", with a "Flat loan": ids `flat` and `flat-loan`.
    let mut own = event("their-move", &[]);
    let bought = json!([{ "BuyProperty": {
        "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [[ELLIS, 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 150000.0, "costs": 3000.0, "from": null,
        "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 50000.0, "annual_rate": 0.05,
            "repayment": { "Term": { "ends": { "year": 2040, "month": 1 } } } },
    } }]);
    if let Some(slot) = own.get_mut("effects") {
        *slot = bought;
    }
    let added = json!({ "household": UK, "scope": "scenario", "scenario": other, "event": own });
    shell.command(events::ADD_EVENT, added).expect("the other scenario's own event is added");
    model.refresh(&mut shell);

    // In the current scenario, the shared event buys a "Flat" too.
    add_effect(&mut model, &mut shell, purchase_of("Flat")).expect("the purchase is taken");
    let effects = model.editable().map(|e| e.effects.clone()).unwrap_or_default();
    let Some(EffectData::BuyProperty { property, loan: Some(loan), .. }) = effects.last() else {
        panic!("the purchase, with its loan: {effects:?}");
    };
    assert_ne!(property.id, "flat", "the property's id is not the other scenario's");
    assert_ne!(loan.id, "flat-loan", "nor the loan's");
}

#[test]
fn a_shared_event_offers_only_the_streams_every_scenario_that_has_it_holds() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0]).expect("the event is shown");
    model.refresh(&mut shell);
    let mut household = model.reading().map(|r| r.household.clone()).expect("the household is read");
    let anchors = Anchors::of(&model);
    let all = anchors.for_shared(&household, Some("fees")).streams;
    assert!(all.iter().any(|(id, _)| id == "ellis-pay"), "a stream every scenario has is offered: {all:?}");

    // One scenario drops Ellis's pay: the stream is no longer offered for the shared event.
    let last = household.scenarios.last_mut().expect("a second scenario");
    last.streams.retain(|s| s.id != "ellis-pay");
    let fewer = anchors.for_shared(&household, Some("fees")).streams;
    assert!(!fewer.iter().any(|(id, _)| id == "ellis-pay") && fewer.len() < all.len(), "{fewer:?}");

    // Unless that scenario switches the event off.
    if let Some(last) = household.scenarios.last_mut() {
        last.event_overrides.insert("fees".to_owned(), json!({ "enabled": false }));
    }
    let off = anchors.for_shared(&household, Some("fees")).streams;
    assert!(off.iter().any(|(id, _)| id == "ellis-pay"), "a scenario without the event doesn't count: {off:?}");
}

#[test]
fn two_purchases_pack_facts_have_names_of_their_own() -> Got<()> {
    // A US household, whose pack has property facts, read through the operations as the editor reads them.
    let dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(dir.path()));
    let us = json!({
        "id": "abroad", "name": "Ann's plan", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, us)?;
    let kinds: Kinds = read(call(&session, edit::LIST_KINDS, json!({ "household": "abroad" }))?)?;
    assert!(!kinds.property_fields.is_empty(), "the US pack has property facts");
    let anchors = Anchors {
        people: vec![("ann".to_owned(), "Ann".to_owned())],
        property_fields: FieldSet { fields: kinds.property_fields },
        ..Anchors::default()
    };
    let buy = |id: &str| {
        json!({ "BuyProperty": {
            "property": { "id": id, "name": id, "usage": "Other", "owners": [["ann", 1.0]],
                "growth": "None", "pack": {} },
            "price": 100000.0, "costs": 0.0, "from": null, "loan": null,
        } })
    };
    let mut planned = event("move", &[]);
    if let Some(slot) = planned.get_mut("effects") {
        *slot = json!([buy("flat"), buy("cabin")]);
    }
    let planned: EventData = serde_json::from_value(planned)?;
    let mut draft = EffectDraft::new(NewEffect::BuyProperty);
    draft.name = "Barn".to_owned();
    let mut state = EditorState::default();
    let mut window = Fixture::new(move |ui| {
        event_fields(ui, &planned, Some(&draft), "#move", &anchors, "USD", &mut state);
    });
    window.window(vec2(1280.0, 4000.0)).idle(3);
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// The shared event `id` as stored, read afresh.
fn stored(shell: &Rc<RefCell<Shell>>, id: &str) -> Option<EventData> {
    let mut model = EventsModel::default();
    let shell = &mut shell.borrow_mut().model;
    model.refresh(shell);
    model.apply(shell, EventsIntent::Select(EventKey { scope: EventScope::Household, id: id.to_owned() }));
    model.editable().cloned()
}

/// Opens the choice named `name` and picks its entry `entry`, with the pointer.
pub fn pick(window: &mut Fixture, name: &str, entry: &str) -> Got<()> {
    let choice = window.by_label(name).ok_or(format!("{name} is drawn"))?;
    window.click(&choice).idle(2);
    let item = window.by_label(entry).ok_or(format!("{name} offers {entry}"))?;
    window.click(&item).idle(4);
    Ok(())
}

#[test]
fn a_new_effect_form_opened_again_shows_its_draft_not_what_was_typed_before() {
    let (_dir, mut window, _shell) = window().expect("the window opens");
    tab_to(&mut window, "Add an effect");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let reached = tab_to(&mut window, "New effect: Amount each year");
    assert!(focused_name(&window).starts_with("New effect: Amount each year"), "Tab reaches the amount: {reached:?}");
    window.type_text("4321").key(Key::Tab, Modifiers::NONE).idle(2);
    tab_to(&mut window, "Cancel the new effect");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Add an effect"), "Cancel closes the form: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let Some(field) = window.by_label("New effect: Amount each year") else { panic!("the form opens again") };
    let value = window.tree().value_of(field.node).map(str::to_owned);
    assert!(!value.as_deref().is_some_and(|v| v.contains("4321")), "the field is empty again: {value:?}");
}

#[test]
fn a_fixed_rate_picked_but_not_typed_is_refused_not_added_rising_with_prices() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0]).expect("the event is shown");
    model.apply(&mut shell, EventsIntent::OpenAddEffect);
    let mut draft = model.new_effect().cloned().expect("the form opens with a draft").with_kind(NewEffect::Spending);
    draft.amount = Some(1_000.0);
    draft.rate_pending = true;
    model.apply(&mut shell, EventsIntent::EditEffect(Box::new(draft)));
    let generation = shell.generation();
    model.apply(&mut shell, EventsIntent::AddEffect);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(model.problem().is_some() && model.new_effect().is_some(), "the form stays open and says why");

    model.apply(&mut shell, EventsIntent::OpenAdd(EventScope::Household));
    let mut effect = EffectDraft::new(NewEffect::Spending);
    effect.amount = Some(1_000.0);
    effect.rate_pending = true;
    let mut draft = model.new_event().cloned().expect("a draft").with_effect(effect);
    draft.name = "Help".to_owned();
    draft.end = Some(EventEndData::For { months: 12 });
    model.apply(&mut shell, EventsIntent::EditNew(draft));
    model.apply(&mut shell, EventsIntent::Add);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(model.problem().is_some() && model.new_event().is_some(), "the form stays open and says why");
}

#[test]
fn a_purchase_with_a_fixed_rate_picked_but_not_typed_is_refused_not_added_rising_with_prices() {
    let (_dir, mut shell, mut model) = with_event("move", &[]).expect("the event is shown");
    let purchase = || {
        let mut purchase = EffectDraft::new(NewEffect::BuyProperty);
        purchase.name = "Flat".to_owned();
        purchase.amount = Some(200_000.0);
        purchase.costs = Some(5_000.0);
        purchase.rate_pending = true;
        purchase
    };
    let generation = shell.generation();
    let refused = add_effect(&mut model, &mut shell, purchase());
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(refused.is_err_and(|why| why.contains("yearly rate")), "the form says the rate is missing");

    model.apply(&mut shell, EventsIntent::OpenAdd(EventScope::Household));
    let mut draft = model.new_event().cloned().expect("a draft").with_effect(purchase());
    draft.name = "Move".to_owned();
    model.apply(&mut shell, EventsIntent::EditNew(draft));
    model.apply(&mut shell, EventsIntent::Add);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(
        model.problem().is_some_and(|why| why.contains("yearly rate")) && model.new_event().is_some(),
        "the form stays open and says why: {:?}",
        model.problem()
    );
}

/// Types `text` into the field named `name`, in place of what it holds, and leaves it with Tab.
fn type_into(window: &mut Fixture, name: &str, text: &str) -> Got<()> {
    let field = window.by_label(name).ok_or(format!("{name} is drawn"))?;
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Tab, Modifiers::NONE).idle(2);
    Ok(())
}

/// Opens the new-effect form on the event shown in `window`, tall enough that each choice's list opens inside it.
fn open_new_effect(window: &mut Fixture) -> Got<()> {
    window.window(vec2(1280.0, 2400.0)).idle(4);
    let add = window.by_label("Add an effect").ok_or("Add an effect is drawn")?;
    window.click(&add).idle(4);
    window.by_label("Add the effect").map(|_| ()).ok_or_else(|| "the form opens".into())
}

/// Presses "Add the effect": whether the shell's household changed, and whether the form says the rate is missing.
fn press_add_effect(window: &mut Fixture, shell: &Rc<RefCell<Shell>>) -> Got<(bool, bool)> {
    let generation = shell.borrow().model.generation();
    let add = window.by_label("Add the effect").ok_or("Add the effect is drawn")?;
    window.click(&add).idle(4);
    Ok((shell.borrow().model.generation() != generation, window.by_label("Type the yearly rate.").is_some()))
}

#[test]
fn a_fixed_rate_picked_in_the_form_but_not_typed_keeps_the_new_effect_from_being_added() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    open_new_effect(&mut window).expect("the form opens");
    type_into(&mut window, "New effect: Amount each year", "1000").expect("the amount is typed");
    pick(&mut window, "New effect: Rises", "By a fixed yearly rate").expect("the choice is picked");
    let (changed, says) = press_add_effect(&mut window, &shell).expect("Add is pressed");
    assert!(!changed, "nothing was added");
    assert!(says, "the form says the rate is missing");
}

#[test]
fn a_fixed_rate_picked_for_a_purchase_but_not_typed_keeps_it_from_being_added() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    open_new_effect(&mut window).expect("the form opens");
    pick(&mut window, "New effect: What it does", "Buys a property").expect("the kind is picked");
    type_into(&mut window, "New effect: Property name", "Flat").expect("the name is typed");
    type_into(&mut window, "New effect: Price", "200000").expect("the price is typed");
    type_into(&mut window, "New effect: Buying costs", "5000").expect("the costs are typed");
    pick(&mut window, "New effect: Rises", "By a fixed yearly rate").expect("the choice is picked");
    let (changed, says) = press_add_effect(&mut window, &shell).expect("Add is pressed");
    assert!(!changed, "nothing was added");
    assert!(says, "the form says the rate is missing");
}

#[test]
fn removing_an_effect_of_an_event_changed_since_the_question_removes_nothing() {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0]).expect("the event is shown");
    model.apply(&mut shell, EventsIntent::AskRemoveEffect(0));
    // Another effect changes before the confirm: the one asked about is as it was, the event is not.
    let mut changed = model.editable().cloned().expect("the event");
    if let Some(EffectData::Flow { annual_amount, .. }) = changed.effects.get_mut(1) {
        *annual_amount = 8_000.0;
    }
    model.apply(&mut shell, EventsIntent::Update(changed));
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::ConfirmRemoveEffect);
    model.refresh(&mut shell);
    assert_eq!(amounts(&model).len(), 2, "nothing was removed");
    assert!(model.problem().is_some(), "the screen says why");
}

#[test]
fn a_payment_out_switched_to_money_in_waits_for_an_account_it_can_go_to() {
    let lump = json!({ "LumpSum": {
        "direction": "Expense", "amount": 2_500.0, "real": true, "character": "Earnings", "account": null,
        "counterparty": null,
    } });
    let mut fees = event("gift", &[]);
    fees["end"] = Value::Null;
    fees["effects"] = json!([lump]);
    let (_dir, mut window, shell) = window_with(fees).expect("the window opens");
    // Tall enough that each choice's list opens inside the window.
    window.window(vec2(1280.0, 1600.0)).idle(4);
    let generation = shell.borrow().model.generation();
    pick(&mut window, "Money in or out", "One amount in at its start").expect("the choice is picked");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing is sent until an account is chosen");
    assert!(window.by_label("Goes to").is_some(), "the account money goes to is asked for");

    pick(&mut window, "Goes to", "Joint savings").expect("the choice is picked");
    let effect = stored(&shell, "gift").and_then(|e| e.effects.first().cloned());
    assert!(
        matches!(
            &effect,
            Some(EffectData::LumpSum { direction: StreamDirection::Income, account: Some(account), character, .. })
                if account == "ellis-cash" && character != "Earnings"
        ),
        "money in, to the account chosen, as a one-off amount in by default: {effect:?}"
    );
}

#[test]
fn the_new_event_form_beside_an_event_names_its_fields_apart() {
    let (_dir, mut window, _shell) = window_with(event("fees", &[9_000.0])).expect("the window opens");
    tab_to(&mut window, "Add a shared event");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the event").is_some(), "the form is open");
    assert!(window.by_label("Rises").is_some(), "the event's one effect is shown beside it");
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

/// An event as stored, by `id` and `name`, starting at `start`, for a year, with no effects.
fn plain_event(id: &str, name: &str, start: Value) -> Value {
    json!({
        "id": id, "name": name, "category": "Work", "about": null, "start": start,
        "end": { "For": { "months": 12 } }, "effects": [], "note": "",
    })
}

/// The start of the event `id`, as a stored point.
fn after_start_of(id: &str) -> Value {
    json!({ "Event": { "id": id, "edge": "Start", "offset_months": 0 } })
}

/// The England sample, open, with two shared events: "Long trip" from 2030, and "Move abroad" from the trip's start. The
/// scenario it opens on switches the trip off and has an event of its own, "Own plan", from the move's start, or, with
/// `stray`, from the trip's start, as a file can hold it: the core refuses to set such a date.
fn with_anchors(stray: bool) -> Got<(tempfile::TempDir, ShellModel)> {
    opened(anchored(stray)?)
}

/// The household of [`with_anchors`].
fn anchored(stray: bool) -> Got<Value> {
    let mut household = crate::accounts::uk_household()?;
    let shared = json!([
        plain_event("trip", "Long trip", json!({ "Date": { "year": 2030, "month": 1 } })),
        plain_event("move", "Move abroad", after_start_of("trip")),
    ]);
    household.as_object_mut().ok_or("a household")?.insert("events".to_owned(), shared);
    let scenario = household.pointer_mut("/scenarios/0").ok_or("a scenario")?;
    scenario["event_overrides"] = json!({ "trip": { "enabled": false } });
    let own_start = after_start_of(if stray { "trip" } else { "move" });
    scenario["events"] = json!([plain_event("own", "Own plan", own_start)]);
    Ok(household)
}

/// [`with_anchors`] with a third shared event, "Visit", from 2031, from whose start the scenario moves "Move abroad",
/// and the ends of "Move abroad" and "Own plan" each a year after its own start: the one way to date an event from
/// itself that is not a cycle. Every event is dated in the scenario.
fn with_own_ends() -> Got<(tempfile::TempDir, ShellModel)> {
    opened(own_ends()?)
}

/// The household of [`with_own_ends`].
fn own_ends() -> Got<Value> {
    let mut household = anchored(false)?;
    let visit = plain_event("visit", "Visit", json!({ "Date": { "year": 2031, "month": 1 } }));
    household.pointer_mut("/events").and_then(Value::as_array_mut).ok_or("the events")?.push(visit);
    let own_end = |id: &str| json!({ "Until": { "Event": { "id": id, "edge": "Start", "offset_months": 12 } } });
    *household.pointer_mut("/events/1/end").ok_or("the move")? = own_end("move");
    let overrides = household.pointer_mut("/scenarios/0/event_overrides").and_then(Value::as_object_mut);
    overrides.ok_or("the overrides")?.insert("move".to_owned(), json!({ "start": after_start_of("visit") }));
    *household.pointer_mut("/scenarios/0/events/0/end").ok_or("the own plan")? = own_end("own");
    Ok(household)
}

/// `household`, saved and opened on its first scenario.
fn opened(household: Value) -> Got<(tempfile::TempDir, ShellModel)> {
    let first = household.pointer("/scenarios/0/id").and_then(Value::as_str).ok_or("a scenario")?.to_owned();
    let dir = tempfile::tempdir()?;
    Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
    shell.apply(Intent::Open(retirecraft_ui::shell::Source::Stored(UK.to_owned())));
    if shell.scenario() != Some(first.as_str()) {
        return Err(format!("the household opens on {first}: {:?}", shell.scenario()).into());
    }
    Ok((dir, shell))
}

/// The ids among `events`.
fn ids(events: &[(String, String)]) -> Vec<String> {
    events.iter().map(|(id, _)| id.clone()).collect()
}

/// The start the event shown has: in this scenario, with `over`, else as it is stored.
fn start_shown(model: &EventsModel, over: bool) -> Option<Boundary> {
    if over {
        return model.selected_row().and_then(|r| r.over.as_ref()).and_then(|o| o.start.clone());
    }
    model.editable().map(|e| e.start.clone())
}

/// Sets the start of the event shown to the start of the event `id`, through the editor: in this scenario, with `over`,
/// else for the event itself. Whether the core took it.
fn start_after(model: &mut EventsModel, shell: &mut ShellModel, id: &str, over: bool) -> Got<bool> {
    let start = Boundary::Event { id: id.to_owned(), edge: EventEdge::Start, offset_months: 0 };
    if over {
        let mut changed = model.selected_row().and_then(|r| r.over.clone()).unwrap_or_default();
        changed.start = Some(start.clone());
        model.apply(shell, EventsIntent::SetOverride(changed));
    } else {
        let mut changed = model.editable().cloned().ok_or("the event is shown")?;
        changed.start = start.clone();
        model.apply(shell, EventsIntent::Update(changed));
    }
    model.refresh(shell);
    let taken = model.problem().is_none();
    if taken && start_shown(model, over) != Some(start) {
        return Err(format!("{id} was taken but not kept: {:?}", start_shown(model, over)).into());
    }
    Ok(taken)
}

#[test]
fn a_scenario_event_and_its_change_to_a_shared_one_follow_only_events_on_in_it_and_each_is_taken() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let offered = ids(&Anchors::of(&model).events);
    assert!(offered.contains(&"move".to_owned()) && offered.contains(&"own".to_owned()), "{offered:?}");
    let refused: Vec<String> = ids(&Anchors::of(&model).shared_events)
        .into_iter()
        .chain(["own".to_owned()])
        .filter(|id| !offered.contains(id))
        .collect();
    assert_eq!(refused, ["trip"], "the event the scenario switches off is not offered");
    for (key, over) in [
        (EventKey { scope: EventScope::Scenario, id: "own".to_owned() }, false),
        (EventKey { scope: EventScope::Household, id: "move".to_owned() }, true),
    ] {
        model.apply(&mut shell, EventsIntent::Select(key.clone()));
        for id in &offered {
            assert!(start_after(&mut model, &mut shell, id, over)?, "{key:?} from {id}: {:?}", model.problem());
        }
        for id in &refused {
            assert!(!start_after(&mut model, &mut shell, id, over)?, "{key:?} from {id} is refused by the core too");
        }
    }
    Ok(())
}

#[test]
fn a_shared_event_follows_only_shared_events_and_each_is_taken() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::Select(EventKey { scope: EventScope::Household, id: "move".to_owned() }));
    let household = model.reading().map(|r| r.household.clone()).ok_or("the household is read")?;
    let anchors = Anchors::of(&model);
    let offered = ids(&anchors.for_shared(&household, Some("move")).events);
    let fresh = ids(&anchors.for_shared(&household, None).events);
    assert_eq!(offered, fresh, "a new shared event is offered the same");
    assert!(offered.contains(&"trip".to_owned()), "a shared event another scenario has is offered: {offered:?}");
    assert!(!offered.contains(&"own".to_owned()), "the scenario's own is not: {offered:?}");
    for id in &offered {
        assert!(start_after(&mut model, &mut shell, id, false)?, "from {id}: {:?}", model.problem());
    }
    assert!(!start_after(&mut model, &mut shell, "own", false)?, "the core refuses the scenario's own event");
    Ok(())
}

/// The names of the entries the choice named `name` offers, as a keyboard reaches them: Tab to it, Enter opens it, its
/// keys step through every row, since the open list draws only those in view, and Escape closes it unchanged.
pub fn offered_by(window: &mut Fixture, name: &str) -> Got<Vec<String>> {
    let reached = tab_to(window, name);
    if focused_name(window) != name {
        return Err(format!("Tab reaches {name}: {reached:?}").into());
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    window.key(Key::Home, Modifiers::NONE).idle(2);
    let mut options: Vec<String> = Vec::new();
    for _ in 0..40 {
        let tree = window.tree();
        let before = options.len();
        for key in tree.with_role(Role::Node(AccessRole::ListBoxOption)) {
            let option = tree.name_of(key).unwrap_or_default().to_owned();
            if !options.contains(&option) {
                options.push(option);
            }
        }
        if options.len() == before && before > 0 {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    if options.is_empty() {
        return Err(format!("Enter opens {name}").into());
    }
    Ok(options)
}

/// The value the choice named `name` shows.
pub fn value_shown(window: &Fixture, name: &str) -> Got<String> {
    let choice = window.by_label(name).ok_or(format!("{name} is drawn"))?;
    Ok(window.tree().value_of(choice.node).unwrap_or_default().to_owned())
}

/// The event editor over `shell`, showing the event `id` as the scenario has it.
fn editor_on(mut shell: ShellModel, id: &str) -> Got<Fixture> {
    let mut screen = EventsScreen::default();
    if !screen.model.open(&mut shell, id) {
        return Err(format!("{id} opens").into());
    }
    Ok(crate::uk::measured_window(shell, move |ui, shell| screen.show(ui, shell)))
}

#[test]
fn the_editor_offers_a_shared_event_shared_events_and_its_change_here_the_events_on_here() -> Got<()> {
    // Its change here starts from "Visit", not from the trip, which a start already set would show (#357).
    let (_dir, shell) = with_own_ends()?;
    let mut window = editor_on(shell, "move")?;
    let shared = offered_by(&mut window, "Starts: event")?;
    assert!(shared.contains(&"Long trip".to_owned()), "a shared event is offered: {shared:?}");
    assert!(!shared.contains(&"Own plan".to_owned()), "the scenario's own is not: {shared:?}");
    let here = offered_by(&mut window, "Starts in this scenario: event")?;
    assert!(here.contains(&"Own plan".to_owned()), "in this scenario, its own event is offered: {here:?}");
    assert!(!here.contains(&"Long trip".to_owned()), "one it switches off is not: {here:?}");
    Ok(())
}

#[test]
fn a_start_set_to_an_event_switched_off_here_is_named_and_said_and_kept() -> Got<()> {
    let (_dir, shell) = with_anchors(true)?;
    let mut window = editor_on(shell, "own")?;
    assert_eq!(value_shown(&window, "Starts: event")?, "Long trip", "the event is named");
    let said =
        |window: &Fixture| window.texts().iter().any(|t| t.text.starts_with("Long trip is not among the events"));
    assert!(said(&window), "and a line says it can't be worked out from it");
    window.idle(4);
    assert_eq!(value_shown(&window, "Starts: event")?, "Long trip", "nothing rewrites it");
    Ok(())
}

/// A point of an event that can be dated from the event itself.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Point {
    /// Its start.
    Start,
    /// Its end.
    End,
    /// Its start in this scenario, for a shared event.
    StartHere,
    /// Its end in this scenario, for a shared event.
    EndHere,
}

/// The ways the editor in `window` offers to date the event it shows, named `name`, from itself, as a keyboard finds
/// them: for each of `points`, with the labels of its event and edge choices, the edges offered beside the event when
/// the event is among its choices.
fn offered_from_itself(window: &mut Fixture, name: &str, points: &[(Point, &str)]) -> Got<Vec<(Point, EventEdge)>> {
    let mut found = Vec::new();
    for (point, label) in points {
        if !offered_by(window, &format!("{label}: event"))?.contains(&name.to_owned()) {
            continue;
        }
        for edge in offered_by(window, &format!("{label}: from"))? {
            let edge = match edge.as_str() {
                "Its start" => EventEdge::Start,
                "Its end" => EventEdge::End,
                other => return Err(format!("an edge {other:?}").into()),
            };
            found.push((*point, edge));
        }
    }
    Ok(found)
}

/// Whether the projection of the current scenario finds a cycle among the events' dates.
fn a_cycle(shell: &ShellModel) -> Got<bool> {
    let scenario = shell.scenario().ok_or("a scenario")?;
    let args = json!({ "household": UK, "scenario": scenario, "method": "deterministic" });
    match call(shell.session(), retirecraft_ops::project::NAME, args) {
        Ok(projected) => {
            let warnings = projected.get("warnings").and_then(Value::as_array).ok_or("the projection's warnings")?;
            let cycle = |w: &Value, at| w.pointer(at).and_then(Value::as_str) == Some("event_cycle");
            Ok(warnings.iter().any(|w| cycle(w, "/code") || cycle(w, "/data/code")))
        }
        Err(error) if error.issues().iter().any(|i| i.code == "event_cycle") => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// Over [`with_own_ends`], dates `point` of the event `key` from `edge` of the event itself, through the editor's model,
/// and whether the projection then finds a cycle.
fn dated_from_itself(key: &EventKey, point: Point, edge: EventEdge) -> Got<bool> {
    let (_dir, mut shell) = with_own_ends()?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::Select(key.clone()));
    let at = |offset_months| Boundary::Event { id: key.id.clone(), edge, offset_months };
    let mut event = model.editable().cloned().ok_or("the event is shown")?;
    let mut over = model.selected_row().and_then(|r| r.over.clone()).unwrap_or_default();
    match point {
        Point::Start => event.start = at(0),
        Point::End => event.end = Some(EventEndData::Until(at(12))),
        Point::StartHere => over.start = Some(at(0)),
        Point::EndHere => over.end = Some(EventEndData::Until(at(12))),
    }
    let intent = match point {
        Point::Start | Point::End => EventsIntent::Update(event),
        Point::StartHere | Point::EndHere => EventsIntent::SetOverride(over),
    };
    model.apply(&mut shell, intent);
    if let Some(problem) = model.problem() {
        return Err(format!("{key:?} {point:?} from its {edge:?} is taken: {problem}").into());
    }
    a_cycle(&shell)
}

#[test]
fn every_way_the_editor_offers_to_date_an_event_from_itself_is_not_a_cycle() -> Got<()> {
    let own = EventKey { scope: EventScope::Scenario, id: "own".to_owned() };
    let shared = EventKey { scope: EventScope::Household, id: "move".to_owned() };
    assert!(!a_cycle(&with_own_ends()?.1)?, "the events are dated with no cycle");
    let start_from_itself = dated_from_itself(&own, Point::Start, EventEdge::Start)?;
    assert!(start_from_itself, "the core finds the cycle of a start from itself");
    let points = [(Point::Start, "Starts"), (Point::End, "Ends: point")];
    let here = [(Point::StartHere, "Starts in this scenario"), (Point::EndHere, "Ends in this scenario: point")];
    let both = [points, here].concat();
    for (key, name, points) in [(&own, "Own plan", &points[..]), (&shared, "Move abroad", &both[..])] {
        let (_dir, shell) = with_own_ends()?;
        let mut window = editor_on(shell, &key.id)?;
        let offered = offered_from_itself(&mut window, name, points)?;
        assert!(offered.contains(&(Point::End, EventEdge::Start)), "{name}'s end is offered its start: {offered:?}");
        for (point, edge) in offered {
            assert!(!dated_from_itself(key, point, edge)?, "{name}'s {point:?} from its {edge:?} is a cycle");
        }
    }
    Ok(())
}

#[test]
fn a_shared_event_dated_from_one_the_scenario_switches_off_says_so_and_one_moved_from_it_does_not() -> Got<()> {
    // Said politely, since it can appear away from the focus: after "Reset", or "Happens in this scenario" ticked.
    let said = |window: &Fixture| {
        let nodes = &window.tree().update().nodes;
        nodes.iter().any(|(_, node)| {
            node.label().is_some_and(|l| l.starts_with("Long trip is switched off in"))
                && node.live() == Some(Live::Polite)
        })
    };
    let (_dir, shell) = with_anchors(false)?;
    assert!(said(&editor_on(shell, "move")?), "the move starts from the trip, switched off here");
    let (_dir, shell) = with_own_ends()?;
    assert!(!said(&editor_on(shell, "move")?), "the scenario moves it to start from the visit");
    Ok(())
}

/// [`with_own_ends`], with the end of "Own plan" at `end`, a stored end, as a file can hold it.
fn with_own_end(end: Value) -> Got<(tempfile::TempDir, ShellModel)> {
    let mut household = own_ends()?;
    *household.pointer_mut("/scenarios/0/events/0/end").ok_or("the own plan")? = end;
    opened(household)
}

/// An end at `edge` of the event `id`, a year after it, as stored.
fn until_edge_of(id: &str, edge: &str) -> Value {
    json!({ "Until": { "Event": { "id": id, "edge": edge, "offset_months": 12 } } })
}

#[test]
fn an_end_moved_to_its_own_event_by_keyboard_follows_its_start_and_is_no_cycle() -> Got<()> {
    let (_dir, shell) = with_own_end(until_edge_of("move", "End"))?;
    let shell = Rc::new(RefCell::new(shell));
    let mut screen = EventsScreen::default();
    if !screen.model.open(&mut shell.borrow_mut(), "own") {
        return Err("the own plan opens".into());
    }
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| crate::uk::measured(ui, |ui| screen.show(ui, &mut shown.borrow_mut())));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let name = "Ends: point: event";
    let reached = tab_to(&mut window, name);
    if focused_name(&window) != name {
        return Err(format!("Tab reaches {name}: {reached:?}").into());
    }
    // Down from "Move abroad", past the other events, to the event itself, the last entry.
    for _ in 0..4 {
        if value_shown(&window, name)? == "Own plan" {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(4);
    }
    assert_eq!(value_shown(&window, name)?, "Own plan", "the end follows the event itself");
    let mut model = EventsModel::default();
    let mut shell = shell.borrow_mut();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::Select(EventKey { scope: EventScope::Scenario, id: "own".to_owned() }));
    let end = model.editable().and_then(|e| e.end.clone());
    let own_start = Boundary::Event { id: "own".to_owned(), edge: EventEdge::Start, offset_months: 12 };
    assert_eq!(end, Some(EventEndData::Until(own_start)), "it follows its own start, not its own end");
    assert!(!a_cycle(&shell)?, "and the core finds no cycle");
    Ok(())
}

#[test]
fn an_end_a_file_sets_to_its_own_end_is_named_and_said() -> Got<()> {
    let (_dir, shell) = with_own_end(until_edge_of("own", "End"))?;
    let window = editor_on(shell, "own")?;
    assert_eq!(value_shown(&window, "Ends: point: from")?, "Its end", "the edge held is named, not left empty");
    let said = window.texts().iter().any(|t| t.text == "An event can't end at its own end. Choose its start.");
    assert!(said, "and a line says why it can't be");
    Ok(())
}

/// [`with_own_ends`] with a fourth shared event, "Gap year", from 2032 with no end, which, with `ended_here`, the
/// scenario gives an end, and the start of "Own plan", and of "Move abroad" as stored, at `edge` of it, as a file can
/// hold it.
fn with_open_event(edge: &str, ended_here: bool) -> Got<(tempfile::TempDir, ShellModel)> {
    opened(open_event(edge, ended_here)?)
}

/// The household of [`with_open_event`].
fn open_event(edge: &str, ended_here: bool) -> Got<Value> {
    let mut household = own_ends()?;
    if ended_here {
        let overrides = household.pointer_mut("/scenarios/0/event_overrides").and_then(Value::as_object_mut);
        overrides.ok_or("the overrides")?.insert("gap".to_owned(), json!({ "end": { "For": { "months": 12 } } }));
    }
    let mut gap = plain_event("gap", "Gap year", json!({ "Date": { "year": 2032, "month": 1 } }));
    *gap.pointer_mut("/end").ok_or("the gap year's end")? = Value::Null;
    household.pointer_mut("/events").and_then(Value::as_array_mut).ok_or("the events")?.push(gap);
    let from_gap = json!({ "Event": { "id": "gap", "edge": edge, "offset_months": 0 } });
    *household.pointer_mut("/events/1/start").ok_or("the move")? = from_gap.clone();
    *household.pointer_mut("/scenarios/0/events/0/start").ok_or("the own plan")? = from_gap;
    Ok(household)
}

/// Whether the current scenario projects; not when the core finds a date from the end of an event with no end.
fn projects(shell: &ShellModel) -> Got<bool> {
    let scenario = shell.scenario().ok_or("a scenario")?;
    let args = json!({ "household": UK, "scenario": scenario, "method": "deterministic" });
    match call(shell.session(), retirecraft_ops::project::NAME, args) {
        Ok(_) => Ok(true),
        Err(error) if error.issues().iter().any(|i| i.code == "event_has_no_end") => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[test]
fn nothing_is_offered_the_end_of_an_event_with_no_end_and_what_is_offered_is_taken() -> Got<()> {
    // A scenario's own event follows the events on in it; a shared event, the shared events as stored. The core takes
    // the edit of a date from such an end, but can't project it.
    assert!(!projects(&with_open_event("End", false)?.1)?, "the core refuses a date from the end of the gap year");
    for (id, scope) in [("own", EventScope::Scenario), ("move", EventScope::Household)] {
        let (_dir, shell) = with_open_event("Start", false)?;
        let mut window = editor_on(shell, id)?;
        assert_eq!(value_shown(&window, "Starts: event")?, "Gap year", "{id} starts from the gap year");
        let edges = offered_by(&mut window, "Starts: from")?;
        assert!(edges.contains(&"Its start".to_owned()), "{id} is offered its start: {edges:?}");
        assert!(!edges.contains(&"Its end".to_owned()), "{id} is not offered the end it lacks: {edges:?}");
        let (_dir, mut shell) = with_open_event("Start", false)?;
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        model.apply(&mut shell, EventsIntent::Select(EventKey { scope, id: id.to_owned() }));
        assert!(
            start_after(&mut model, &mut shell, "gap", false)?,
            "{id} from its start is taken: {:?}",
            model.problem()
        );
        assert!(projects(&shell)?, "and projects");
    }
    // An event with an end is still offered its end.
    let (_dir, shell) = with_own_ends()?;
    let mut window = editor_on(shell, "move")?;
    let edges = offered_by(&mut window, "Starts: from")?;
    assert!(edges.contains(&"Its end".to_owned()), "the trip, which ends, is offered its end: {edges:?}");
    // Given an end in the scenario, the gap year's end is offered there, but not to a shared event, which other
    // scenarios date.
    for (id, ended) in [("own", true), ("move", false)] {
        let (_dir, shell) = with_open_event("Start", true)?;
        let mut window = editor_on(shell, id)?;
        let edges = offered_by(&mut window, "Starts: from")?;
        assert_eq!(edges.contains(&"Its end".to_owned()), ended, "{id} is offered the end: {edges:?}");
    }
    Ok(())
}

#[test]
fn a_start_a_file_sets_to_the_end_of_an_event_with_no_end_is_named_and_said() -> Got<()> {
    let (_dir, shell) = with_open_event("End", false)?;
    let window = editor_on(shell, "own")?;
    assert_eq!(value_shown(&window, "Starts: event")?, "Gap year", "the event held is named");
    assert_eq!(value_shown(&window, "Starts: from")?, "Its end", "the edge held is named, not left empty");
    let said = window.texts().iter().any(|t| t.text.starts_with("Gap year has no end"));
    assert!(said, "and a line says why it can't be");
    Ok(())
}

#[test]
fn a_start_moved_by_keyboard_from_an_events_end_to_one_with_no_end_follows_its_start() -> Got<()> {
    // "Own plan" starts from the end of "Move abroad"; the trip is switched off in the scenario, so not offered.
    let mut household = open_event("Start", false)?;
    let from_move_end = json!({ "Event": { "id": "move", "edge": "End", "offset_months": 0 } });
    *household.pointer_mut("/scenarios/0/events/0/start").ok_or("the own plan")? = from_move_end;
    let (_dir, shell) = opened(household)?;
    let shell = Rc::new(RefCell::new(shell));
    let mut screen = EventsScreen::default();
    if !screen.model.open(&mut shell.borrow_mut(), "own") {
        return Err("the own plan opens".into());
    }
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| crate::uk::measured(ui, |ui| screen.show(ui, &mut shown.borrow_mut())));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let name = "Starts: event";
    assert_eq!(value_shown(&window, "Starts: from")?, "Its end", "it starts from the move's end");
    let reached = tab_to(&mut window, name);
    if focused_name(&window) != name {
        return Err(format!("Tab reaches {name}: {reached:?}").into());
    }
    // Down from "Move abroad", past the other events, to the gap year.
    for _ in 0..4 {
        if value_shown(&window, name)? == "Gap year" {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(4);
    }
    assert_eq!(value_shown(&window, name)?, "Gap year", "the start follows the gap year");
    let mut model = EventsModel::default();
    let mut shell = shell.borrow_mut();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::Select(EventKey { scope: EventScope::Scenario, id: "own".to_owned() }));
    let start = model.editable().map(|e| e.start.clone());
    let gap_start = Boundary::Event { id: "gap".to_owned(), edge: EventEdge::Start, offset_months: 0 };
    assert_eq!(start, Some(gap_start), "it follows the gap year's start, not the end it lacks");
    assert!(projects(&shell)?, "and the core can date it");
    Ok(())
}
