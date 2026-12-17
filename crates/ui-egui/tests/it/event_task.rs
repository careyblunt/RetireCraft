//! The Events hub's "Add or change an event" task (docs/ui-style-guide.md §4, #504): its tile, its first question, how
//! it closes and keeps what was typed, and what a keyboard and a screen reader reach in it (C9, rule 21). Its effects are
//! tested in `events.rs`.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell};
use crate::events::{
    SAVE, TILE, anchored, confirm, edit, event, field_value, opened, plain_event, press, put, shared, task_on,
    type_into, window as two_effects, window_with, with_anchors,
};
use crate::income::{control_names, shared_names};
use craft::egui::{Event, Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::events::{LIST_EVENTS, UPDATE_EVENT};
use retirecraft_ui::screens::data::{Boundary, EventEdge, EventOverrideData, Who};
use retirecraft_ui::screens::events::{EventsIntent, EventsModel};
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The heading of the task the tile opens.
const HEADING: &str = "Events: add or change an event";
/// The task's confirm for a new event.
const ADD: &str = "Add the event";

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> EventsModel {
    let mut model = EventsModel::default();
    model.refresh(shell);
    model
}

/// Tabs to the tile's button and presses Enter, opening the task.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile's button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Whether the task screen is open.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// The event `id` as the household holds it, shared, as JSON.
fn stored(shell: &Rc<RefCell<Shell>>, id: &str) -> Got<Value> {
    let listed = retirecraft_ops::call(shell.borrow().model.session(), LIST_EVENTS, json!({ "household": UK }))?;
    let events = listed.get("events").and_then(Value::as_array).ok_or("the events")?;
    let found = events.iter().find(|e| e.pointer("/event/id").and_then(Value::as_str) == Some(id));
    Ok(found.and_then(|e| e.get("event")).cloned().ok_or_else(|| format!("{id} is stored"))?)
}

/// Changes the shared event `id` as the CLI would, setting its note to `note`.
fn note_elsewhere(shell: &Rc<RefCell<Shell>>, id: &str, note: &str) -> Got<()> {
    let mut changed = stored(shell, id)?;
    put(&mut changed, "note", json!(note));
    shell
        .borrow_mut()
        .model
        .command(UPDATE_EVENT, json!({ "household": UK, "scope": "household", "event": changed }))?;
    Ok(())
}

/// A second shared event about Ellis, "Gap year", from the plan's start for two years, spending 3,000 a year.
fn gap_year() -> Value {
    let mut gap = event("gap", &[3_000.0]);
    put(&mut gap, "name", json!("Gap year"));
    gap
}

#[test]
fn the_tile_opens_its_task_on_a_new_event_in_the_hub_s_place_and_cancel_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label(TILE).is_none(), "the task takes the hub's place");
    assert!(window.by_label("Course fees").is_some() && window.by_label("A new one").is_some(), "it asks which");
    assert!(window.by_label(ADD).is_some(), "and starts on a new one");
    let names = control_names(&window);
    for label in ["Which plans have it", "Name", "Starts", "Ends", "Add an effect", "Note"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is asked for a new event: {names:?}");
    }
    assert_eq!(shared_names(names), Vec::<String>::new(), "no name twice");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    press(&mut window, "Course fees")?;
    let names = control_names(&window);
    assert!(!names.iter().any(|n| n.starts_with("Which plans have it")), "an event chosen keeps its scope: {names:?}");
    assert!(window.by_label("Remove the event…").is_some() && window.by_label(SAVE).is_some(), "{names:?}");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to its tile: {}", focused_name(&window));
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn the_tile_counts_the_events_and_needs_attention_while_one_is_dated_from_an_event_switched_off() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    assert_eq!(model_of(&mut shell).event_tile_status(None), TileStatus::Nothing, "the sample has no event");
    let added = json!({ "household": UK, "scope": "household", "event": event("fees", &[5_000.0]) });
    shell.command(retirecraft_ops::events::ADD_EVENT, added)?;
    let status = model_of(&mut shell).event_tile_status(None);
    assert!(matches!(&status, TileStatus::Count(n) if n.contains('1')), "one event: {status:?}");
    // "Move abroad" is dated from "Long trip", which the plan switches off.
    let (_dir, mut anchored) = with_anchors(false)?;
    let status = model_of(&mut anchored).event_tile_status(None);
    let TileStatus::Attention(why) = &status else { return Err(format!("{status:?} needs attention").into()) };
    assert!(why.contains("Move abroad") && why.contains("Long trip"), "and says which and why: {why}");
    Ok(())
}

