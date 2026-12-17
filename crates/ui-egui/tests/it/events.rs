//! The event task's effects: added, changed, moved and removed in what is typed, and saved by its confirm, through its
//! view model over the England sample (docs/07 §5.9, §11.7 C5, C11, #504), and what a keyboard and a screen reader reach
//! in them (C9, rule 21). Moved from the event editor's inline forms, which the task replaced.

use crate::accounts::{Got, UK, focused_name, tab_to, uk_shell};
use crate::override_task::{over_confirm, over_edit, over_on, over_window};
use crate::uk::measured_window;
use craft::egui::accesskit::{Live, Role as AccessRole};
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use craft::ui::testing::focus::AccessActionKind;
use retirecraft_ops::{Session, call, edit, events, households};
use retirecraft_store::Store;
use retirecraft_ui::screens::data::{
    Boundary, EffectData, EventData, EventEdge, EventEndData, EventScope, FieldSet, Growth, Kinds, PropertyUse,
    SpendingClass, StreamDirection, Who,
};
use retirecraft_ui::screens::event_fields::{Anchors, EditorState, task_fields};
use retirecraft_ui::screens::event_task::{EffectSlot, EventField, EventTaskDraft};
use retirecraft_ui::screens::events::{
    EffectDraft, EffectField, EventKey, EventsIntent, EventsModel, LoanDraft, NewEffect,
};
use retirecraft_ui::screens::events_view::EventsScreen;
use retirecraft_ui::screens::home_debts::RepaymentKind;
use retirecraft_ui::screens::override_task::OverrideIntent;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The England sample's first person.
const ELLIS: &str = "ellis";
/// The tile that opens the task.
pub const TILE: &str = "Add or change an event";
/// The task's confirm for an event chosen.
pub const SAVE: &str = "Save the changes";

/// A shared event about Ellis from the plan's start, for two years, with spending of each amount in `amounts` a year.
pub fn event(id: &str, amounts: &[f64]) -> Value {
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

/// Sets `key` in the object `value` to `to`.
pub fn put(value: &mut Value, key: &str, to: Value) {
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_owned(), to);
    }
}

/// The shared event `id`.
pub fn shared(id: &str) -> EventKey {
    EventKey { scope: EventScope::Household, id: id.to_owned() }
}

/// The England sample with the shared event `id` spending each of `amounts`, and the screen's model over it with the
/// task open on that event.
fn with_event(id: &str, amounts: &[f64]) -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
    let (dir, mut shell) = uk_shell()?;
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event(id, amounts) }))?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    task_on(&mut model, &mut shell, &shared(id))?;
    Ok((dir, shell, model))
}

/// Opens the task, as its tile does, and chooses the event `key` in its first question.
pub fn task_on(model: &mut EventsModel, shell: &mut ShellModel, key: &EventKey) -> Got<()> {
    model.apply(shell, EventsIntent::OpenTask(None));
    model.apply(shell, EventsIntent::ChooseEvent(Some(key.clone())));
    match model.event_task().and_then(|t| t.which.as_ref()) {
        Some(which) if which == key => Ok(()),
        _ => Err(format!("the task is open on {key:?}").into()),
    }
}

/// The task's draft, while it is open.
pub fn draft(model: &EventsModel) -> Got<EventTaskDraft> {
    Ok(model.event_task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// Changes the task's draft as `change` does, as its fields do.
pub fn edit(model: &mut EventsModel, shell: &mut ShellModel, change: impl FnOnce(&mut EventTaskDraft)) -> Got<()> {
    let mut next = draft(model)?;
    change(&mut next);
    model.apply(shell, EventsIntent::EditTask(Box::new(next)));
    Ok(())
}

/// Adds the new effect `effect` after the draft's others, as "Add an effect" and its fields do; its key.
pub fn add_new(model: &mut EventsModel, shell: &mut ShellModel, effect: EffectDraft) -> Got<u64> {
    model.apply(shell, EventsIntent::AddTaskEffect);
    let mut next = draft(model)?;
    let last = next.effects.last_mut().ok_or("an effect was added")?;
    last.effect = EffectSlot::New(effect);
    let key = last.key;
    model.apply(shell, EventsIntent::EditTask(Box::new(next)));
    Ok(key)
}

/// Confirms the task: `Ok` once it has closed, its change saved, else why it was refused, the task kept open.
pub fn confirm(model: &mut EventsModel, shell: &mut ShellModel) -> Result<(), String> {
    model.apply(shell, EventsIntent::ConfirmTask);
    match model.event_task() {
        None => {
            model.refresh(shell);
            Ok(())
        }
        Some(task) => Err(task
            .problem
            .as_ref()
            .map(|(_, why)| why.clone())
            .or_else(|| model.problem().map(str::to_owned))
            .unwrap_or_else(|| "the confirm was refused".to_owned())),
    }
}

/// The effects of the shared event `id` as stored, read afresh.
fn stored_effects(shell: &mut ShellModel, id: &str) -> Vec<EffectData> {
    let mut model = EventsModel::default();
    model.refresh(shell);
    model.shared().iter().find(|e| e.id == id).map(|e| e.effects.clone()).unwrap_or_default()
}

/// The yearly or one-off amounts of `effects`, in order.
fn amounts_of(effects: &[EffectData]) -> Vec<f64> {
    effects
        .iter()
        .filter_map(|e| match e {
            EffectData::Flow { annual_amount, .. } => Some(*annual_amount),
            EffectData::LumpSum { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

/// The amounts of the shared event `id`'s effects as stored, in order.
fn amounts(shell: &mut ShellModel, id: &str) -> Vec<f64> {
    amounts_of(&stored_effects(shell, id))
}

#[test]
fn an_effect_added_to_an_event_goes_after_its_others_and_one_missing_its_amount_is_not() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0])?;
    model.apply(&mut shell, EventsIntent::AddTaskEffect);
    let key = draft(&model)?.effects.last().map(|e| e.key).ok_or("an effect was added")?;

    // No amount yet: nothing is sent, and the task says why beside the amount.
    let generation = shell.generation();
    let refused = confirm(&mut model, &mut shell);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(refused.is_err(), "the task stays open");
    let problem = model.event_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((EventField::Effect(k, EffectField::Amount), _)) if k == key), "{problem:?}");

    let mut payment = EffectDraft::new(NewEffect::PaymentOut);
    payment.amount = Some(1_200.0);
    edit(&mut model, &mut shell, |d| {
        if let Some(last) = d.effects.last_mut() {
            last.effect = EffectSlot::New(payment);
        }
    })?;
    confirm(&mut model, &mut shell)?;
    let effects = stored_effects(&mut shell, "fees");
    assert_eq!(effects.len(), 2, "the event has one more effect: {effects:?}");
    assert!(
        matches!(&effects[0], EffectData::Flow { annual_amount, .. } if *annual_amount == 5_000.0),
        "the first is as it was"
    );
    assert!(
        matches!(&effects[1], EffectData::LumpSum { amount, direction: StreamDirection::Expense, .. } if *amount == 1_200.0),
        "the new one is last"
    );
    Ok(())
}

#[test]
fn removing_an_effect_takes_it_off_what_is_typed_and_only_the_confirm_removes_it() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0])?;
    let generation = shell.generation();
    let first = draft(&model)?.effects.first().map(|e| e.key).ok_or("the first effect")?;
    model.apply(&mut shell, EventsIntent::RemoveTaskEffect(first));
    assert_eq!(draft(&model)?.effects.len(), 1, "it is taken off what is typed");
    assert!(model.removal().is_none(), "with no question, since nothing is saved yet");
    assert_eq!(shell.generation(), generation, "taking it off changed nothing");
    assert_eq!(amounts(&mut shell, "fees"), vec![5_000.0, 7_000.0], "the event holds both");
    confirm(&mut model, &mut shell)?;
    assert_eq!(amounts(&mut shell, "fees"), vec![7_000.0], "only the effect taken off is gone");
    Ok(())
}

