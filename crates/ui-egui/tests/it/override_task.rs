//! The Events hub's "Change a shared event in this plan" task (docs/ui-style-guide.md §4, docs/07 §5.9, #507): its
//! tile, its first question, its one confirm through `set_event_override`, its reset and detach, how it closes and keeps
//! what was typed, and what a keyboard and a screen reader reach in it (C9, rule 21). Moved here from the Events screen's
//! inline override section, which the task replaced.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell};
use crate::events::{
    TILE, event, field_value, opened, pick, press, put, shared, task_on, type_into, window_with, with_anchors,
};
use crate::income::{control_names, shared_names};
use crate::uk::measured_window;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::events::{ADD_EVENT, SET_EVENT_OVERRIDE, UPDATE_EVENT};
use retirecraft_ui::screens::data::{Boundary, EventEdge, EventEndData, EventOverrideData, EventScope, Who};
use retirecraft_ui::screens::events::{EventKey, EventsIntent, EventsModel};
use retirecraft_ui::screens::events_view::EventsScreen;
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::override_task::{OverrideField, OverrideIntent};
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The task's tile, and its button.
pub const OVER_TILE: &str = "Change a shared event in this plan";
/// The task's heading.
const HEADING: &str = "Events: change a shared event in this plan";
/// The task's confirm.
const SAVE: &str = "Save the changes";

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> EventsModel {
    let mut model = EventsModel::default();
    model.refresh(shell);
    model
}

/// Opens the task, as its tile does, and chooses the shared event `id` in its first question.
pub fn over_on(model: &mut EventsModel, shell: &mut ShellModel, id: &str) -> Got<()> {
    model.apply(shell, OverrideIntent::Open.into());
    model.apply(shell, OverrideIntent::Choose(id.to_owned()).into());
    match model.override_task().and_then(|t| t.which.as_deref()) {
        Some(which) if which == id => Ok(()),
        _ => Err(format!("the task is open on {id}").into()),
    }
}

/// The task's draft, while it is open.
pub fn over_draft(model: &EventsModel) -> Got<EventOverrideData> {
    Ok(model.override_task().map(|t| t.draft.clone()).ok_or("the task is open")?)
}

/// Changes the task's draft as `change` does, as its fields do.
pub fn over_edit(
    model: &mut EventsModel,
    shell: &mut ShellModel,
    change: impl FnOnce(&mut EventOverrideData),
) -> Got<()> {
    let mut next = over_draft(model)?;
    change(&mut next);
    model.apply(shell, OverrideIntent::Edit(next).into());
    Ok(())
}

/// Confirms the task: `Ok` once it has closed, its change saved, else why it was refused, the task kept open.
pub fn over_confirm(model: &mut EventsModel, shell: &mut ShellModel) -> Result<(), String> {
    run(model, shell, OverrideIntent::Confirm)
}

/// Runs `intent` in the task: `Ok` once it has closed, else why it was refused, the task kept open.
pub fn run(model: &mut EventsModel, shell: &mut ShellModel, intent: OverrideIntent) -> Result<(), String> {
    model.apply(shell, intent.into());
    match model.override_task() {
        None => {
            model.refresh(shell);
            Ok(())
        }
        Some(task) => Err(task
            .problem
            .as_ref()
            .map(|(_, why)| why.clone())
            .or_else(|| model.problem().map(str::to_owned))
            .unwrap_or_else(|| "the task was refused".to_owned())),
    }
}

/// The Events screen over `shell`, with the task open on the shared event `id`.
pub fn over_window(mut shell: ShellModel, id: &str) -> Got<Fixture> {
    let mut screen = EventsScreen::default();
    screen.model.refresh(&mut shell);
    over_on(&mut screen.model, &mut shell, id)?;
    let window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    if window.by_label(HEADING).is_none() {
        return Err(format!("the task is open on {id}").into());
    }
    Ok(window)
}

