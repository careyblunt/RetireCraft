//! The Timeline and the Events screen: their view models run headless over the England sample (docs/07 §11.7 C11), the
//! typed results they read (C2), and what a keyboard and a screen reader reach in them (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, tab_to, uk_household, uk_shell};
use crate::events::{SAVE, TILE, add_new, confirm, edit, press, task_on};
use crate::override_task::{OVER_TILE, over_confirm, over_edit, over_on, run};
use crate::overview::{expanded, open_fold};
use crate::uk::measured_window;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, call, events, households, queries};
use retirecraft_ui::format::month_text;
use retirecraft_ui::screens::data::{
    Boundary, EffectData, EventEndData, EventOverrideData, EventScope, EventsResult, MilestonesResult, TimelineResult,
    Who,
};
use retirecraft_ui::screens::event_task::EffectSlot;
use retirecraft_ui::screens::events::{EffectDraft, EventKey, EventsIntent, EventsModel, NewEffect};
use retirecraft_ui::screens::events_view::EventsScreen;
use retirecraft_ui::screens::override_task::OverrideIntent;
use retirecraft_ui::screens::timeline::{MarkKind, TimelineModel, axis_time};
use retirecraft_ui::sentences::{Context, Raised, sentence};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The England sample's first person.
const ELLIS: &str = "ellis";

/// A shared event about Ellis from the plan's start: spending of `amount` a year for two years.
fn spending(id: &str, amount: f64) -> Value {
    json!({
        "id": id, "name": "Course fees", "category": "Education", "about": { "Person": ELLIS }, "start": "PlanStart",
        "end": { "For": { "months": 24 } },
        "effects": [{ "Flow": {
            "direction": "Expense", "annual_amount": amount, "growth": { "Inflation": { "floor": null, "cap": null } },
            "class": "Essential", "character": "Earnings", "counterparty": null,
        } }],
        "note": "",
    })
}