#[test]
fn an_effect_taken_off_an_event_changed_elsewhere_since_it_was_chosen_removes_nothing() -> Got<()> {
    // Elsewhere, the effects change order, or another effect changes: the task's event is no longer as it was chosen.
    for change in ["order", "amount"] {
        let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0])?;
        let first = draft(&model)?.effects.first().map(|e| e.key).ok_or("the first effect")?;
        model.apply(&mut shell, EventsIntent::RemoveTaskEffect(first));
        let changed = event("fees", if change == "order" { &[7_000.0, 5_000.0] } else { &[5_000.0, 8_000.0] });
        shell.command(events::UPDATE_EVENT, json!({ "household": UK, "scope": "household", "event": changed }))?;
        model.take_said();
        let _ = confirm(&mut model, &mut shell);
        assert!(model.event_task().is_none(), "{change}: the task closes rather than undo that change");
        assert_eq!(amounts(&mut shell, "fees").len(), 2, "{change}: nothing was removed");
        let said = model.take_said();
        assert!(said.iter().any(|s| s.contains("changed elsewhere")), "{change}: and it says why: {said:?}");
    }
    Ok(())
}

#[test]
fn moving_an_effect_changes_the_order_the_event_holds_and_a_move_past_either_end_changes_nothing() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0])?;
    let keys: Vec<u64> = draft(&model)?.effects.iter().map(|e| e.key).collect();
    let (first, second) = (keys[0], keys[1]);
    // Past either end: what is typed is as it was.
    model.apply(&mut shell, EventsIntent::MoveTaskEffect { key: first, earlier: true });
    model.apply(&mut shell, EventsIntent::MoveTaskEffect { key: second, earlier: false });
    assert!(model.event_task().is_some_and(|t| !t.changed()), "nothing was moved");
    let generation = shell.generation();
    model.apply(&mut shell, EventsIntent::MoveTaskEffect { key: second, earlier: true });
    assert_eq!(draft(&model)?.effects.iter().map(|e| e.key).collect::<Vec<_>>(), vec![second, first]);
    assert_eq!(shell.generation(), generation, "nothing is sent until the confirm");
    confirm(&mut model, &mut shell)?;
    assert_eq!(amounts(&mut shell, "fees"), vec![7_000.0, 5_000.0], "the second is now first");
    Ok(())
}

#[test]
fn every_change_to_an_event_and_its_effects_is_saved_by_the_one_confirm_in_one_update() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0, 7_000.0])?;
    let generation = shell.generation();
    let keys: Vec<u64> = draft(&model)?.effects.iter().map(|e| e.key).collect();
    edit(&mut model, &mut shell, |d| d.name = "School fees".to_owned())?;
    let mut payment = EffectDraft::new(NewEffect::PaymentOut);
    payment.amount = Some(900.0);
    add_new(&mut model, &mut shell, payment)?;
    model.apply(&mut shell, EventsIntent::MoveTaskEffect { key: keys[1], earlier: true });
    model.apply(&mut shell, EventsIntent::RemoveTaskEffect(keys[0]));
    assert_eq!(shell.generation(), generation, "nothing is sent while it is typed");
    confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation + 1, "the confirm sends one edit");
    let saved = model.shared().iter().find(|e| e.id == "fees").cloned().ok_or("the event keeps its id")?;
    assert_eq!(saved.name, "School fees");
    assert_eq!(amounts_of(&saved.effects), vec![7_000.0, 900.0], "its effects as typed, in order");
    Ok(())
}

#[test]
fn a_new_events_yearly_amount_keeps_how_it_grows_whether_it_is_essential_and_its_counterparty() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    let mut effect = EffectDraft::new(NewEffect::Spending);
    effect.amount = Some(3_000.0);
    effect.growth = Growth::Fixed(0.02);
    effect.class = SpendingClass::Discretionary;
    effect.counterparty = Some(Who::Person(ELLIS.to_owned()));
    add_new(&mut model, &mut shell, effect)?;
    edit(&mut model, &mut shell, |d| {
        d.name = "Help for Ellis".to_owned();
        d.start = Boundary::PlanStart;
        d.end = Some(EventEndData::For { months: 12 });
    })?;
    confirm(&mut model, &mut shell)?;
    let added: Option<EventData> =
        model.rows().iter().find(|r| r.event.name == "Help for Ellis").map(|r| r.event.clone());
    let effect = added.and_then(|e| e.effects.first().cloned());
    assert!(
        matches!(
            &effect,
            Some(EffectData::Flow { growth: Growth::Fixed(rate), class: SpendingClass::Discretionary, counterparty: Some(Who::Person(who)), .. })
                if *rate > 0.0 && who == ELLIS
        ),
        "the event holds what the task set: {effect:?}"
    );
    Ok(())
}

/// The shell over the England sample with a shared event of two effects, showing the Events screen, in a window drawn
/// for a few frames.
pub fn window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_with(event("fees", &[9_000.0, 2_000.0]))
}

/// The shell over the England sample with the shared event `event` added, showing the Events screen, in a window drawn
/// for a few frames. The toasts so far are taken unshown: an open toast takes Escape first.
pub fn window_with(event: Value) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    let added = json!({ "household": UK, "scope": "household", "event": event });
    model.command(events::ADD_EVENT, added)?;
    model.apply(Intent::Show(View::Events));
    model.take_toasts();
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, fixture, shell))
}

/// The bounds of the Events screen's region, where its controls can be pressed: none while it is not shown.
fn events_region(window: &Fixture) -> Option<craft::egui::Rect> {
    let tree = window.tree();
    let region = tree.with_role(Role::Node(AccessRole::Group)).into_iter().find(|k| tree.name_of(*k) == Some("Events"));
    region.and_then(|k| tree.bounds_of(k))
}

/// Clicks the control named `label`, with the pointer. One out of the Events screen's region is first brought into
/// view, as a user scrolls to it: it is given the focus through its AccessKit node, which scrolls the region to it. With
/// nine tiles the screen's last ones are below the fold of a 1280×720 window until the Events hub (#510) lays them out.
/// A control that is still not in the region after that is refused, not pressed: a layout that hides it is a bug.
pub fn press(window: &mut Fixture, label: &str) -> Got<()> {
    let mut found = window.by_label(label).ok_or_else(|| format!("{label} is on the screen"))?;
    if events_region(window).is_some_and(|region| !region.contains(found.rect.center())) {
        window.access(AccessActionKind::Focus, &found).idle(4);
        found = window.by_label(label).ok_or_else(|| format!("{label} is still on the screen"))?;
        let region = events_region(window);
        if region.is_some_and(|region| !region.contains(found.rect.center())) {
            return Err(format!("{label} is not brought into view: {:?} out of {region:?}", found.rect).into());
        }
    }
    window.click(&found).idle(4);
    Ok(())
}