/// Whether "Amounts in this plan" shows the share `percent`, whatever the region writes after it.
fn shows(window: &Fixture, percent: &str) -> bool {
    field_value(window, "Amounts in this plan").is_some_and(|v| v.split_whitespace().next() == Some(percent))
}

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_by_tile(window: &mut Fixture) {
    let reached = tab_to(window, OVER_TILE);
    assert!(focused_name(window).starts_with(OVER_TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the task screen is open.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// The plan's override of the shared event `id`, as the household holds it now.
fn override_of(shell: &ShellModel, id: &str) -> Got<Option<Value>> {
    let scenario = shell.scenario().ok_or("a plan")?;
    let listed = retirecraft_ops::call(
        shell.session(),
        retirecraft_ops::events::LIST_EVENTS,
        json!({ "household": UK, "scenario": scenario }),
    )?;
    let events = listed.get("events").and_then(Value::as_array).ok_or("the events")?;
    let row = events.iter().find(|e| {
        e.pointer("/event/id").and_then(Value::as_str) == Some(id) && e.get("scope") == Some(&json!("household"))
    });
    Ok(row.and_then(|r| r.get("override")).filter(|o| !o.is_null()).cloned())
}

/// Sets the plan's override of the shared event `id` to `over`, as the CLI would.
fn set_elsewhere(shell: &mut ShellModel, id: &str, over: Value) -> Got<()> {
    let scenario = shell.scenario().ok_or("a plan")?.to_owned();
    shell
        .command(SET_EVENT_OVERRIDE, json!({ "household": UK, "scenario": scenario, "event": id, "override": over }))?;
    Ok(())
}

/// A second shared event about Ellis, "Gap year", from the plan's start for two years.
fn gap_year() -> Value {
    let mut gap = event("gap", &[3_000.0]);
    put(&mut gap, "name", json!("Gap year"));
    gap
}

/// The shell over the England sample with "Course fees" and "Gap year" shared, showing the Events screen, in a window.
fn two_shared() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let added = json!({ "household": UK, "scope": "household", "event": gap_year() });
    shell.borrow_mut().model.command(ADD_EVENT, added)?;
    shell.borrow_mut().model.take_toasts();
    window.idle(3);
    Ok((dir, window, shell))
}

#[test]
fn the_tile_opens_its_task_which_asks_which_shared_event_and_cancel_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = two_shared()?;
    shell.borrow_mut().model.take_toasts();
    set_elsewhere(&mut shell.borrow_mut().model, "gap", json!({ "scale": 0.5 }))?;
    shell.borrow_mut().model.take_toasts();
    window.idle(3);
    let generation = shell.borrow().model.generation();
    open_by_tile(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label(OVER_TILE).is_none() && window.by_label(TILE).is_none(), "in the hub's place");
    let fees = window.by_label("Course fees").ok_or("the first question offers Course fees")?;
    let gap = window.by_label("Gap year").ok_or("and Gap year")?;
    let tree = window.tree();
    let detail = |node| tree.description_of(node).unwrap_or_default().to_owned();
    assert!(detail(gap.node).contains("changed in this plan"), "a changed one says so: {}", detail(gap.node));
    assert!(!detail(fees.node).contains("changed"), "one as shared does not: {}", detail(fees.node));
    assert!(window.by_label("A new one").is_none(), "there is no new one");
    press(&mut window, "Gap year")?;
    assert!(window.by_label("Happens in this plan").is_some(), "Happens in this plan is drawn");
    let names = control_names(&window);
    for label in [
        "Starts in this plan",
        "Ends in this plan",
        "Amounts in this plan",
        "Reset to the shared event",
        "Make this plan's own",
    ] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is drawn: {names:?}");
    }
    assert!(!names.iter().any(|n| n.contains("scenario")), "the task says plan, not scenario: {names:?}");
    assert!(shows(&window, "50"), "from the override");
    assert_eq!(shared_names(names), Vec::<String>::new(), "no name twice");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    press(&mut window, "Course fees")?;
    assert!(window.by_label("Reset to the shared event").is_none(), "Reset only for an event the plan changes");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(OVER_TILE), "the focus goes back to its tile: {}", focused_name(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn the_tile_counts_the_shared_events_changed_and_needs_one_first() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let status = model_of(&mut shell).override_tile_status();
    assert!(matches!(&status, TileStatus::Needs(n) if n.contains("shared event")), "with none: {status:?}");
    let added = json!({ "household": UK, "scope": "household", "event": event("fees", &[5_000.0]) });
    shell.command(ADD_EVENT, added)?;
    assert_eq!(model_of(&mut shell).override_tile_status(), TileStatus::Nothing, "with none changed");
    set_elsewhere(&mut shell, "fees", json!({ "scale": 0.5 }))?;
    let status = model_of(&mut shell).override_tile_status();
    assert!(matches!(&status, TileStatus::Count(n) if n.contains('1')), "one changed: {status:?}");
    Ok(())
}

#[test]
fn the_first_question_says_which_are_switched_off_or_made_this_plan_s_own_and_the_tile_counts_only_changed_ones()
-> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    for event in [event("fees", &[5_000.0]), gap_year()] {
        shell.command(ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    }
    set_elsewhere(&mut shell, "gap", json!({ "enabled": false }))?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "fees")?;
    run(&mut model, &mut shell, OverrideIntent::Detach)?;
    let mut model = model_of(&mut shell);
    let detail = |id: &str| model.override_items().into_iter().find(|i| i.key == id).map(|i| i.detail);
    assert_eq!(detail("gap").as_deref(), Some("switched off in this plan"));
    assert_eq!(detail("fees").as_deref(), Some("made this plan's own"));
    let status = model.override_tile_status();
    assert!(matches!(&status, TileStatus::Count(n) if n.contains('1')), "only the one switched off: {status:?}");
    // Switched back on, the event is as every plan shares it, through one command, and the tile counts none.
    over_on(&mut model, &mut shell, "gap")?;
    over_edit(&mut model, &mut shell, |d| d.enabled = None)?;
    let generation = shell.generation();
    model.take_said();
    over_confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation + 1, "one edit");
    assert_eq!(override_of(&shell, "gap")?, None, "the plan has no change to it left");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("is the shared event again")), "and says so: {said:?}");
    let detail = model.override_items().into_iter().find(|i| i.key == "gap").map(|i| i.detail);
    assert_eq!(detail.as_deref(), Some("as every plan shares it"));
    assert_eq!(model.override_tile_status(), TileStatus::Nothing, "with none changed");
    Ok(())
}