fn events_model(shell: &mut ShellModel) -> EventsModel {
    let mut model = EventsModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

fn timeline_model(shell: &mut ShellModel) -> TimelineModel {
    let mut model = TimelineModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// Adds a shared spending event through the task, about Ellis, from Ellis's age `age`, for two years.
fn add_shared(model: &mut EventsModel, shell: &mut ShellModel, name: &str, age: u8, amount: f64) -> Got<String> {
    model.apply(shell, EventsIntent::OpenTask(None));
    let mut spending = EffectDraft::new(NewEffect::Spending);
    spending.amount = Some(amount);
    add_new(model, shell, spending)?;
    edit(model, shell, |d| {
        d.name = name.to_owned();
        d.about = Some(Who::Person(ELLIS.to_owned()));
        d.start = Boundary::AtAge(Who::Person(ELLIS.to_owned()), age);
        d.end = Some(EventEndData::For { months: 24 });
    })?;
    confirm(model, shell)?;
    let added = model.rows().iter().find(|r| r.event.name == name).ok_or("the new event is listed")?;
    Ok(added.event.id.clone())
}

/// The yearly amount of the first effect of event `id` as the current scenario has it, in scope `scope`.
fn amount_in(model: &EventsModel, scope: EventScope, id: &str) -> Option<f64> {
    let row = model.row(&EventKey { scope, id: id.to_owned() })?;
    match row.event.effects.first()? {
        EffectData::Flow { annual_amount, .. } => Some(*annual_amount),
        _ => None,
    }
}

/// Switches the shell to the scenario after the current one.
fn other_scenario(shell: &mut ShellModel) -> Got<()> {
    let current = shell.scenario().map(str::to_owned);
    let other = shell.scenarios().iter().find(|s| Some(&s.id) != current.as_ref()).ok_or("a second scenario")?;
    let id = other.id.clone();
    shell.apply(Intent::SelectScenario(id.clone()));
    if shell.scenario() == Some(id.as_str()) { Ok(()) } else { Err("the scenario did not switch".into()) }
}

/// The start of the first event mark on the timeline, in its lane.
fn event_start(model: &TimelineModel, id: &str) -> Option<Month> {
    model.lanes().iter().flat_map(|l| &l.marks).find(|m| m.kind == MarkKind::Event(id.to_owned())).map(|m| m.start)
}

#[test]
fn events_the_timeline_and_milestones_read_as_the_screens_typed_results() {
    let session = Session::without_store();
    session
        .hold(serde_json::from_value(uk_household().expect("the UK household")).expect("a household"))
        .expect("held");
    let added = call(
        &session,
        events::ADD_EVENT,
        json!({ "household": UK, "scope": "household", "event": spending("fees", 9000.0) }),
    );
    assert!(added.is_ok(), "{added:?}");
    let listed = call(&session, events::LIST_EVENTS, json!({ "household": UK })).expect("list_events");
    let typed = read::<EventsResult>(listed.clone()).expect("list_events reads as EventsResult");
    assert_eq!(typed.events.len(), 1);
    // The mirror loses nothing: the event written back is the event read.
    let written = serde_json::to_value(&typed.events[0].event).expect("written");
    assert_eq!(Some(&written), listed.pointer("/events/0/event"));

    let of = json!({ "household": UK, "scenario": "retire-at-60" });
    let timeline = call(&session, queries::LIST_TIMELINE, of.clone()).and_then(read::<TimelineResult>);
    let timeline = timeline.expect("list_timeline reads as TimelineResult");
    assert!(timeline.start < timeline.end && timeline.events.contains_key("fees"));
    let milestones = call(&session, queries::LIST_MILESTONES, of).and_then(read::<MilestonesResult>);
    let milestones = milestones.expect("list_milestones reads as MilestonesResult").milestones;
    assert!(!milestones.is_empty(), "the pack sets milestones for the sample's people");
}

#[test]
fn each_person_has_a_lane_from_the_plan_start_to_their_death_with_their_retirement_and_milestones() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = timeline_model(&mut shell);
    let (start, end) = model.span().expect("a span");
    let people = model.lanes().iter().filter(|l| matches!(l.who, Some(Who::Person(_)))).count();
    assert_eq!(people, 2, "a lane for each of the sample's two people");
    for (i, lane) in model.lanes().iter().enumerate().take(people) {
        let first = |kind: MarkKind| lane.marks.iter().find(|m| m.kind == kind).map(|m| m.start);
        let retires = first(MarkKind::Retirement).expect("a retirement");
        let dies = first(MarkKind::Death).expect("a death");
        assert!(start <= retires && retires < dies && dies < end, "{lane:?}");
        assert!(model.age(i, retires) < model.age(i, dies), "older at death than at retirement");
        assert!(lane.marks.iter().any(|m| m.kind == MarkKind::Milestone), "the pack's milestones: {lane:?}");
        assert!(lane.marks.iter().any(|m| m.kind == MarkKind::Entitlement), "an entitlement starts: {lane:?}");
        assert!(lane.marks.iter().all(|m| start <= m.start && m.start <= dies), "the lane runs from today to death");
    }
    let entries = model.entries();
    assert!(entries.windows(2).all(|w| w[0].mark.start <= w[1].mark.start), "the entries run in date order");
}

#[test]
fn an_event_added_in_the_editor_is_a_bar_in_its_persons_lane_at_the_age_it_starts() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut events = events_model(&mut shell);
    let id = add_shared(&mut events, &mut shell, "Course fees", 62, 5_000.0).expect("the event is added");
    assert!(events.take_said().iter().any(|s| s.contains("Course fees")), "the addition is announced");
    assert!(shell.unsaved());
    let timeline = timeline_model(&mut shell);
    let lane = timeline.lanes().iter().position(|l| l.who == Some(Who::Person(ELLIS.to_owned())));
    let lane = lane.expect("Ellis's lane");
    let mark = timeline.lanes()[lane].marks.iter().find(|m| m.kind == MarkKind::Event(id.clone()));
    let mark = mark.expect("the event is in Ellis's lane");
    assert!(mark.end.is_some_and(|end| end > mark.start), "it lasts, so it is a bar");
    assert_eq!(timeline.age(lane, mark.start), Some(62), "it starts at the age it was anchored to");
}

#[test]
fn removing_an_event_previews_first_and_only_the_confirm_removes_it() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = events_model(&mut shell);
    let id = add_shared(&mut model, &mut shell, "Course fees", 62, 5_000.0).expect("the event is added");
    let generation = shell.generation();
    let key = EventKey { scope: EventScope::Household, id };
    task_on(&mut model, &mut shell, &key).expect("the task opens on it");
    model.apply(&mut shell, EventsIntent::AskRemove);
    assert!(model.removal().is_some_and(|r| r.name == "Course fees"), "the preview is shown");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, EventsIntent::ConfirmRemove);
    model.refresh(&mut shell);
    assert!(model.rows().is_empty() && model.shared().is_empty(), "the confirm removes it");
    assert!(model.event_task().is_none(), "and closes the task on it");
}