/// Opens the task by its tile and chooses the event named `name` in its first question, with the pointer.
pub fn open_task_on(window: &mut Fixture, name: &str) -> Got<()> {
    press(window, TILE)?;
    press(window, name)?;
    window.by_label(SAVE).map(|_| ()).ok_or_else(|| format!("the task is open on {name}").into())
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
fn each_effects_fields_and_buttons_have_names_of_their_own_and_the_keyboard_adds_and_removes_one() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    let generation = shell.borrow().model.generation();
    open_task_on(&mut window, "Course fees")?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    for name in ["Effect 1: Rises", "Effect 2: Spending is", "Effect 2: Paid to or by", "Move effect 2 earlier"] {
        assert!(window.by_label(name).is_some(), "{name} is drawn");
    }

    let reached = tab_to(&mut window, "Add an effect");
    assert!(focused_name(&window).starts_with("Add an effect"), "Tab reaches Add an effect: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Remove effect 3").is_some(), "Enter adds an effect to what is typed");
    assert!(
        focused_name(&window).starts_with("Effect 3: What it does"),
        "the focus is on its first field: {}",
        focused_name(&window)
    );
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "with the new effect too");
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    let reached = tab_to(&mut window, "Remove effect 3");
    assert!(focused_name(&window).starts_with("Remove effect 3"), "Tab reaches its Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Remove effect 3").is_none(), "Enter takes it off");
    assert!(focused_name(&window).starts_with("Add an effect"), "the focus goes to Add: {}", focused_name(&window));

    let reached = tab_to(&mut window, "Remove effect 1");
    assert!(focused_name(&window).starts_with("Remove effect 1"), "Tab reaches Remove effect 1: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "nothing is asked: nothing is saved until the confirm");
    assert!(window.by_label("Move effect 2 earlier").is_none(), "the effect is taken off what is typed");
    assert!(focused_name(&window).starts_with("Add an effect"), "the focus goes to Add: {}", focused_name(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    Ok(())
}

#[test]
fn moving_an_effect_by_keyboard_keeps_the_focus_on_its_move_button_and_says_where_it_went() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    open_task_on(&mut window, "Course fees")?;
    let reached = tab_to(&mut window, "Move effect 1 later");
    assert!(focused_name(&window).starts_with("Move effect 1 later"), "Tab reaches it: {reached:?}");
    let said = crate::accounts::said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(said.iter().any(|s| s.starts_with("Effect 1 is now effect 2")), "the move is said: {said:?}");
    // The effect is now the last, so it can't go later: the focus is on the way it can still go.
    assert!(
        focused_name(&window).starts_with("Move effect 2 earlier"),
        "the focus follows the effect: {}",
        focused_name(&window)
    );
    Ok(())
}

#[test]
fn every_kind_of_effect_can_be_added_and_a_purchase_plans_a_new_property_and_loan_of_its_own() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("move", &[])?;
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
    for effect in [scale, pause, sale, purchase] {
        add_new(&mut model, &mut shell, effect)?;
    }
    confirm(&mut model, &mut shell)?;
    let planned = stored_effects(&mut shell, "move");
    let Some(EffectData::BuyProperty { property, loan: Some(loan), .. }) = planned.last().cloned() else {
        return Err(format!("the purchase is last, with its loan: {planned:?}").into());
    };
    task_on(&mut model, &mut shell, &shared("move"))?;
    let mut overpay = EffectDraft::new(NewEffect::Overpay);
    overpay.liability = Some(loan.id.clone());
    overpay.clear_in_full = false;
    overpay.amount = Some(5_000.0);
    add_new(&mut model, &mut shell, overpay)?;
    confirm(&mut model, &mut shell).map_err(|why| format!("an overpayment of the planned loan is added: {why}"))?;

    let effects = stored_effects(&mut shell, "move");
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
    Ok(())
}

#[test]
fn a_scaling_without_its_stream_is_not_added_and_the_task_says_why_beside_it() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0])?;
    let generation = shell.generation();
    let mut scale = EffectDraft::new(NewEffect::ScaleStream);
    scale.factor = Some(0.5);
    let key = add_new(&mut model, &mut shell, scale)?;
    assert!(confirm(&mut model, &mut shell).is_err(), "it is refused");
    let problem = model.event_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((EventField::Effect(k, EffectField::Stream), _)) if k == key), "{problem:?}");
    assert_eq!(shell.generation(), generation, "nothing was sent");
    Ok(())
}

#[test]
fn a_choice_refused_by_the_confirm_is_said_beside_it() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    window.window(vec2(1280.0, 2400.0)).idle(4);
    open_task_on(&mut window, "Course fees")?;
    press(&mut window, "Add an effect")?;
    pick(&mut window, "Effect 3: What it does", "Multiplies an income or spending stream")?;
    type_into(&mut window, "Effect 3: Multiplied by", "50")?;
    let generation = shell.borrow().model.generation();
    press(&mut window, SAVE)?;
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    let stream = window.by_label("Effect 3: Stream").ok_or("the stream's choice")?;
    let beside = window.tree().description_of(stream.node).map(str::to_owned);
    assert_eq!(beside.as_deref(), Some("Choose the stream it multiplies."), "said beside the stream");
    Ok(())
}

/// The shell over the England sample with a shared event that scales Ellis's pay and buys a property with a loan,
/// showing the Events screen, in a window drawn for a few frames.
fn window_of_kinds() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let mut event = event("move", &[]);
    put(
        &mut event,
        "effects",
        json!([
            { "ScaleStream": { "stream": "ellis-pay", "factor": 0.5 } },
            { "BuyProperty": {
                "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [[ELLIS, 1.0]],
                    "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
                "price": 200000.0, "costs": 5000.0, "from": null,
                "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 100000.0, "annual_rate": 0.05,
                    "repayment": { "Term": { "ends": { "year": 2045, "month": 1 } } } },
            } },
        ]),
    );

    window_with(event)
}