#[test]
fn with_no_shared_event_the_task_says_where_to_add_one_and_its_link_opens_the_event_task() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::Show(View::Events));
    let shell = Rc::new(RefCell::new(Shell::new(shell)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(retirecraft_ui::shell::key_overrides()).window(craft::egui::vec2(1280.0, 720.0)).idle(4);
    let tile = window.by_label(OVER_TILE).ok_or("the tile is offered with no shared event")?;
    let status = window.texts().iter().any(|t| t.text == "Needs a shared event first");
    assert!(status, "its status says what it needs: {:?}", tile.node);
    open_by_tile(&mut window);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(
        texts.iter().any(|t| t.contains("Add or change an event") && t.contains("Shared by every plan")),
        "it says where to add one: {texts:?}"
    );
    press(&mut window, "Add or change an event")?;
    assert!(window.by_label("Events: add or change an event").is_some(), "the link opens the event task");
    assert!(!task_open(&window), "in this task's place");
    Ok(())
}

#[test]
fn two_shared_events_of_one_name_are_told_apart_in_the_first_question_and_in_what_is_said() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut second = event("fees-2", &[1_000.0]);
    put(&mut second, "name", json!("Course fees"));
    for event in [event("fees", &[5_000.0]), second] {
        shell.command(ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    }
    let mut model = model_of(&mut shell);
    let names: Vec<String> = model.override_items().into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["Course fees (1)", "Course fees (2)"], "told apart by their place");
    over_on(&mut model, &mut shell, "fees-2")?;
    over_edit(&mut model, &mut shell, |d| d.scale = Some(0.5))?;
    model.take_said();
    over_confirm(&mut model, &mut shell)?;
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Changed Course fees (2) in")), "said as listed: {said:?}");
    Ok(())
}