#[test]
fn a_scenario_override_changes_only_that_scenario() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = events_model(&mut shell);
    let id = add_shared(&mut model, &mut shell, "Course fees", 62, 6_000.0).expect("the event is added");
    let before = event_start(&timeline_model(&mut shell), &id).expect("on the timeline");
    let over = EventOverrideData {
        start: Some(Boundary::AtAge(Who::Person(ELLIS.to_owned()), 64)),
        scale: Some(0.5),
        ..EventOverrideData::default()
    };
    // Through the task "Change a shared event in this plan" (#507), which saves it with one confirm.
    over_on(&mut model, &mut shell, &id).expect("the task opens on it");
    over_edit(&mut model, &mut shell, |d| *d = over).expect("the draft");
    over_confirm(&mut model, &mut shell).expect("the change is saved");
    assert!(model.problem().is_none(), "{:?}", model.problem());
    let shown = model.row(&EventKey { scope: EventScope::Household, id: id.clone() }).expect("listed");
    assert!(shown.overridden);
    assert!(amount_in(&model, EventScope::Household, &id).is_some_and(|a| a < 6_000.0), "scaled down here");
    let stored = spending_effects(&model, &id);
    assert!(
        matches!(stored.first(), Some(EffectData::Flow { annual_amount, .. }) if *annual_amount == 6_000.0),
        "the shared event as stored is as it was: {stored:?}"
    );
    let moved = event_start(&timeline_model(&mut shell), &id).expect("on the timeline");
    assert!(moved > before, "the start moved later in this scenario");

    other_scenario(&mut shell).expect("the other scenario");
    model.refresh(&mut shell);
    let there = model.row(&EventKey { scope: EventScope::Household, id: id.clone() }).expect("listed");
    assert!(!there.overridden, "the other scenario has no override");
    assert_eq!(amount_in(&model, EventScope::Household, &id), Some(6_000.0), "nor the scaled amount");
    let elsewhere = event_start(&timeline_model(&mut shell), &id).expect("on the timeline");
    assert_eq!(elsewhere, before, "nor the moved start");
}

/// The effects of the shared event `id` as stored.
fn spending_effects(model: &EventsModel, id: &str) -> Vec<EffectData> {
    model.shared().iter().find(|e| e.id == id).map(|e| e.effects.clone()).unwrap_or_default()
}

#[test]
fn detach_makes_a_scenario_copy_that_later_shared_edits_do_not_change() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = events_model(&mut shell);
    let id = add_shared(&mut model, &mut shell, "Course fees", 62, 6_000.0).expect("the event is added");
    // Through the task "Change a shared event in this plan" (#507).
    over_on(&mut model, &mut shell, &id).expect("the task opens on it");
    run(&mut model, &mut shell, OverrideIntent::Detach).expect("the event is made the plan's own");
    assert!(model.problem().is_none(), "{:?}", model.problem());
    model.refresh(&mut shell);
    let own = EventKey { scope: EventScope::Scenario, id: id.clone() };
    let shared = EventKey { scope: EventScope::Household, id: id.clone() };
    assert!(model.row(&own).is_some_and(|r| r.enabled), "the copy is on in this plan");
    assert!(model.row(&shared).is_some_and(|r| !r.enabled), "the shared one is switched off here");
    let copied = amount_in(&model, EventScope::Scenario, &id);

    // A later change to the shared event, through the task.
    task_on(&mut model, &mut shell, &shared).expect("the task opens on the shared event");
    edit(&mut model, &mut shell, |d| {
        if let Some(EffectSlot::Set(EffectData::Flow { annual_amount, .. })) =
            d.effects.first_mut().map(|e| &mut e.effect)
        {
            *annual_amount = 9_000.0;
        }
    })
    .expect("the draft");
    confirm(&mut model, &mut shell).expect("the change is saved");
    assert_eq!(amount_in(&model, EventScope::Scenario, &id), copied, "the copy keeps what it had");
    assert!(copied.is_some_and(|a| a < 9_000.0));
    // Opened from the Timeline, the event is the plan's copy, not the shared one it switches off.
    assert!(model.open(&mut shell, &id), "the event opens");
    let chosen = model.event_task().and_then(|t| t.which.clone());
    assert_eq!(chosen.map(|k| k.scope), Some(EventScope::Scenario), "the copy is chosen");

    other_scenario(&mut shell).expect("the other scenario");
    model.refresh(&mut shell);
    assert_eq!(amount_in(&model, EventScope::Household, &id), Some(9_000.0), "the other scenario has the change");
    assert!(model.row(&own).is_none(), "and no copy");
}

#[test]
fn in_the_what_if_mode_an_event_edit_the_copy_refuses_is_not_held() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    shell.apply(Intent::SetWhatIf(true));
    let mut model = events_model(&mut shell);
    add_shared(&mut model, &mut shell, "Course fees", 62, 5_000.0).expect("the event is added");
    assert_eq!(shell.what_if_edits().len(), 1, "the addition is held");
    assert!(!shell.unsaved());
    assert!(!model.shared().is_empty(), "the screen shows the held edit");

    let key = model.rows().iter().find(|r| r.event.name == "Course fees").map(EventKey::of).expect("the event added");
    task_on(&mut model, &mut shell, &key).expect("the task opens on it");
    let nobody = Some(Who::Person("nobody".to_owned()));
    edit(&mut model, &mut shell, |d| d.about = nobody.clone()).expect("the draft");
    model.take_said();
    shell.take_toasts();
    assert!(confirm(&mut model, &mut shell).is_err(), "the confirm is refused");
    assert_eq!(shell.what_if_edits().len(), 1, "the refused edit is not held");
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts[0].kind == ToastKind::Error, "toasted once: {toasts:?}");
    let task = model.event_task().cloned().expect("the task stays open");
    assert!(model.problem().is_some(), "the screen says why");
    assert!(model.take_said().is_empty(), "nothing is announced as done");
    assert_eq!(task.draft.about, nobody, "and the task keeps what was typed");
}