#[test]
fn the_other_kinds_fields_have_names_of_their_own_and_the_keyboard_reaches_the_loan() -> Got<()> {
    let (_dir, mut window, _shell) = window_of_kinds()?;
    open_task_on(&mut window, "Course fees")?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    for name in ["Effect 1: Stream", "Effect 1: Multiplied by", "Effect 2: Price", "Effect 2: Loan name"] {
        assert!(window.by_label(name).is_some(), "{name} is drawn");
    }
    assert!(window.by_label("This effect can't be changed on this screen yet.").is_none());
    let reached = tab_to(&mut window, "Effect 2: Remove the loan");
    assert!(focused_name(&window).starts_with("Effect 2: Remove the loan"), "Tab reaches it: {reached:?}");
    Ok(())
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
fn a_purchase_takes_no_id_another_scenarios_own_event_already_plans() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("move", &[])?;
    let current = shell.scenario().map(str::to_owned).ok_or("a scenario")?;
    let other = shell.scenarios().iter().find(|s| s.id != current).map(|s| s.id.clone()).ok_or("a second scenario")?;
    // The other scenario's own event buys a "Flat", with a "Flat loan": ids `flat` and `flat-loan`.
    let mut own = event("their-move", &[]);
    own["effects"] = json!([{ "BuyProperty": {
        "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [[ELLIS, 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 150000.0, "costs": 3000.0, "from": null,
        "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 50000.0, "annual_rate": 0.05,
            "repayment": { "Term": { "ends": { "year": 2040, "month": 1 } } } },
    } }]);
    let added = json!({ "household": UK, "scope": "scenario", "scenario": other, "event": own });
    shell.command(events::ADD_EVENT, added)?;
    model.refresh(&mut shell);

    // In the current scenario, the shared event buys a "Flat" too.
    add_new(&mut model, &mut shell, purchase_of("Flat"))?;
    confirm(&mut model, &mut shell)?;
    let effects = stored_effects(&mut shell, "move");
    let Some(EffectData::BuyProperty { property, loan: Some(loan), .. }) = effects.last() else {
        return Err(format!("the purchase, with its loan: {effects:?}").into());
    };
    assert_ne!(property.id, "flat", "the property's id is not the other scenario's");
    assert_ne!(loan.id, "flat-loan", "nor the loan's");
    Ok(())
}

#[test]
fn two_purchases_in_one_draft_take_ids_of_their_own() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("move", &[])?;
    add_new(&mut model, &mut shell, purchase_of("Flat"))?;
    add_new(&mut model, &mut shell, purchase_of("Flat"))?;
    confirm(&mut model, &mut shell)?;
    let ids: Vec<(String, Option<String>)> = stored_effects(&mut shell, "move")
        .iter()
        .filter_map(|e| match e {
            EffectData::BuyProperty { property, loan, .. } => {
                Some((property.id.clone(), loan.as_ref().map(|l| l.id.clone())))
            }
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 2, "both are bought: {ids:?}");
    assert_ne!(ids[0].0, ids[1].0, "the second property's id is not the first's");
    assert_ne!(ids[0].1, ids[1].1, "nor its loan's");
    Ok(())
}

#[test]
fn a_shared_event_offers_only_the_streams_every_scenario_that_has_it_holds() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0])?;
    model.refresh(&mut shell);
    let mut household = model.reading().map(|r| r.household.clone()).ok_or("the household is read")?;
    let anchors = Anchors::of(&model);
    let all = anchors.for_shared(&household, Some("fees")).streams;
    assert!(all.iter().any(|(id, _)| id == "ellis-pay"), "a stream every scenario has is offered: {all:?}");

    // One scenario drops Ellis's pay: the stream is no longer offered for the shared event.
    let last = household.scenarios.last_mut().ok_or("a second scenario")?;
    last.streams.retain(|s| s.id != "ellis-pay");
    let fewer = anchors.for_shared(&household, Some("fees")).streams;
    assert!(!fewer.iter().any(|(id, _)| id == "ellis-pay") && fewer.len() < all.len(), "{fewer:?}");

    // Unless that scenario switches the event off.
    if let Some(last) = household.scenarios.last_mut() {
        last.event_overrides.insert("fees".to_owned(), json!({ "enabled": false }));
    }
    let off = anchors.for_shared(&household, Some("fees")).streams;
    assert!(off.iter().any(|(id, _)| id == "ellis-pay"), "a scenario without the event doesn't count: {off:?}");
    Ok(())
}