#[test]
fn two_events_of_one_name_are_told_apart_in_the_first_question() -> Got<()> {
    let mut second = event("fees-2", &[1_000.0]);
    second["name"] = json!("Course fees");
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let added = json!({ "household": UK, "scope": "household", "event": second });
    shell.borrow_mut().model.command(retirecraft_ops::events::ADD_EVENT, added)?;
    window.idle(3);
    let model = model_of(&mut shell.borrow_mut().model);
    let names: Vec<String> = model.task_items(None).into_iter().map(|i| i.name).collect();
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two choices share a name: {names:?}");
    open_task(&mut window);
    assert!(window.by_label("Course fees (2)").is_some(), "the second is told apart by its place: {names:?}");
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "the task names each control once");
    Ok(())
}

#[test]
fn adding_an_event_says_so_in_the_live_region_and_gives_the_focus_to_its_tile() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Sabbatical")?;
    let said = said_after(&mut window, 4, |window| {
        if let Some(add) = window.by_label(ADD) {
            window.click(&add).idle(4);
        }
    });
    assert!(!task_open(&window), "the task closes");
    let added = said.iter().any(|s| s.starts_with("Added the event Sabbatical"));
    assert!(added, "the live region says it was added: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes to its tile: {}", focused_name(&window));
    let model = model_of(&mut shell.borrow_mut().model);
    assert!(model.rows().iter().any(|r| r.event.name == "Sabbatical"), "the event is listed");

    open_task(&mut window);
    press(&mut window, "Sabbatical")?;
    type_into(&mut window, "Name", "Long sabbatical")?;
    // By keyboard: the page is taller than the window, and the focus scrolls the confirm into view.
    let reached = tab_to(&mut window, SAVE);
    assert!(focused_name(&window).starts_with(SAVE), "Tab reaches {SAVE}: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(said.iter().any(|s| s.starts_with("Changed the event Long sabbatical")), "and a change: {said:?}");
    Ok(())
}

#[test]
fn a_refusal_keeps_what_was_typed_says_why_beside_its_field_and_is_announced() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    type_into(&mut window, "Note", "Paid each spring")?;
    let said = said_after(&mut window, 4, |window| {
        if let Some(add) = window.by_label(ADD) {
            window.click(&add).idle(4);
        }
    });
    assert!(task_open(&window), "the task stays open");
    let why = "Give the event a name.";
    let name = window.by_label("Name").ok_or("the name's field")?;
    assert_eq!(window.tree().description_of(name.node), Some(why), "said beside the name");
    assert!(said.iter().any(|s| s.contains(why)), "and announced: {said:?}");
    assert_eq!(field_value(&window, "Note").as_deref(), Some("Paid each spring"), "what was typed is kept");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn cancel_or_escape_after_typing_asks_first_and_choosing_another_event_after_typing_asks_too() -> Got<()> {
    let mut second = gap_year();
    second["id"] = json!("gap");
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let added = json!({ "household": UK, "scope": "household", "event": second });
    shell.borrow_mut().model.command(retirecraft_ops::events::ADD_EVENT, added)?;
    shell.borrow_mut().model.take_toasts();
    window.idle(3);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    type_into(&mut window, "Name", "Sabbatical")?;
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Sabbatical"), "Keep editing keeps what was typed");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape after typing asks too");
    press(&mut window, "Keep editing")?;
    press(&mut window, "Gap year")?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Gap year"), "Discard moves to the event chosen");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "with nothing typed Escape closes it at once");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn the_task_closes_when_its_own_event_is_changed_elsewhere_and_not_when_another_is() -> Got<()> {
    let (_dir, mut window, shell) = window_with(event("fees", &[5_000.0]))?;
    let added = json!({ "household": UK, "scope": "household", "event": gap_year() });
    shell.borrow_mut().model.command(retirecraft_ops::events::ADD_EVENT, added)?;
    shell.borrow_mut().model.take_toasts();
    window.idle(3);
    open_task(&mut window);
    press(&mut window, "Course fees")?;
    type_into(&mut window, "Name", "School fees")?;
    note_elsewhere(&shell, "gap", "Changed by the CLI")?;
    window.idle(4);
    assert!(task_open(&window), "a change to another event leaves the task open");
    assert_eq!(field_value(&window, "Name").as_deref(), Some("School fees"), "with what was typed");

    let said = said_after(&mut window, 4, |window| {
        let changed = note_elsewhere(&shell, "fees", "Changed by the CLI");
        assert!(changed.is_ok(), "{changed:?}");
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed rather than undo that change on confirm");
    let closed = said.iter().find(|s| s.contains("This event was changed elsewhere, so its task was closed"));
    assert!(closed.is_some_and(|s| s.contains("not saved")), "and says so: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "its tile takes the focus: {}", focused_name(&window));
    let kept = stored(&shell, "fees")?;
    assert_eq!(kept["name"].as_str(), Some("Course fees"), "what was typed was not saved");
    Ok(())
}

#[test]
fn the_task_closes_when_the_what_if_mode_changes_and_what_was_typed_is_held_nowhere() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Sabbatical")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed =
        said.iter().any(|s| s.contains("What-if was switched on, so the task was closed") && s.contains("not"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "its tile takes the focus: {}", focused_name(&window));
    assert!(shell.borrow().model.what_if_edits().is_empty(), "nothing was held");
    Ok(())
}

#[test]
fn a_link_to_the_task_from_another_screen_keeps_one_with_something_typed() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Sabbatical")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(AddForm::Event);
        window.idle(2);
    });
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Sabbatical"), "what was typed is kept");
    assert!(said.iter().any(|s| s.contains("still open with what was typed")), "and it says why: {said:?}");
    // With nothing typed, the link opens it afresh on a new event.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    shell.borrow_mut().model.ask_form(AddForm::Event);
    window.idle(4);
    assert!(task_open(&window) && window.by_label(ADD).is_some(), "a new task opens on a new event");
    assert_eq!(field_value(&window, "Name").as_deref().unwrap_or_default(), "", "and empty");
    Ok(())
}