#[test]
fn a_new_event_without_what_it_needs_is_not_added_and_the_screen_says_why() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = events_model(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    let mut income = EffectDraft::new(NewEffect::Income);
    income.amount = Some(12_000.0);
    add_new(&mut model, &mut shell, income).expect("the effect is added to the draft");
    // An amount each year with no end.
    edit(&mut model, &mut shell, |d| d.name = "Part-time work".to_owned()).expect("the draft");
    assert!(confirm(&mut model, &mut shell).is_err(), "the task stays open");
    let problem = model.event_task().and_then(|t| t.problem.clone());
    assert!(problem.is_some(), "and says why: {problem:?}");
    assert!(!shell.unsaved(), "nothing was added");
}

/// The shell over the England sample with a shared event about Ellis from the plan's start, showing `view`, in a window
/// drawn for a few frames.
fn window(view: View) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_of(view, &[spending("fees", 9000.0)])
}

/// The shell over the England sample with the shared events `events` added, showing `view`, in a window drawn for a
/// few frames. The toasts so far are taken unshown: an open toast takes Escape first.
fn window_of(view: View, events: &[Value]) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    for event in events {
        model.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    }
    model.apply(Intent::Show(view));
    model.take_toasts();
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, fixture, shell))
}

/// The names of the window's buttons, toggles and fields, which a screen reader tells apart by name.
fn control_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let roles = [AccessRole::Button, AccessRole::TextInput, AccessRole::ComboBox, AccessRole::Slider];
    roles
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

fn no_duplicates(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    names.iter().filter(|n| !seen.insert(n.as_str())).cloned().collect()
}

#[test]
fn the_timeline_names_its_chart_reads_out_each_entry_and_opens_an_event_in_the_editor() {
    let (_dir, mut window, shell) = window(View::Timeline).expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let tree = window.tree();
    let images: Vec<String> = tree
        .with_role(Role::Node(AccessRole::Image))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect();
    assert!(
        images.iter().any(|n| n.starts_with("Timeline of Retire at 60")),
        "the chart is named by its summary: {images:?}"
    );
    assert_eq!(no_duplicates(&control_names(&window)), Vec::<String>::new(), "no two controls share a name");

    // Each entry is a mark the keyboard reaches, named by what it is first; the focus puts the readout on it.
    let reached = tab_to(&mut window, "Course fees");
    assert!(focused_name(&window).starts_with("Course fees"), "Tab reaches the first mark: {reached:?}");
    assert!(label_names(&window).iter().any(|l| l.contains(": Course fees")), "the readout is on it");
    let before = focused_name(&window);
    window.key(Key::ArrowRight, Modifiers::NONE).idle(3);
    assert_ne!(focused_name(&window), before, "an arrow key moves the focus to the next mark");
    assert!(
        !label_names(&window).iter().any(|l| l.contains(": Course fees")),
        "and the readout with it: {:?}",
        label_names(&window)
    );
    window.key(Key::ArrowLeft, Modifiers::NONE).idle(3);
    assert_eq!(focused_name(&window), before, "and back");

    let reached = tab_to(&mut window, "Open Course fees on Events");
    assert!(focused_name(&window).starts_with("Open Course fees"), "Tab reaches Open: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::Events, "the Events screen is shown");
    // #510: Open opens the event's task with it chosen, the tile's task for spending each year it does just that.
    let heading = "Events: add a period of extra spending";
    assert_eq!(focused_name(&window), heading, "the task opens on it, its heading focused");
    assert!(headings(&window).iter().any(|h| h == "Course fees"), "with the event chosen: {:?}", headings(&window));
    assert!(window.by_label(SAVE).is_some(), "an event chosen saves its changes");
}

/// The names of the window's labels: the screen's texts.
fn label_names(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Label))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// Opens "About this timeline" as a user does, through its disclosure.
fn open_about(window: &mut Fixture) {
    open_fold(window, ABOUT);
}

/// The fold under the timeline.
const ABOUT: &str = "About this timeline";