#[test]
fn two_purchases_pack_facts_have_names_of_their_own() -> Got<()> {
    // The flat test pack has a property fact, and the window offers it; the US pack's households are not opened in a
    // tester build. Read through the operations as the screen reads them.
    let (_dir, mut shell) = crate::accounts::sample_shell(retirecraft_ops::sample::ID)?;
    let household = retirecraft_ops::sample::ID;
    let kinds: Kinds = read(call(shell.session(), edit::LIST_KINDS, json!({ "household": household }))?)?;
    assert!(!kinds.property_fields.is_empty(), "the flat pack has property facts");
    let buy = |id: &str| {
        json!({ "BuyProperty": {
            "property": { "id": id, "name": id, "usage": "Other", "owners": [["alex", 1.0]],
                "growth": "None", "pack": {} },
            "price": 100000.0, "costs": 0.0, "from": null, "loan": null,
        } })
    };
    let mut planned = event("move", &[]);
    planned["about"] = Value::Null;
    planned["effects"] = json!([buy("flat"), buy("cabin")]);
    shell.command(events::ADD_EVENT, json!({ "household": household, "scope": "household", "event": planned }))?;
    let mut screen = EventsScreen::default();
    screen.model.refresh(&mut shell);
    task_on(&mut screen.model, &mut shell, &shared("move"))?;
    let mut barn = EffectDraft::new(NewEffect::BuyProperty);
    barn.name = "Barn".to_owned();
    add_new(&mut screen.model, &mut shell, barn)?;
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    window.window(vec2(1280.0, 4000.0)).idle(3);
    assert!(window.by_label("Effect 3: Property name").is_some(), "the third purchase is drawn");
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// Review fix (#514): the US pack's property facts are advanced, so each purchase draws an "Advanced" fold of its own,
/// named after its effect. The window does not open a US household in a tester build, so the task is taken over the
/// England sample and its fields are drawn with the US pack's property facts, read through the operations.
#[test]
fn each_purchase_s_advanced_pack_facts_have_a_fold_named_after_its_effect() -> Got<()> {
    let us_dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(us_dir.path()));
    let us = json!({
        "id": "abroad", "name": "Ann's plan", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, us)?;
    let kinds: Kinds = read(call(&session, edit::LIST_KINDS, json!({ "household": "abroad" }))?)?;
    assert!(kinds.property_fields.iter().any(|f| f.advanced), "the US pack has advanced property facts");

    let buy = |id: &str| {
        json!({ "BuyProperty": {
            "property": { "id": id, "name": id, "usage": "Other", "owners": [[ELLIS, 1.0]],
                "growth": "None", "pack": {} },
            "price": 100000.0, "costs": 0.0, "from": null, "loan": null,
        } })
    };
    let mut planned = event("move", &[]);
    put(&mut planned, "effects", json!([buy("flat"), buy("cabin")]));
    let (_dir, mut shell) = uk_shell()?;
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": planned }))?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    task_on(&mut model, &mut shell, &shared("move"))?;
    let mut barn = EffectDraft::new(NewEffect::BuyProperty);
    barn.name = "Barn".to_owned();
    add_new(&mut model, &mut shell, barn)?;
    let task = model.event_task().cloned().ok_or("the task is open")?;
    let mut anchors = Anchors::of(&model);
    anchors.property_fields = FieldSet { fields: kinds.property_fields };
    let mut state = EditorState::default();
    let mut window = Fixture::new(move |ui| {
        let mut intents = Vec::new();
        task_fields(ui, (&task, "!1", 3), (&anchors, "USD", Some("Plan")), &mut state, &mut intents);
    });
    window.window(vec2(1280.0, 4000.0)).idle(3);
    for n in 1..=3 {
        let fold = format!("Effect {n}: Advanced");
        assert!(window.by_label(&fold).is_some(), "{fold} is drawn");
    }
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// Opens the choice named `name` and picks its entry `entry`, with the pointer.
pub fn pick(window: &mut Fixture, name: &str, entry: &str) -> Got<()> {
    let choice = window.by_label(name).ok_or(format!("{name} is drawn"))?;
    window.click(&choice).idle(2);
    let item = window.by_label(entry).ok_or(format!("{name} offers {entry}"))?;
    window.click(&item).idle(4);
    Ok(())
}

/// The value the field named `name` shows.
pub fn field_value(window: &Fixture, name: &str) -> Option<String> {
    let field = window.by_label(name)?;
    window.tree().value_of(field.node).map(str::to_owned)
}

#[test]
fn an_effect_taken_off_and_another_added_shows_its_draft_not_what_was_typed_before() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    open_task_on(&mut window, "Course fees")?;
    tab_to(&mut window, "Add an effect");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    pick(&mut window, "Effect 3: What it does", "Spending each year while it lasts")?;
    let reached = tab_to(&mut window, "Effect 3: Amount each year");
    assert!(focused_name(&window).starts_with("Effect 3: Amount each year"), "Tab reaches the amount: {reached:?}");
    window.type_text("4321").key(Key::Tab, Modifiers::NONE).idle(2);
    let typed = field_value(&window, "Effect 3: Amount each year");
    assert!(typed.as_deref().is_some_and(|v| v.contains("4321") || v.contains("4,321")), "it is typed: {typed:?}");
    tab_to(&mut window, "Remove effect 3");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(focused_name(&window).starts_with("Add an effect"), "it is taken off: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    pick(&mut window, "Effect 3: What it does", "Spending each year while it lasts")?;
    let value = field_value(&window, "Effect 3: Amount each year");
    assert!(value.is_some(), "another effect is added in its place");
    assert!(!value.as_deref().is_some_and(|v| v.contains("4321") || v.contains("4,321")), "it is empty: {value:?}");
    Ok(())
}

#[test]
fn a_fixed_rate_picked_but_not_typed_is_refused_beside_it_not_added_rising_with_prices() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("fees", &[5_000.0])?;
    let generation = shell.generation();
    let mut spending = EffectDraft::new(NewEffect::Spending);
    spending.amount = Some(1_000.0);
    spending.rate_pending = true;
    let key = add_new(&mut model, &mut shell, spending.clone())?;
    assert!(confirm(&mut model, &mut shell).is_err(), "the confirm is refused");
    assert_eq!(shell.generation(), generation, "nothing was sent");
    let problem = model.event_task().and_then(|t| t.problem.clone());
    assert!(matches!(problem, Some((EventField::Effect(k, EffectField::Rate), _)) if k == key), "{problem:?}");

    // A new event with it is refused too.
    model.apply(&mut shell, EventsIntent::CloseTask);
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    add_new(&mut model, &mut shell, spending)?;
    edit(&mut model, &mut shell, |d| {
        d.name = "Help".to_owned();
        d.end = Some(EventEndData::For { months: 12 });
    })?;
    assert!(confirm(&mut model, &mut shell).is_err(), "the task stays open and says why");
    assert_eq!(shell.generation(), generation, "nothing was sent");
    Ok(())
}

#[test]
fn a_purchase_with_a_fixed_rate_picked_but_not_typed_is_refused_not_added_rising_with_prices() -> Got<()> {
    let (_dir, mut shell, mut model) = with_event("move", &[])?;
    let purchase = || {
        let mut purchase = EffectDraft::new(NewEffect::BuyProperty);
        purchase.name = "Flat".to_owned();
        purchase.amount = Some(200_000.0);
        purchase.costs = Some(5_000.0);
        purchase.rate_pending = true;
        purchase
    };
    let generation = shell.generation();
    add_new(&mut model, &mut shell, purchase())?;
    let refused = confirm(&mut model, &mut shell);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(refused.is_err_and(|why| why.contains("yearly rate")), "the task says the rate is missing");

    model.apply(&mut shell, EventsIntent::CloseTask);
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    add_new(&mut model, &mut shell, purchase())?;
    edit(&mut model, &mut shell, |d| d.name = "Move".to_owned())?;
    let refused = confirm(&mut model, &mut shell);
    assert_eq!(shell.generation(), generation, "nothing was sent");
    assert!(refused.is_err_and(|why| why.contains("yearly rate")), "the task stays open and says why");
    Ok(())
}

/// Types `text` into the field named `name`, in place of what it holds, and leaves it with Tab.
pub fn type_into(window: &mut Fixture, name: &str, text: &str) -> Got<()> {
    let field = window.by_label(name).ok_or(format!("{name} is drawn"))?;
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Tab, Modifiers::NONE).idle(2);
    Ok(())
}

/// Opens the task on the event in `window`, tall enough that each choice's list opens inside it, and adds an effect.
fn open_new_effect(window: &mut Fixture) -> Got<()> {
    window.window(vec2(1280.0, 2400.0)).idle(4);
    open_task_on(window, "Course fees")?;
    press(window, "Add an effect")?;
    window.by_label("Remove effect 3").map(|_| ()).ok_or_else(|| "the effect is added".into())
}

/// Presses "Save the changes": whether the shell's household changed, and whether the yearly rise says the rate is
/// missing beside it.
fn press_save(window: &mut Fixture, shell: &Rc<RefCell<Shell>>) -> Got<(bool, bool)> {
    let generation = shell.borrow().model.generation();
    press(window, SAVE)?;
    let field = window.by_label("Effect 3: Yearly rise").ok_or("the rate's field")?;
    let beside = window.tree().description_of(field.node) == Some("Type the yearly rate.");
    Ok((shell.borrow().model.generation() != generation, beside))
}

#[test]
fn a_fixed_rate_picked_in_the_task_but_not_typed_keeps_the_new_effect_from_being_saved() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_new_effect(&mut window)?;
    pick(&mut window, "Effect 3: What it does", "Spending each year while it lasts")?;
    type_into(&mut window, "Effect 3: Amount each year", "1000")?;
    pick(&mut window, "Effect 3: Rises", "By a fixed yearly rate")?;
    let (changed, says) = press_save(&mut window, &shell)?;
    assert!(!changed, "nothing was saved");
    assert!(says, "the task says the rate is missing, beside it");
    Ok(())
}

#[test]
fn a_fixed_rate_picked_for_a_purchase_but_not_typed_keeps_it_from_being_saved() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_new_effect(&mut window)?;
    pick(&mut window, "Effect 3: What it does", "Buys a property")?;
    type_into(&mut window, "Effect 3: Property name", "Flat")?;
    type_into(&mut window, "Effect 3: Price", "200000")?;
    type_into(&mut window, "Effect 3: Buying costs", "5000")?;
    pick(&mut window, "Effect 3: Rises", "By a fixed yearly rate")?;
    let (changed, says) = press_save(&mut window, &shell)?;
    assert!(!changed, "nothing was saved");
    assert!(says, "the task says the rate is missing, beside it");
    Ok(())
}