#[test]
fn an_effect_taken_off_counts_as_typed_so_leaving_asks_first_even_in_the_same_pass() -> Got<()> {
    let key = |key: Key, pressed: bool| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for same_pass in [false, true] {
        let (_dir, mut window, shell) = two_effects()?;
        let generation = shell.borrow().model.generation();
        open_task(&mut window);
        press(&mut window, "Course fees")?;
        let reached = tab_to(&mut window, "Remove effect 2");
        assert!(focused_name(&window).starts_with("Remove effect 2"), "Tab reaches it: {reached:?}");
        if same_pass {
            // The effect is taken off and Escape pressed in one pass, before the task holds it.
            window.frame(vec![key(Key::Enter, true), key(Key::Escape, true)]);
            window.frame(vec![key(Key::Enter, false), key(Key::Escape, false)]).idle(4);
        } else {
            window.key(Key::Enter, Modifiers::NONE).idle(4);
            window.key(Key::Escape, Modifiers::NONE).idle(4);
        }
        assert!(window.by_label("Keep editing").is_some(), "leaving asks first (same pass: {same_pass})");
        press(&mut window, "Keep editing")?;
        assert!(task_open(&window), "Keep editing keeps the task (same pass: {same_pass})");
        assert!(window.by_label("Remove effect 2").is_none(), "with the effect off (same pass: {same_pass})");
        assert_eq!(shell.borrow().model.generation(), generation, "nothing was saved");
    }
    Ok(())
}

/// The England sample with two shared events, "fees" and "fees-2", both named "Course fees", and the screen's model over
/// it.
fn two_of_one_name() -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
    let (dir, mut shell) = uk_shell()?;
    let mut second = event("fees-2", &[1_000.0]);
    put(&mut second, "name", json!("Course fees"));
    for event in [event("fees", &[5_000.0]), second] {
        shell.command(
            retirecraft_ops::events::ADD_EVENT,
            json!({ "household": UK, "scope": "household", "event": event }),
        )?;
    }
    let model = model_of(&mut shell);
    Ok((dir, shell, model))
}

/// Review fix (#514): the Timeline's Open finds the task with something typed and keeps it, as a link to the task does:
/// it says why, at the task's top and in the live region, and the task's heading takes the focus.
#[test]
fn the_timeline_s_open_keeps_a_task_with_something_typed_says_why_and_focuses_its_heading() -> Got<()> {
    let (_dir, mut window, shell) = two_effects()?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Sabbatical")?;
    shell.borrow_mut().model.apply(Intent::Show(View::Timeline));
    window.idle(4);
    let open = "Open Course fees in the event editor";
    let reached = tab_to(&mut window, open);
    assert!(focused_name(&window).starts_with(open), "Tab reaches Open: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert_eq!(shell.borrow().model.view(), View::Events, "the Events screen is shown");
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Sabbatical"), "what was typed is kept");
    let why = "still open with what was typed";
    assert!(said.iter().any(|s| s.contains(why)), "the live region says why: {said:?}");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains(why)), "and the task's top: {texts:?}");
    assert_eq!(focused_name(&window), HEADING, "the task's heading takes the focus");
    Ok(())
}

/// Review fix (#514): a confirm with nothing changed saves nothing and says so.
#[test]
fn a_confirm_with_nothing_changed_saves_nothing_and_says_so() -> Got<()> {
    let (_dir, mut shell, mut model) = two_of_one_name()?;
    task_on(&mut model, &mut shell, &shared("fees"))?;
    let generation = shell.generation();
    confirm(&mut model, &mut shell)?;
    assert_eq!(shell.generation(), generation, "nothing was sent");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and it says so: {said:?}");
    Ok(())
}