/// The names of the window's headings.
fn headings(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Heading))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// Moved from #510: with two events, Open on the second's mark picks the second, not the first.
#[test]
fn the_timeline_opens_the_event_whose_mark_was_chosen_when_there_are_two() -> Got<()> {
    let mut gap = spending("gap", 3_000.0);
    gap["name"] = json!("Gap year");
    let (_dir, mut window, shell) = window_of(View::Timeline, &[spending("fees", 9000.0), gap])?;
    // The readout's Open is for the entry it shows: put the focus on the second event's mark.
    tab_to(&mut window, "Course fees");
    window.key(Key::ArrowRight, Modifiers::NONE).idle(3);
    assert!(focused_name(&window).starts_with("Gap year"), "an arrow key reaches the second event's mark");
    let reached = tab_to(&mut window, "Open Gap year on Events");
    assert!(focused_name(&window).starts_with("Open Gap year"), "Tab reaches its Open: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::Events, "the Events screen is shown");
    // #510: its own task opens with it chosen, its fields titled with its name, not the first event's.
    let shown = headings(&window);
    assert!(shown.iter().any(|h| h == "Gap year"), "the second event is chosen: {shown:?}");
    assert!(!shown.iter().any(|h| h == "Course fees"), "not the first: {shown:?}");
    assert!(window.by_label(SAVE).is_some(), "an event chosen saves its changes");
    Ok(())
}

#[test]
fn the_event_task_asks_the_removal_question_twice_and_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Events)?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert!(window.by_label(TILE).is_some() && window.by_label(OVER_TILE).is_some());
    assert_eq!(no_duplicates(&control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    // The plan's change to the shared event, once the hub's, is its own task (#507): no name twice there either.
    press(&mut window, OVER_TILE)?;
    assert!(window.by_label("Reset to the shared event").is_none(), "nothing to reset in a plan that changes nothing");
    assert!(window.by_label("Make this plan's own").is_some(), "the task is open on the event");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the plan's task too");
    assert_eq!(no_duplicates(&control_names(&window)), Vec::<String>::new(), "nor in the plan's task");
    press(&mut window, "Cancel")?;
    press(&mut window, TILE)?;
    press(&mut window, "Course fees")?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
    assert_eq!(no_duplicates(&control_names(&window)), Vec::<String>::new(), "nor in the open task");

    let reached = tab_to(&mut window, "Remove the event");
    assert!(focused_name(&window).starts_with("Remove the event"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps the event and closes the question");
    assert!(focused_name(&window).starts_with("Remove the event"), "after Escape: {}", focused_name(&window));
    assert!(window.by_label(SAVE).is_some(), "and leaves the task open");

    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let keep = window.by_label("Keep it");
    assert!(keep.is_some(), "the question is asked again");
    if let Some(keep) = keep {
        window.click(&keep).idle(4);
    }
    assert!(window.by_label("Keep it").is_none(), "Keep it closes the question");
    assert!(focused_name(&window).starts_with("Remove the event"), "after Keep it: {}", focused_name(&window));
    let events = call(shell.borrow().model.session(), events::LIST_EVENTS, json!({ "household": UK }));
    let left = events.ok().and_then(|e| e.get("events").and_then(Value::as_array).map(Vec::len));
    assert_eq!(left, Some(1), "nothing was removed");
    Ok(())
}

#[test]
fn the_event_task_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = EventsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, TILE, "Events: add or change an event");
    Ok(())
}

#[test]
fn the_keyboard_opens_the_event_task_and_cancel_gives_the_focus_back() {
    let (_dir, mut window, _shell) = window(View::Events).expect("the window opens");
    let reached = tab_to(&mut window, TILE);
    assert!(focused_name(&window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Add the event").is_some(), "Enter opens the task on a new event");
    assert!(
        focused_name(&window).starts_with("Events: add or change an event"),
        "the focus is on the task's heading: {}",
        focused_name(&window)
    );
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the open task too");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the event").is_none(), "Cancel closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back: {}", focused_name(&window));
}

#[test]
fn adding_an_event_with_no_name_is_announced_as_well_as_shown() {
    let (_dir, mut window, _shell) = window(View::Events).expect("the window opens");
    tab_to(&mut window, TILE);
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let reached = tab_to(&mut window, "Add the event");
    assert!(focused_name(&window).starts_with("Add the event"), "Tab reaches Add: {reached:?}");
    take_output(window.ctx());
    window.key(Key::Enter, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(window.by_label("Add the event").is_some(), "the task stays open");
    assert!(said.iter().any(|s| s.contains("Give the event a name")), "the problem is announced: {said:?}");
}

#[test]
fn an_event_that_lasts_36_months_from_2028_03_reads_as_ending_in_2031_02() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut events = events_model(&mut shell);
    events.apply(&mut shell, EventsIntent::OpenTask(None));
    edit(&mut events, &mut shell, |d| {
        d.name = "Part-time work".to_owned();
        d.start = Boundary::Date(Month { year: 2028, month: 3 });
        d.end = Some(EventEndData::For { months: 36 });
    })
    .expect("the draft");
    confirm(&mut events, &mut shell).expect("the event is added");
    let timeline = timeline_model(&mut shell);
    let entries = timeline.entries();
    let placed = entries.iter().find(|p| p.mark.label == "Part-time work").expect("on the timeline");
    assert_eq!(placed.mark.last(), Some(Month { year: 2031, month: 2 }), "its last month");
    let text = timeline.entry_text(placed);
    let (first, last) = (month_text(Month { year: 2028, month: 3 }), month_text(Month { year: 2031, month: 2 }));
    assert!(
        text.starts_with(&first) && text.contains(&last),
        "from its first month to its last, as the region writes them: {text}"
    );
}

#[test]
fn the_timeline_says_its_warnings_in_the_catalogue_s_sentences_and_never_the_codes() -> Got<()> {
    let session = Session::without_store();
    session.hold(serde_json::from_value(uk_household()?)?)?;
    let of = json!({ "household": UK, "scenario": "retire-at-60" });
    let timeline = call(&session, queries::LIST_TIMELINE, of).and_then(read::<TimelineResult>)?;
    let code = "uk.gia_yield_not_entered";
    let warning = timeline.warnings.iter().find(|w| w.code == code).ok_or("the England sample's GIA has no yields")?;
    let data = warning.data.clone().unwrap_or(Value::Null);
    // The texts come from the core and the pack, read through ops as the shell reads them (#110).
    let context = Context { texts: retirecraft_ui::sentences::read_texts(&session, "uk"), ..Context::default() };
    let raised = Raised { code, data: &data, account: None, context: &context };
    let expected = sentence(&raised).ok_or("the pack has a text for it")?;

    let (_dir, mut window, _shell) = window(View::Timeline)?;
    open_about(&mut window);
    let labels = label_names(&window);
    let shown = labels.iter().any(|l| l.contains(&expected));
    assert!(shown, "the warning says the catalogue's sentence {expected:?}: {labels:?}");
    assert!(labels.iter().all(|l| !l.contains(code)), "the code is not shown: {labels:?}");
    Ok(())
}

#[test]
fn no_timeline_warning_on_the_scotland_sample_is_said_as_its_code_or_its_code_in_words() -> Got<()> {
    let id = retirecraft_ops::sample::UK_SCOTLAND_SINGLE;
    let session = Session::without_store();
    session.hold(retirecraft_ops::sample::household_of(id)?)?;
    let of = json!({ "household": id, "scenario": "retire-at-63" });
    let timeline = call(&session, queries::LIST_TIMELINE, of).and_then(read::<TimelineResult>)?;
    let codes: Vec<&str> = timeline.warnings.iter().map(|w| w.code.as_str()).collect();
    // The case the review found: a sentence with a tax year, which a screen's context lacked, was said as the code.
    assert!(codes.contains(&"uk.scottish_bands_not_published"), "the sample warns of it: {codes:?}");

    let (_dir, mut model) = crate::accounts::sample_shell(id)?;
    model.apply(Intent::Show(View::Timeline));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    open_about(&mut window);
    let labels = label_names(&window);
    for warning in &timeline.warnings {
        assert!(
            labels.iter().any(|l| l.contains(&warning.message)),
            "{} is said in its text {:?}: {labels:?}",
            warning.code,
            warning.message
        );
    }
    for code in codes {
        let in_words = code.replace('_', " ");
        assert!(labels.iter().all(|l| !l.contains(&in_words)), "{code} is not said as its code in words: {labels:?}");
        assert!(labels.iter().all(|l| !l.contains(code)), "{code} is said in words, not as its code: {labels:?}");
    }
    Ok(())
}

/// The pattern lines (as segments) in the timeline's picture, drawn with patterns as `on` sets them.
fn timeline_lines(on: bool) -> Got<usize> {
    // A bar in Ellis's lane, the first, and one in the household's own lane after it.
    let mut shared = spending("upkeep", 3000.0);
    if let Some(about) = shared.get_mut("about") {
        *about = Value::Null;
    }
    let (_dir, mut window, _) = window_of(View::Timeline, &[spending("fees", 9000.0), shared])?;
    window.root_value(retirecraft_ui::chart::ChartPatterns(on));
    window.idle(4);
    let pictures = crate::chart_view::rects_of(&mut window, AccessRole::Image, &|_| true);
    assert!(!pictures.is_empty(), "the timeline is drawn");
    Ok(crate::chart_view::segments_in(&mut window, &|r| pictures.iter().any(|p| p.expand(1.0).contains_rect(r))))
}

/// The timeline's bars carry their fill patterns only with "Patterns on charts" on (#556).
#[test]
fn the_timeline_draws_fill_patterns_only_with_the_setting_on() -> Got<()> {
    let (off, on) = (timeline_lines(false)?, timeline_lines(true)?);
    assert!(on > off, "the lanes are hatched with the setting on: {off} → {on}");
    Ok(())
}

#[test]
fn no_warning_the_us_sample_raises_is_drawn_as_its_code_on_the_overview_or_the_timeline() -> Got<()> {
    let id = retirecraft_ops::sample::US_ILLINOIS_COUPLE;
    let roth = "us.roth_five_year_periods_assumed_met";
    let mut seen = Vec::new();
    for view in [View::Overview, View::Timeline] {
        let (_dir, mut model) = crate::accounts::sample_shell(id)?;
        model.apply(Intent::Show(View::Timeline));
        model.apply(Intent::Show(view));
        let shell = Rc::new(RefCell::new(Shell::new(model)));
        let shown = shell.clone();
        let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
        window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(6);
        if view == View::Timeline {
            open_about(&mut window);
        }
        let labels = label_names(&window);
        seen.push(labels.iter().any(|l| l.contains("Roth five-year periods")));
        assert!(labels.iter().all(|l| !l.contains("code us.") && !l.contains(roth)), "{view:?}: {labels:?}");
    }
    assert!(seen.contains(&true), "a warning about the Roth conversion's five-year periods is drawn: {seen:?}");
    Ok(())
}

/// Every name in the window, and the top of what bears it.
fn named_tops(window: &mut Fixture) -> Vec<(String, f32)> {
    let tree = window.tree();
    let keys = tree.keys();
    keys.into_iter()
        .filter_map(|k| Some((tree.name_of(k)?.to_owned(), k)))
        .filter_map(|(name, k)| window.target(k).map(|t| (name, t.rect.top())))
        .collect()
}

#[test]
fn the_warnings_sit_under_the_chart_in_a_fold_closed_until_the_user_opens_it_with_their_count_outside() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Timeline)?;
    let said = label_names(&window).into_iter().find(|l| l.contains("see About this timeline"));
    let said = said.expect("the England sample's timeline warns of something, and a line counts it");
    let expected: usize = said.split_whitespace().next().and_then(|n| n.parse().ok()).expect("it starts with a count");
    assert!(expected > 0, "{said}");
    assert_eq!(expanded(&window, ABOUT), Some(false), "the fold starts closed, though the run warns");
    let tops = named_tops(&mut window);
    let top_of = |start: &str| tops.iter().filter(|(n, _)| n.starts_with(start)).map(|(_, y)| *y).reduce(f32::min);
    let chart = top_of("Timeline of Retire at 60").expect("the chart is on the screen");
    let count = top_of(&format!("{expected} warning")).expect("a line counts the warnings outside the fold");
    let fold = top_of(ABOUT).expect("the fold");
    assert!(chart < count && count <= fold, "chart {chart}, count {count}, fold {fold}");
    assert!(
        label_names(&window).iter().any(|l| l.contains("see About this timeline")),
        "the count points to the fold: {:?}",
        label_names(&window)
    );
    // The warnings themselves are in the fold: not on the screen until it is opened.
    let sentence = |window: &Fixture| label_names(window).iter().any(|l| l.contains("Gilt") || l.contains("yield"));
    assert!(!sentence(&window), "while it is closed the warnings are not on the screen");
    window.idle(8);
    assert_eq!(expanded(&window, ABOUT), Some(false), "nothing opens it by itself");
    open_about(&mut window);
    assert!(sentence(&window), "the warning is said in the fold");
    // No raw code line.
    assert!(label_names(&window).iter().all(|l| !l.contains("code uk.")), "{:?}", label_names(&window));
    Ok(())
}