#[test]
fn the_fields_start_from_the_override_or_the_shared_event_and_the_one_confirm_sends_one_override() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.command(ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event("fees", &[5_000.0]) }))?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "fees")?;
    assert_eq!(over_draft(&model)?, EventOverrideData::default(), "with none, the draft sets nothing");
    let generation = shell.generation();
    let later = Boundary::AtAge(Who::Person("ellis".to_owned()), 64);
    over_edit(&mut model, &mut shell, |d| {
        d.start = Some(later.clone());
        d.scale = Some(0.5);
        d.enabled = Some(false);
    })?;
    assert_eq!(shell.generation(), generation, "nothing is saved while it is typed");
    over_confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation + 1, "the confirm sends one edit");
    let held = override_of(&shell, "fees")?.ok_or("the plan has an override")?;
    assert_eq!(held.pointer("/scale").and_then(Value::as_f64), Some(0.5), "{held}");
    assert_eq!(held.pointer("/enabled"), Some(&json!(false)), "{held}");
    assert!(held.pointer("/start/AtAge").is_some(), "{held}");
    // Opened again, it starts from the override as stored.
    over_on(&mut model, &mut shell, "fees")?;
    let draft = over_draft(&model)?;
    assert_eq!((draft.start, draft.scale, draft.enabled), (Some(later), Some(0.5), Some(false)));
    Ok(())
}

#[test]
fn a_confirm_with_nothing_changed_saves_nothing_and_says_so() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.command(ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event("fees", &[5_000.0]) }))?;
    set_elsewhere(&mut shell, "fees", json!({ "scale": 0.5 }))?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "fees")?;
    let generation = shell.generation();
    model.take_said();
    over_confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation, "nothing was sent");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and it says so: {said:?}");
    Ok(())
}

#[test]
fn a_start_in_this_plan_from_the_event_itself_or_from_one_switched_off_is_refused_beside_it_and_kept() -> Got<()> {
    let at = |id: &str, edge| Boundary::Event { id: id.to_owned(), edge, offset_months: 0 };
    for (point, start) in [("itself", true), ("switched off", true), ("its own end", false)] {
        let (_dir, mut shell) = with_anchors(false)?;
        let mut model = model_of(&mut shell);
        let generation = shell.generation();
        over_on(&mut model, &mut shell, "move")?;
        let set = match point {
            "itself" => at("move", EventEdge::Start),
            // Six months after the trip's start, not the shared start, which would change nothing.
            "switched off" => Boundary::Event { id: "trip".to_owned(), edge: EventEdge::Start, offset_months: 6 },
            _ => at("move", EventEdge::End),
        };
        over_edit(&mut model, &mut shell, |d| {
            if start {
                d.start = Some(set.clone());
            } else {
                d.end = Some(EventEndData::Until(set.clone()));
            }
        })?;
        assert!(over_confirm(&mut model, &mut shell).is_err(), "{point}: it is refused");
        let task = model.override_task().ok_or("the task stays open")?;
        let field = if start { OverrideField::Start } else { OverrideField::End };
        assert!(matches!(&task.problem, Some((f, _)) if *f == field), "{point}: beside it: {:?}", task.problem);
        let kept = match (start, &task.draft.end) {
            (true, _) => task.draft.start.clone(),
            (false, Some(EventEndData::Until(point))) => Some(point.clone()),
            (false, _) => None,
        };
        assert_eq!(kept, Some(set), "{point}: with what was typed");
        assert_eq!(shell.generation(), generation, "{point}: and nothing saved");
        // Typing takes the refusal away.
        over_edit(&mut model, &mut shell, |d| d.scale = Some(0.5))?;
        assert!(model.override_task().is_some_and(|t| t.problem.is_none()), "{point}: typing takes it away");
    }
    Ok(())
}