#[test]
fn a_payment_out_switched_to_money_in_waits_for_an_account_it_can_go_to() -> Got<()> {
    let lump = json!({ "LumpSum": {
        "direction": "Expense", "amount": 2_500.0, "real": true, "character": "Earnings", "account": null,
        "counterparty": null,
    } });
    let mut gift = event("gift", &[]);
    gift["end"] = Value::Null;
    gift["effects"] = json!([lump]);
    let (_dir, mut window, shell) = window_with(gift)?;
    // Tall enough that each choice's list opens inside the window.
    window.window(vec2(1280.0, 1600.0)).idle(4);
    open_task_on(&mut window, "Course fees")?;
    let generation = shell.borrow().model.generation();
    pick(&mut window, "Money in or out", "One amount in at its start")?;
    assert!(window.by_label("Goes to").is_some(), "the account money goes to is asked for");
    press(&mut window, SAVE)?;
    assert_eq!(shell.borrow().model.generation(), generation, "nothing is saved until an account is chosen");
    let shown: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(shown.iter().any(|t| t.starts_with("A field still waits for its value")), "and it says why: {shown:?}");

    pick(&mut window, "Goes to", "Joint savings")?;
    press(&mut window, SAVE)?;
    let effect = stored_effects(&mut shell.borrow_mut().model, "gift").first().cloned();
    assert!(
        matches!(
            &effect,
            Some(EffectData::LumpSum { direction: StreamDirection::Income, account: Some(account), character, .. })
                if account == "ellis-cash" && character != "Earnings"
        ),
        "money in, to the account chosen, as a one-off amount in by default: {effect:?}"
    );
    Ok(())
}