/// The number the timeline's count line starts with, if it is on the screen.
fn warning_count(window: &Fixture) -> Option<usize> {
    let line = label_names(window).into_iter().find(|l| l.contains("see About this timeline"))?;
    line.split_whitespace().next()?.parse().ok()
}

#[test]
fn a_change_in_the_warnings_is_announced_with_the_count_and_never_opens_the_fold() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Timeline)?;
    let before = warning_count(&window).ok_or("the sample's timeline warns, and a line counts it")?;
    assert_eq!(expanded(&window, ABOUT), Some(false));
    take_output(window.ctx());
    // Leaving inflation out of the plan's assumptions adds a warning to the timeline's.
    {
        let model = &mut shell.borrow_mut().model;
        let got = call(model.session(), households::GET_HOUSEHOLD, json!({ "household": UK }))?;
        let id = model.scenario().ok_or("a scenario")?.to_owned();
        let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
        let mut assumptions = scenarios
            .iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str()))
            .and_then(|s| s.get("assumptions").cloned())
            .ok_or("the plan's assumptions")?;
        *assumptions.pointer_mut("/inflation").ok_or("inflation")? = Value::Null;
        model.command(
            retirecraft_ops::scenarios::SET_ASSUMPTIONS,
            json!({ "household": UK, "scenario": id, "assumptions": assumptions }),
        )?;
    }
    let mut said = Vec::new();
    for _ in 0..6 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    let after = warning_count(&window).ok_or("the count line is still there")?;
    assert!(after > before, "the warnings changed: {before} then {after}");
    assert!(
        said.iter().any(|s| s.contains(&format!("{after} warnings")) && s.contains("About this timeline")),
        "the count line is announced: {said:?}"
    );
    assert_eq!(expanded(&window, ABOUT), Some(false), "the fold stays closed whatever changed");
    Ok(())
}