/// Only a point the task changes is checked: a stored start from an event the plan has since switched off stays as it is
/// while the amounts change.
#[test]
fn a_stored_start_from_an_event_switched_off_is_left_as_it_is_when_only_the_amounts_change() -> Got<()> {
    let mut household = crate::events::anchored(false)?;
    let from_trip = json!({ "Event": { "id": "trip", "edge": "Start", "offset_months": 6 } });
    let overrides = household.pointer_mut("/scenarios/0/event_overrides").and_then(Value::as_object_mut);
    overrides.ok_or("the overrides")?.insert("move".to_owned(), json!({ "start": from_trip }));
    let (_dir, mut shell) = opened(household)?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "move")?;
    let generation = shell.generation();
    over_edit(&mut model, &mut shell, |d| d.scale = Some(0.5))?;
    over_confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation + 1, "the confirm saves");
    let held = override_of(&shell, "move")?.ok_or("the plan has an override")?;
    assert_eq!(held.pointer("/scale").and_then(Value::as_f64), Some(0.5), "{held}");
    assert_eq!(held.pointer("/start/Event/id"), Some(&json!("trip")), "the stored start stands: {held}");
    Ok(())
}

#[test]
fn a_start_chosen_as_relative_to_an_event_but_no_event_yet_keeps_the_task_from_saving() -> Got<()> {
    let (_dir, mut window, shell) = two_shared()?;
    window.window(craft::egui::vec2(1280.0, 1600.0)).idle(4);
    open_by_tile(&mut window);
    press(&mut window, "Course fees")?;
    let generation = shell.borrow().model.generation();
    pick(&mut window, "Starts in this plan", "Relative to another event")?;
    let said = said_after(&mut window, 4, |window| {
        if let Some(save) = window.by_label(SAVE) {
            window.click(&save).idle(4);
        }
    });
    assert!(task_open(&window), "the task stays open");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing is saved");
    assert!(said.iter().any(|s| s.starts_with("A field still waits for its value")), "it says why: {said:?}");
    assert!(!said.iter().any(|s| s == "Nothing was changed."), "not that nothing changed: {said:?}");
    let kept = field_value(&window, "Starts in this plan");
    assert_eq!(kept.as_deref(), Some("Relative to another event"), "the half-chosen point is kept");
    Ok(())
}

#[test]
fn cancel_back_and_escape_ask_first_after_typing_and_escape_closes_at_once_with_nothing_typed() -> Got<()> {
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let generation = shell.borrow().model.generation();
    open_by_tile(&mut window);
    type_into(&mut window, "Amounts in this plan", "25")?;
    for leave in ["Cancel", "Back to Events", "Escape"] {
        if leave == "Escape" {
            window.key(Key::Escape, Modifiers::NONE).idle(4);
        } else {
            let reached = tab_to(&mut window, leave);
            assert!(focused_name(&window).starts_with(leave), "Tab reaches {leave}: {reached:?}");
            window.key(Key::Enter, Modifiers::NONE).idle(4);
        }
        assert!(window.by_label("Keep editing").is_some(), "{leave} after typing asks first");
        press(&mut window, "Keep editing")?;
        assert!(task_open(&window) && shows(&window, "25"), "{leave}: Keep editing keeps what was typed");
    }
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    window.idle(4);
    // Opened again, nothing is typed: Escape closes it at once, and the focus goes back to the tile.
    open_by_tile(&mut window);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(OVER_TILE), "the tile takes the focus: {}", focused_name(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed throughout");
    Ok(())
}

#[test]
fn escape_on_the_reset_or_make_own_question_closes_only_the_question() -> Got<()> {
    for (button, keep) in [("Reset to the shared event", "Keep editing"), ("Make this plan's own", "Keep it shared")] {
        let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
        set_elsewhere(&mut shell.borrow_mut().model, "fees", json!({ "scale": 0.5 }))?;
        shell.borrow_mut().model.take_toasts();
        window.idle(3);
        let generation = shell.borrow().model.generation();
        open_by_tile(&mut window);
        type_into(&mut window, "Amounts in this plan", "25")?;
        tab_to(&mut window, button);
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(keep).is_some(), "{button}: the question is asked");
        window.key(Key::Escape, Modifiers::NONE).idle(4);
        assert!(window.by_label(keep).is_none(), "{button}: Escape closes the question");
        assert!(window.by_label("Discard").is_none(), "{button}: without asking about the task");
        assert!(task_open(&window) && shows(&window, "25"), "{button}: the task stays open with what was typed");
        assert_eq!(shell.borrow().model.generation(), generation, "{button}: nothing was changed");
    }
    Ok(())
}