#[test]
fn a_new_event_and_its_new_effect_name_their_fields_apart() -> Got<()> {
    let (_dir, mut window, _shell) = window_with(event("fees", &[9_000.0]))?;
    press(&mut window, TILE)?;
    assert!(window.by_label("Add the event").is_some(), "the task is open on a new event");
    press(&mut window, "Add an effect")?;
    assert!(window.by_label("Remove effect 1").is_some(), "with its effect");
    assert_eq!(duplicate_names(&window), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// An event as stored, by `id` and `name`, starting at `start`, for a year, with no effects.
pub fn plain_event(id: &str, name: &str, start: Value) -> Value {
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
pub fn with_anchors(stray: bool) -> Got<(tempfile::TempDir, ShellModel)> {
    opened(anchored(stray)?)
}

/// The household of [`with_anchors`].
pub fn anchored(stray: bool) -> Got<Value> {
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
pub fn opened(household: Value) -> Got<(tempfile::TempDir, ShellModel)> {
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

/// The start event `key` has: in this scenario, with `over`, else as it is stored. Moved from the hub's event shown,
/// which the hub no longer keeps (#510): the event is named.
fn start_shown(model: &EventsModel, key: &EventKey, over: bool) -> Option<Boundary> {
    if over {
        return model.row(key).and_then(|r| r.over.as_ref()).and_then(|o| o.start.clone());
    }
    model.editable_of(key).map(|e| e.start.clone())
}

/// Sets the start of event `key` to six months after the start of the event `id`: in this scenario, with `over`, through
/// the task "Change a shared event in this plan" (#507), else for the event itself, through the task "Add or change an
/// event". Whether it was taken.
fn start_after(model: &mut EventsModel, shell: &mut ShellModel, key: &EventKey, id: &str, over: bool) -> Got<bool> {
    // Six months on, so no start is the one already stored: a change in this plan to the shared start saves nothing.
    let start = Boundary::Event { id: id.to_owned(), edge: EventEdge::Start, offset_months: 6 };
    let taken = if over {
        over_on(model, shell, &key.id)?;
        over_edit(model, shell, |d| d.start = Some(start.clone()))?;
        let taken = over_confirm(model, shell).is_ok();
        model.apply(shell, OverrideIntent::Close.into());
        model.refresh(shell);
        taken
    } else {
        task_on(model, shell, key)?;
        edit(model, shell, |d| d.start = start.clone())?;
        let taken = confirm(model, shell).is_ok();
        model.apply(shell, EventsIntent::CloseTask);
        model.refresh(shell);
        taken
    };
    if taken && start_shown(model, key, over) != Some(start) {
        return Err(format!("{id} was taken but not kept: {:?}", start_shown(model, key, over)).into());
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
        for id in &offered {
            // Each task refuses a start from the event itself, which its Starts never offers (#507: the override too).
            let own = *id == key.id;
            let taken = start_after(&mut model, &mut shell, &key, id, over)?;
            assert_eq!(taken, !own, "{key:?} from {id}: {:?}", model.problem());
        }
        for id in &refused {
            assert!(!start_after(&mut model, &mut shell, &key, id, over)?, "{key:?} from {id} is refused");
        }
    }
    Ok(())
}

#[test]
fn a_shared_event_follows_only_shared_events_and_each_is_taken() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let key = EventKey { scope: EventScope::Household, id: "move".to_owned() };
    let household = model.reading().map(|r| r.household.clone()).ok_or("the household is read")?;
    let anchors = Anchors::of(&model);
    let offered = ids(&anchors.for_shared(&household, Some("move")).events);
    let fresh = ids(&anchors.for_shared(&household, None).events);
    assert_eq!(offered, fresh, "a new shared event is offered the same");
    assert!(offered.contains(&"trip".to_owned()), "a shared event another scenario has is offered: {offered:?}");
    assert!(!offered.contains(&"own".to_owned()), "the scenario's own is not: {offered:?}");
    for id in &offered {
        // The task refuses a start from the event itself, which its Starts never offers.
        let taken = start_after(&mut model, &mut shell, &key, id, false)?;
        assert_eq!(taken, id != "move", "from {id}: {:?}", model.problem());
    }
    assert!(!start_after(&mut model, &mut shell, &key, "own", false)?, "the scenario's own event is refused");
    Ok(())
}

#[test]
fn a_shared_event_dated_from_the_plan_s_own_event_is_refused_beside_its_start_and_kept_as_typed() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let generation = shell.generation();
    task_on(&mut model, &mut shell, &shared("move"))?;
    let start = Boundary::Event { id: "own".to_owned(), edge: EventEdge::Start, offset_months: 0 };
    edit(&mut model, &mut shell, |d| d.start = start.clone())?;
    assert!(confirm(&mut model, &mut shell).is_err(), "it is refused");
    let task = model.event_task().ok_or("the task stays open")?;
    assert!(matches!(task.problem, Some((EventField::Start, _))), "beside its start: {:?}", task.problem);
    assert_eq!(task.draft.start, start, "with what was typed");
    assert_eq!(shell.generation(), generation, "and nothing saved");
    Ok(())
}

/// Review fix (#514): the plan's own event dated from a shared event the plan switches off is refused by the task,
/// beside its start, not left to the core.
#[test]
fn the_plan_s_own_event_dated_from_an_event_switched_off_is_refused_beside_its_start() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let generation = shell.generation();
    task_on(&mut model, &mut shell, &EventKey { scope: EventScope::Scenario, id: "own".to_owned() })?;
    let start = Boundary::Event { id: "trip".to_owned(), edge: EventEdge::Start, offset_months: 0 };
    edit(&mut model, &mut shell, |d| d.start = start.clone())?;
    assert!(confirm(&mut model, &mut shell).is_err(), "it is refused");
    let task = model.event_task().ok_or("the task stays open")?;
    assert!(matches!(task.problem, Some((EventField::Start, _))), "beside its start: {:?}", task.problem);
    assert_eq!(shell.generation(), generation, "and nothing saved");
    Ok(())
}

/// Review fix (#514): a stored start the task would refuse is left as it is, so the event can still be renamed.
#[test]
fn an_event_whose_stored_start_the_task_would_refuse_can_still_be_renamed() -> Got<()> {
    // "Own plan" starts from the trip, which the plan switches off, as a file can hold it.
    let (_dir, mut shell) = with_anchors(true)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let own = EventKey { scope: EventScope::Scenario, id: "own".to_owned() };
    task_on(&mut model, &mut shell, &own)?;
    edit(&mut model, &mut shell, |d| "Renamed plan".clone_into(&mut d.name))?;
    confirm(&mut model, &mut shell)?;
    let row = model.row(&own).ok_or("the event is listed")?;
    assert_eq!(row.event.name, "Renamed plan", "the new name is saved");
    Ok(())
}

/// Review fix (#514): an end at the event's own end is refused beside its end.
#[test]
fn an_end_at_the_event_s_own_end_is_refused_beside_it() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let generation = shell.generation();
    task_on(&mut model, &mut shell, &shared("move"))?;
    let end = EventEndData::Until(Boundary::Event { id: "move".to_owned(), edge: EventEdge::End, offset_months: 12 });
    edit(&mut model, &mut shell, |d| d.end = Some(end.clone()))?;
    assert!(confirm(&mut model, &mut shell).is_err(), "it is refused");
    let task = model.event_task().ok_or("the task stays open")?;
    assert!(matches!(task.problem, Some((EventField::End, _))), "beside its end: {:?}", task.problem);
    assert_eq!(shell.generation(), generation, "and nothing saved");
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

/// The Events hub over `shell`, with "About this chart" under its table open, as a user opens it by keyboard.
fn hub_on(shell: ShellModel) -> Got<Fixture> {
    let mut screen = EventsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    let reached = tab_to(&mut window, "About this chart");
    if !focused_name(&window).starts_with("About this chart") {
        return Err(format!("Tab reaches the hub's fold: {reached:?}").into());
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    Ok(window)
}

/// The names of the window's labels.
pub fn labels(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Label))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// The event `id` as the scenario lists it, opened as the Timeline opens it, and the task it opens on: its key.
fn opened_key(model: &mut EventsModel, shell: &mut ShellModel, id: &str) -> Got<EventKey> {
    if !model.open(shell, id) {
        return Err(format!("{id} opens").into());
    }
    Ok(model.event_task().and_then(|t| t.which.clone()).ok_or("the task is open on the event")?)
}

/// The Events screen over `shell`, with the task "Add or change an event" open on the event `id` as the scenario
/// lists it.
fn task_window(mut shell: ShellModel, id: &str) -> Got<Fixture> {
    let mut screen = EventsScreen::default();
    let key = opened_key(&mut screen.model, &mut shell, id)?;
    task_on(&mut screen.model, &mut shell, &key)?;
    Ok(measured_window(shell, move |ui, shell| screen.show(ui, shell)))
}

/// [`task_window`] over a shell the test reads afterwards.
fn task_screen(shell: &Rc<RefCell<ShellModel>>, id: &str) -> Got<Fixture> {
    let mut screen = EventsScreen::default();
    let key = {
        let mut held = shell.borrow_mut();
        let key = opened_key(&mut screen.model, &mut held, id)?;
        task_on(&mut screen.model, &mut held, &key)?;
        key
    };
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| crate::uk::measured(ui, |ui| screen.show(ui, &mut shown.borrow_mut())));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    if window.by_label(SAVE).is_none() {
        return Err(format!("the task is open on {key:?}").into());
    }
    Ok(window)
}

/// Tabs to "Save the changes" and presses Enter, and checks the task closed.
fn save_by_keyboard(window: &mut Fixture) -> Got<()> {
    let reached = tab_to(window, SAVE);
    if !focused_name(window).starts_with(SAVE) {
        return Err(format!("Tab reaches {SAVE}: {reached:?}").into());
    }
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    if window.by_label(SAVE).is_some() {
        return Err("the change is saved and the task closes".into());
    }
    Ok(())
}

#[test]
fn the_task_offers_a_shared_event_shared_events_and_its_change_here_the_events_on_here() -> Got<()> {
    // Its change here starts from "Visit", not from the trip, which a start already set would show (#357).
    let (_dir, shell) = with_own_ends()?;
    let mut window = task_window(shell, "move")?;
    let shared = offered_by(&mut window, "Starts: event")?;
    assert!(shared.contains(&"Long trip".to_owned()), "a shared event is offered: {shared:?}");
    assert!(!shared.contains(&"Own plan".to_owned()), "the scenario's own is not: {shared:?}");
    let (_dir, shell) = with_own_ends()?;
    let mut window = over_window(shell, "move")?;
    let here = offered_by(&mut window, "Starts in this plan: event")?;
    assert!(here.contains(&"Own plan".to_owned()), "in this scenario, its own event is offered: {here:?}");
    assert!(!here.contains(&"Long trip".to_owned()), "one it switches off is not: {here:?}");
    Ok(())
}

#[test]
fn a_start_set_to_an_event_switched_off_here_is_named_and_said_and_kept() -> Got<()> {
    let (_dir, shell) = with_anchors(true)?;
    let mut window = task_window(shell, "own")?;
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

/// Over [`with_own_ends`], dates `point` of the event `key` from `edge` of the event itself, through the task "Add or
/// change an event", or for this plan through the task "Change a shared event in this plan", and whether the projection
/// then finds a cycle.
fn dated_from_itself(key: &EventKey, point: Point, edge: EventEdge) -> Got<bool> {
    let (_dir, mut shell) = with_own_ends()?;
    let mut model = EventsModel::default();
    model.refresh(&mut shell);
    let at = |offset_months| Boundary::Event { id: key.id.clone(), edge, offset_months };
    let taken = match point {
        Point::Start | Point::End => {
            task_on(&mut model, &mut shell, key)?;
            edit(&mut model, &mut shell, |d| match point {
                Point::Start => d.start = at(0),
                _ => d.end = Some(EventEndData::Until(at(12))),
            })?;
            confirm(&mut model, &mut shell)
        }
        Point::StartHere | Point::EndHere => {
            over_on(&mut model, &mut shell, &key.id)?;
            over_edit(&mut model, &mut shell, |d| match point {
                Point::StartHere => d.start = Some(at(0)),
                _ => d.end = Some(EventEndData::Until(at(12))),
            })?;
            over_confirm(&mut model, &mut shell)
        }
    };
    if let Err(problem) = taken {
        return Err(format!("{key:?} {point:?} from its {edge:?} is taken: {problem}").into());
    }
    a_cycle(&shell)
}

/// Over [`with_own_ends`], dates the start of the scenario's own event from its own start, as a file or the CLI can,
/// and whether the projection then finds a cycle: the task offers no such start, and refuses it.
fn started_from_itself() -> Got<bool> {
    let (_dir, mut shell) = with_own_ends()?;
    let scenario = shell.scenario().map(str::to_owned).ok_or("a scenario")?;
    let mut own = plain_event("own", "Own plan", after_start_of("own"));
    put(&mut own, "end", until_edge_of("own", "Start"));
    let args = json!({ "household": UK, "scope": "scenario", "scenario": scenario, "event": own });
    shell.command(events::UPDATE_EVENT, args)?;
    a_cycle(&shell)
}

#[test]
fn every_way_the_editor_offers_to_date_an_event_from_itself_is_not_a_cycle() -> Got<()> {
    let own = EventKey { scope: EventScope::Scenario, id: "own".to_owned() };
    let shared = EventKey { scope: EventScope::Household, id: "move".to_owned() };
    assert!(!a_cycle(&with_own_ends()?.1)?, "the events are dated with no cycle");
    assert!(started_from_itself()?, "the core finds the cycle of a start from itself");
    assert!(dated_from_itself(&own, Point::Start, EventEdge::Start).is_err(), "which the task refuses");
    let points = [(Point::Start, "Starts"), (Point::End, "Ends: point")];
    let here = [(Point::StartHere, "Starts in this plan"), (Point::EndHere, "Ends in this plan: point")];
    for (key, name, here) in [(&own, "Own plan", &[][..]), (&shared, "Move abroad", &here[..])] {
        let (_dir, shell) = with_own_ends()?;
        let mut window = task_window(shell, &key.id)?;
        let mut offered = offered_from_itself(&mut window, name, &points)?;
        if !here.is_empty() {
            let (_dir, shell) = with_own_ends()?;
            let mut window = over_window(shell, &key.id)?;
            offered.extend(offered_from_itself(&mut window, name, here)?);
        }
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
    // Moved from the hub's line on the event shown (#510): the hub's "About this chart" says it of the event, which has
    // no date in the plan, and its count line, outside the fold, counts it.
    let lined = |window: &Fixture| {
        labels(window).iter().any(|l| l.starts_with("Move abroad is dated from Long trip, switched off in"))
    };
    let (_dir, shell) = with_anchors(false)?;
    let window = hub_on(shell)?;
    assert!(lined(&window), "the move starts from the trip, switched off here: {:?}", labels(&window));
    // The plan's own event dated from the move has no date either, through it (#528 review): both are counted.
    let through =
        labels(&window).iter().any(|l| l.starts_with("Own plan is dated from Move abroad, which has no date"));
    assert!(through, "the plan's own event dated from the move: {:?}", labels(&window));
    let counted = labels(&window).iter().any(|l| l.starts_with("2 events with no date within the plan and"));
    assert!(counted, "and the line outside the fold counts them: {:?}", labels(&window));
    let (_dir, shell) = with_own_ends()?;
    let window = hub_on(shell)?;
    assert!(!lined(&window), "the scenario moves it to start from the visit: {:?}", labels(&window));
    // The task that changes it in this plan says so too, where "Happens in this plan" or "Reset" can bring it back (#507).
    let (_dir, shell) = with_anchors(false)?;
    assert!(said(&over_window(shell, "move")?), "the task: the move starts from the trip, switched off here");
    let (_dir, shell) = with_own_ends()?;
    assert!(!said(&over_window(shell, "move")?), "the task: the plan moves it to start from the visit");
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
    let mut window = task_screen(&shell, "own")?;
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
    save_by_keyboard(&mut window)?;
    let mut model = EventsModel::default();
    let mut shell = shell.borrow_mut();
    model.refresh(&mut shell);
    let own = EventKey { scope: EventScope::Scenario, id: "own".to_owned() };
    let end = model.editable_of(&own).and_then(|e| e.end.clone());
    let own_start = Boundary::Event { id: "own".to_owned(), edge: EventEdge::Start, offset_months: 12 };
    assert_eq!(end, Some(EventEndData::Until(own_start)), "it follows its own start, not its own end");
    assert!(!a_cycle(&shell)?, "and the core finds no cycle");
    Ok(())
}

#[test]
fn an_end_a_file_sets_to_its_own_end_is_named_and_said() -> Got<()> {
    let (_dir, shell) = with_own_end(until_edge_of("own", "End"))?;
    let window = task_window(shell, "own")?;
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
        let mut window = task_window(shell, id)?;
        assert_eq!(value_shown(&window, "Starts: event")?, "Gap year", "{id} starts from the gap year");
        let edges = offered_by(&mut window, "Starts: from")?;
        assert!(edges.contains(&"Its start".to_owned()), "{id} is offered its start: {edges:?}");
        assert!(!edges.contains(&"Its end".to_owned()), "{id} is not offered the end it lacks: {edges:?}");
        let (_dir, mut shell) = with_open_event("Start", false)?;
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        let key = EventKey { scope, id: id.to_owned() };
        assert!(
            start_after(&mut model, &mut shell, &key, "gap", false)?,
            "{id} from its start is taken: {:?}",
            model.problem()
        );
        assert!(projects(&shell)?, "and projects");
    }
    // An event with an end is still offered its end.
    let (_dir, shell) = with_own_ends()?;
    let mut window = task_window(shell, "move")?;
    let edges = offered_by(&mut window, "Starts: from")?;
    assert!(edges.contains(&"Its end".to_owned()), "the trip, which ends, is offered its end: {edges:?}");
    // Given an end in the scenario, the gap year's end is offered there, but not to a shared event, which other
    // scenarios date.
    for (id, ended) in [("own", true), ("move", false)] {
        let (_dir, shell) = with_open_event("Start", true)?;
        let mut window = task_window(shell, id)?;
        let edges = offered_by(&mut window, "Starts: from")?;
        assert_eq!(edges.contains(&"Its end".to_owned()), ended, "{id} is offered the end: {edges:?}");
    }
    Ok(())
}

#[test]
fn a_start_a_file_sets_to_the_end_of_an_event_with_no_end_is_named_and_said() -> Got<()> {
    let (_dir, shell) = with_open_event("End", false)?;
    let window = task_window(shell, "own")?;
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
    let mut window = task_screen(&shell, "own")?;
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
    save_by_keyboard(&mut window)?;
    let mut model = EventsModel::default();
    let mut shell = shell.borrow_mut();
    model.refresh(&mut shell);
    let own = EventKey { scope: EventScope::Scenario, id: "own".to_owned() };
    let start = model.editable_of(&own).map(|e| e.start.clone());
    let gap_start = Boundary::Event { id: "gap".to_owned(), edge: EventEdge::Start, offset_months: 0 };
    assert_eq!(start, Some(gap_start), "it follows the gap year's start, not the end it lacks");
    assert!(projects(&shell)?, "and the core can date it");
    Ok(())
}