#[test]
fn the_timeline_has_no_not_built_yet_text_and_one_link_to_events_in_place_of_the_add_button() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Timeline)?;
    open_about(&mut window);
    let names: Vec<String> = named_tops(&mut window).into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().all(|n| !n.contains("not built yet")), "no placeholder: {names:?}");
    assert!(names.iter().all(|n| !n.contains("Entry shown")), "no slider: {names:?}");
    assert!(window.by_label("Add an event").is_none(), "the Events hub's job is not repeated");
    let reached = tab_to(&mut window, "Go to Events");
    assert!(focused_name(&window).starts_with("Go to Events"), "Tab reaches the link: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::Events, "it goes to Events");
    Ok(())
}

#[test]
fn the_lane_text_and_the_dates_before_the_plan_are_in_the_fold_not_above_the_chart() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Timeline)?;
    let explains =
        |window: &Fixture| label_names(window).iter().any(|l| l.starts_with("Each person and dependant has a lane"));
    assert!(!explains(&window), "closed, the fold hides the lane text");
    open_about(&mut window);
    assert!(explains(&window), "opened, it says it");
    Ok(())
}

#[test]
fn the_axis_starts_at_the_plan_or_the_first_entry_and_an_empty_household_lane_is_left_off() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let model = timeline_model(&mut shell);
    let (start, end) = model.span().expect("a span");
    let (low, high) = model.axis().expect("an axis");
    let first = model.entries().first().map(|p| axis_time(p.mark.start)).expect("an entry");
    assert!(low <= axis_time(start) && low <= first, "it reaches back to the plan's start and the first entry");
    assert!(low == axis_time(start).min(first), "and no further back: it does not start years early");
    assert!(high >= axis_time(end), "and runs to the plan's end");
    assert!(
        model.lanes().iter().all(|l| l.who.is_some() || !l.marks.is_empty()),
        "no empty household lane: {:?}",
        model.lanes().iter().map(|l| (&l.name, l.marks.len())).collect::<Vec<_>>()
    );
    // With something about no one in particular, the household's lane is there.
    let mut shared = spending("upkeep", 3000.0);
    if let Some(about) = shared.get_mut("about") {
        *about = Value::Null;
    }
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": shared })).expect("added");
    let model = timeline_model(&mut shell);
    assert!(model.lanes().iter().any(|l| l.who.is_none() && !l.marks.is_empty()), "the household's lane is shown");
}

