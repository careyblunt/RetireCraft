//! The event editor's effects: added, changed, moved and removed through its view model over the England sample (docs/07
//! §5.9, §11.7 C5, C11), and what a keyboard and a screen reader reach in them (C9, rule 21).

use crate::accounts::{Got, UK, focused_name, tab_to, uk_shell};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::events;
use retirecraft_ui::screens::data::{
    Boundary, EffectData, EventData, EventEndData, EventScope, Growth, SpendingClass, StreamDirection, Who,
};
use retirecraft_ui::screens::events::{EffectDraft, EventKey, EventsIntent, EventsModel, NewEffect};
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
    model.apply(&mut shell, EventsIntent::EditEffect(draft));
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

/// The shared event `id` as stored, read afresh.
fn stored(shell: &Rc<RefCell<Shell>>, id: &str) -> Option<EventData> {
    let mut model = EventsModel::default();
    let shell = &mut shell.borrow_mut().model;
    model.refresh(shell);
    model.apply(shell, EventsIntent::Select(EventKey { scope: EventScope::Household, id: id.to_owned() }));
    model.editable().cloned()
}

/// Opens the choice named `name` and picks its entry `entry`, with the pointer.
fn pick(window: &mut Fixture, name: &str, entry: &str) -> Got<()> {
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
    model.apply(&mut shell, EventsIntent::EditEffect(draft));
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