/// What was refused belongs to the task: opening it again takes it away (#514 review, R7).
#[test]
fn opening_the_task_takes_away_what_was_last_refused() -> Got<()> {
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "move")?;
    assert!(run(&mut model, &mut shell, OverrideIntent::Detach).is_err(), "the detach is refused");
    assert!(model.problem().is_some(), "by the core");
    model.apply(&mut shell, OverrideIntent::Open.into());
    assert!(model.override_task().is_some(), "the task opens");
    assert!(model.problem().is_none(), "without it");
    Ok(())
}

#[test]
fn a_refusal_is_said_beside_its_field_in_the_window_and_announced() -> Got<()> {
    let (_dir, shell) = with_anchors(false)?;
    let shell = Rc::new(RefCell::new(shell));
    let mut screen = EventsScreen::default();
    {
        let mut held = shell.borrow_mut();
        screen.model.refresh(&mut held);
        over_on(&mut screen.model, &mut held, "move")?;
        let start = Boundary::Event { id: "move".to_owned(), edge: EventEdge::Start, offset_months: 0 };
        over_edit(&mut screen.model, &mut held, |d| d.start = Some(start))?;
    }
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| crate::uk::measured(ui, |ui| screen.show(ui, &mut shown.borrow_mut())));
    window.overrides(retirecraft_ui::shell::key_overrides()).window(craft::egui::vec2(1280.0, 2000.0)).idle(4);
    let said = said_after(&mut window, 4, |window| {
        if let Some(save) = window.by_label(SAVE) {
            window.click(&save).idle(4);
        }
    });
    assert!(task_open(&window), "the task stays open");
    let why = "An event can't start from itself: choose another point.";
    let choice = window.by_label("Starts in this plan").ok_or("the start's choice")?;
    assert_eq!(window.tree().description_of(choice.node), Some(why), "said beside the start");
    assert!(said.iter().any(|s| s.contains(why)), "and announced: {said:?}");
    Ok(())
}

#[test]
fn reset_runs_at_once_with_nothing_typed_and_asks_first_with_something_typed() -> Got<()> {
    for typed in [false, true] {
        let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
        set_elsewhere(&mut shell.borrow_mut().model, "fees", json!({ "scale": 0.5 }))?;
        shell.borrow_mut().model.take_toasts();
        window.idle(3);
        open_by_tile(&mut window);
        if typed {
            type_into(&mut window, "Amounts in this plan", "25")?;
        }
        let reached = tab_to(&mut window, "Reset to the shared event");
        assert!(focused_name(&window).starts_with("Reset to the shared event"), "Tab reaches Reset: {reached:?}");
        let said = said_after(&mut window, 4, |window| {
            window.key(Key::Enter, Modifiers::NONE).idle(4);
        });
        if typed {
            assert!(window.by_label("Keep editing").is_some(), "with something typed it asks first");
            press(&mut window, "Keep editing")?;
            assert!(override_of(&shell.borrow().model, "fees")?.is_some(), "keeping it resets nothing");
            assert!(
                focused_name(&window).starts_with("Reset to the shared event"),
                "the focus goes back to Reset: {}",
                focused_name(&window)
            );
            assert!(shows(&window, "25"), "what was typed is kept");
            tab_to(&mut window, "Reset to the shared event");
            window.key(Key::Enter, Modifiers::NONE).idle(4);
            let said = said_after(&mut window, 4, |window| {
                if let Some(reset) = window.by_label("Reset") {
                    window.click(&reset).idle(4);
                }
            });
            assert!(said.iter().any(|s| s.contains("is the shared event again")), "said: {said:?}");
        } else {
            assert!(window.by_label("Keep editing").is_none(), "with nothing typed it asks nothing");
            assert!(said.iter().any(|s| s.contains("is the shared event again")), "said: {said:?}");
        }
        assert!(!task_open(&window), "typed {typed}: the task closes");
        assert_eq!(override_of(&shell.borrow().model, "fees")?, None, "typed {typed}: the override is gone");
        assert!(focused_name(&window).starts_with(OVER_TILE), "typed {typed}: its tile takes the focus");
    }
    Ok(())
}