#[test]
fn a_mark_chosen_by_the_keyboard_puts_the_readout_on_it_and_says_so() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::Timeline)?;
    let reached = tab_to(&mut window, "Course fees");
    assert!(focused_name(&window).starts_with("Course fees"), "Tab reaches the marks, one stop: {reached:?}");
    for _ in 0..4 {
        if focused_name(&window).starts_with("Retires") {
            break;
        }
        window.key(Key::ArrowRight, Modifiers::NONE).idle(3);
    }
    assert!(focused_name(&window).starts_with("Retires"), "the arrow keys walk to a mark by its label");
    let name = focused_name(&window);
    assert!(name.contains("Ellis") || name.contains("Bea") || name.contains(", age"), "named with whose: {name}");
    let tree = window.tree();
    assert!(tree.expanded_of(tree.focused_key()).is_none());
    take_output(window.ctx());
    window.key(Key::Enter, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(said.iter().any(|s| s.contains(": Retires")), "the readout is announced: {said:?}");
    assert!(label_names(&window).iter().any(|l| l.contains(": Retires")), "and shown");
    let reached = tab_to(&mut window, "Show as table");
    assert!(focused_name(&window).starts_with("Show as table"), "Tab leaves the marks, no trap: {reached:?}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_key_names_the_marker_shapes_of_the_lanes() -> Got<()> {
    let (_dir, window, _shell) = window(View::Timeline)?;
    let key = label_names(&window).into_iter().find(|l| l.starts_with("Key:")).expect("a key line");
    assert!(key.contains("circle") && key.contains("square"), "{key}");
    Ok(())
}