/// Review fix (#514): a change is said with the event's name as the first question gives it, told apart from another of
/// its name.
#[test]
fn a_change_is_said_with_the_name_the_first_question_gives_it() -> Got<()> {
    let (_dir, mut shell, mut model) = two_of_one_name()?;
    task_on(&mut model, &mut shell, &shared("fees-2"))?;
    edit(&mut model, &mut shell, |d| "Paid each spring".clone_into(&mut d.note))?;
    model.take_said();
    confirm(&mut model, &mut shell)?;
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Changed the event Course fees (2)")), "told apart: {said:?}");
    Ok(())
}

/// Review fix (#514): typing after a refusal takes the refusal away, beside its field and over the hub.
#[test]
fn typing_after_a_refusal_takes_it_away() -> Got<()> {
    let (_dir, mut shell, mut model) = two_of_one_name()?;
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    assert!(confirm(&mut model, &mut shell).is_err(), "a new event with no name is refused");
    assert!(model.event_task().is_some_and(|t| t.problem.is_some()), "beside its name");
    edit(&mut model, &mut shell, |d| "Sabbatical".clone_into(&mut d.name))?;
    assert!(model.event_task().is_some_and(|t| t.problem.is_none()), "typing takes it away");

    // A refusal by the core, said over the task.
    model.apply(&mut shell, EventsIntent::CloseTask);
    task_on(&mut model, &mut shell, &shared("fees"))?;
    let nobody = Some(Who::Person("nobody".to_owned()));
    edit(&mut model, &mut shell, |d| d.about = nobody.clone())?;
    assert!(confirm(&mut model, &mut shell).is_err(), "the core refuses an event about no one it knows");
    assert!(model.problem().is_some(), "and the screen says why");
    edit(&mut model, &mut shell, |d| "School fees".clone_into(&mut d.name))?;
    assert!(model.problem().is_none(), "typing takes the core's refusal away too");
    Ok(())
}

/// Review fix (#514): a refusal by the core does not stay over the hub once the task closes on its own.
#[test]
fn a_refusal_by_the_core_does_not_outlive_the_task() -> Got<()> {
    let (_dir, mut shell, mut model) = two_of_one_name()?;
    task_on(&mut model, &mut shell, &shared("fees"))?;
    edit(&mut model, &mut shell, |d| d.about = Some(Who::Person("nobody".to_owned())))?;
    assert!(confirm(&mut model, &mut shell).is_err(), "the core refuses an event about no one it knows");
    assert!(model.problem().is_some(), "and the screen says why");
    shell.apply(Intent::SetWhatIf(true));
    model.refresh(&mut shell);
    assert!(model.event_task().is_none(), "what-if switched on closes the task");
    assert!(model.problem().is_none(), "and its refusal with it");
    Ok(())
}

/// Review fix (#514): opening the task takes away what the hub last refused.
#[test]
fn opening_the_task_takes_away_what_the_hub_last_refused() -> Got<()> {
    let (_dir, mut shell, mut model) = two_of_one_name()?;
    model.apply(&mut shell, EventsIntent::Select(shared("fees")));
    let nowhere = Boundary::Event { id: "nowhere".to_owned(), edge: EventEdge::Start, offset_months: 0 };
    let over = EventOverrideData { start: Some(nowhere), ..EventOverrideData::default() };
    model.apply(&mut shell, EventsIntent::SetOverride(over));
    assert!(model.problem().is_some(), "the override is refused: no event has that id");
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    assert!(model.problem().is_none(), "the task opens without it");
    Ok(())
}

/// Review fix (#514): the tile names the event dated from one switched off as the first question names it.
#[test]
fn the_tile_names_an_event_dated_from_one_switched_off_as_the_first_question_does() -> Got<()> {
    let mut household = anchored(false)?;
    // A first "Move abroad", dated from 2029, so the one dated from the trip is the second of that name.
    let early = plain_event("early", "Move abroad", json!({ "Date": { "year": 2029, "month": 1 } }));
    household.pointer_mut("/events").and_then(Value::as_array_mut).ok_or("the events")?.insert(0, early);
    let (_dir, mut shell) = opened(household)?;
    let model = model_of(&mut shell);
    let status = model.event_tile_status(None);
    let TileStatus::Attention(why) = &status else { return Err(format!("{status:?} needs attention").into()) };
    assert!(why.starts_with("Move abroad (2) is dated from Long trip"), "told apart: {why}");
    Ok(())
}