#[test]
fn make_this_plan_s_own_asks_first_saying_what_it_does_and_keeping_it_shared_changes_nothing() -> Got<()> {
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let generation = shell.borrow().model.generation();
    open_by_tile(&mut window);
    let reached = tab_to(&mut window, "Make this plan's own");
    assert!(focused_name(&window).starts_with("Make this plan's own"), "Tab reaches it: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(
        texts.iter().any(|t| t.contains("its own copy") && t.contains("don't reach the copy")),
        "the question says what it does: {texts:?}"
    );
    press(&mut window, "Keep it shared")?;
    assert_eq!(shell.borrow().model.generation(), generation, "keeping it shared changes nothing");
    assert!(task_open(&window), "and keeps the task");
    assert!(
        focused_name(&window).starts_with("Make this plan's own"),
        "the focus goes back to the button: {}",
        focused_name(&window)
    );
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let said = said_after(&mut window, 4, |window| {
        if let Some(go) = window.by_label("Make it this plan's own") {
            window.click(&go).idle(4);
        }
    });
    assert!(said.iter().any(|s| s.contains("own: later changes to the shared event")), "said: {said:?}");
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(OVER_TILE), "its tile takes the focus: {}", focused_name(&window));
    let mut model = model_of(&mut shell.borrow_mut().model);
    let own = EventKey { scope: EventScope::Scenario, id: "fees".to_owned() };
    assert!(model.row(&own).is_some(), "the plan has its own copy");
    // The copy is changed through the event task: this task says so.
    over_on(&mut model, &mut shell.borrow_mut().model, "fees")?;
    let task = model.override_task().ok_or("the task opens")?;
    assert!(task.stored().is_some_and(|s| s.detached), "on a shared event made the plan's own");
    Ok(())
}

#[test]
fn the_task_closes_when_its_event_or_its_override_is_changed_elsewhere_and_not_when_another_is() -> Got<()> {
    for elsewhere in ["event", "override"] {
        let (_dir, mut window, shell) = two_shared()?;
        open_by_tile(&mut window);
        press(&mut window, "Course fees")?;
        type_into(&mut window, "Amounts in this plan", "25")?;
        set_elsewhere(&mut shell.borrow_mut().model, "gap", json!({ "scale": 0.5 }))?;
        window.idle(4);
        assert!(task_open(&window), "{elsewhere}: a change to another event leaves the task open");
        assert!(shows(&window, "25"), "with what was typed");
        let said = said_after(&mut window, 4, |window| {
            let mut held = shell.borrow_mut();
            let changed = if elsewhere == "event" {
                let mut fees = event("fees", &[5_000.0]);
                put(&mut fees, "note", json!("Changed by the CLI"));
                held.model
                    .command(UPDATE_EVENT, json!({ "household": UK, "scope": "household", "event": fees }))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            } else {
                set_elsewhere(&mut held.model, "fees", json!({ "scale": 0.75 })).map_err(|e| e.to_string())
            };
            assert!(changed.is_ok(), "{changed:?}");
            drop(held);
            window.idle(2);
        });
        assert!(!task_open(&window), "{elsewhere}: the task closed rather than undo that change");
        assert!(said.iter().any(|s| s.contains("changed elsewhere") && s.contains("not saved")), "{said:?}");
        assert!(focused_name(&window).starts_with(OVER_TILE), "{elsewhere}: its tile takes the focus");
    }
    Ok(())
}

#[test]
fn the_task_closes_when_the_what_if_mode_changes_and_what_was_typed_is_held_nowhere() -> Got<()> {
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    open_by_tile(&mut window);
    type_into(&mut window, "Amounts in this plan", "25")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    assert!(said.iter().any(|s| s.contains("What-if was switched on, so the task was closed")), "{said:?}");
    assert!(shell.borrow().model.what_if_edits().is_empty(), "nothing was held");
    Ok(())
}

#[test]
fn choosing_another_shared_event_after_typing_asks_first() -> Got<()> {
    let (_dir, mut window, shell) = two_shared()?;
    let generation = shell.borrow().model.generation();
    open_by_tile(&mut window);
    press(&mut window, "Course fees")?;
    type_into(&mut window, "Amounts in this plan", "25")?;
    press(&mut window, "Gap year")?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert!(shows(&window, "25"), "Keep editing keeps it");
    press(&mut window, "Gap year")?;
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Amounts in this plan").as_deref().unwrap_or_default(), "", "Discard drops it");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn a_link_or_the_timeline_s_open_keeps_a_task_with_something_typed_says_why_and_focuses_its_heading() -> Got<()> {
    for how in ["link", "timeline"] {
        let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
        open_by_tile(&mut window);
        type_into(&mut window, "Amounts in this plan", "25")?;
        let said = said_after(&mut window, 4, |window| {
            if how == "link" {
                shell.borrow_mut().model.ask_form(AddForm::Event);
                window.idle(2);
            } else {
                shell.borrow_mut().model.apply(Intent::Show(View::Timeline));
                window.idle(4);
                let open = "Open Course fees in the event editor";
                tab_to(window, open);
                window.key(Key::Enter, Modifiers::NONE).idle(4);
            }
        });
        assert!(task_open(&window), "{how}: the task is kept");
        assert!(shows(&window, "25"), "{how}: with what was typed");
        let why = "Change a shared event in this plan is still open with what was typed";
        assert!(said.iter().any(|s| s.contains(why)), "{how}: the live region says why: {said:?}");
        let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
        assert!(texts.iter().any(|t| t.contains(why)), "{how}: and the task's top: {texts:?}");
        assert_eq!(focused_name(&window), HEADING, "{how}: the heading takes the focus");
    }
    // With nothing typed, a link gives way.
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    open_by_tile(&mut window);
    shell.borrow_mut().model.ask_form(AddForm::Event);
    window.idle(4);
    assert!(!task_open(&window), "with nothing typed the task gives way");
    assert!(window.by_label("Events: add or change an event").is_some(), "to the event task");
    Ok(())
}

/// Moved from the Events screen (#514 review, R7): opening a task takes away what was last refused, so the task opens
/// without a refusal that is not its own.
#[test]
fn opening_the_event_task_takes_away_what_this_task_last_refused() -> Got<()> {
    // "Move abroad" is dated from the trip, which the plan switches off: the core refuses a copy of it in the plan.
    let (_dir, mut shell) = with_anchors(false)?;
    let mut model = model_of(&mut shell);
    over_on(&mut model, &mut shell, "move")?;
    assert!(run(&mut model, &mut shell, OverrideIntent::Detach).is_err(), "the detach is refused");
    assert!(model.problem().is_some(), "by the core, said over the task");
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    assert!(model.event_task().is_some(), "the event task opens");
    assert!(model.problem().is_none(), "without it");
    Ok(())
}

/// One task screen at a time: opening this task closes the event task with nothing typed, and keeps one with something
/// typed, saying why.
#[test]
fn the_event_task_and_this_one_are_one_task_screen_at_a_time() -> Got<()> {
    let (_dir, mut shell) = opened(crate::events::anchored(false)?)?;
    let mut model = model_of(&mut shell);
    task_on(&mut model, &mut shell, &shared("move"))?;
    model.apply(&mut shell, OverrideIntent::Open.into());
    assert!(model.event_task().is_none() && model.override_task().is_some(), "untyped, the event task gives way");
    model.apply(&mut shell, OverrideIntent::Close.into());
    task_on(&mut model, &mut shell, &shared("move"))?;
    crate::events::edit(&mut model, &mut shell, |d| "Renamed".clone_into(&mut d.name))?;
    model.take_said();
    model.apply(&mut shell, OverrideIntent::Open.into());
    assert!(model.override_task().is_none(), "typed, the event task is kept");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("still open with what was typed")), "and says why: {said:?}");
    Ok(())
}
