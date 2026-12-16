//! The Home and debts hub's "Add or change a property" task (docs/ui-style-guide.md §4, #477): its tile, its task screen,
//! and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, UK, add_form_takes_the_focus, focused_name, said_after, tab_to, uk_shell, window};
use crate::income::{control_names, shared_names};
use crate::outline::{headings_in_order, skipped_levels};
use crate::uk::measured_window;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::facts::{ADD_LIABILITY, ADD_PROPERTY, RECORD_PROPERTY_VALUE, UPDATE_PROPERTY};
use retirecraft_ui::screens::data::Growth;
use retirecraft_ui::screens::home_debts::{HomeDebtsIntent, HomeDebtsModel};
use retirecraft_ui::screens::home_debts_tasks::PropertyField;
use retirecraft_ui::screens::home_debts_view::HomeDebtsScreen;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, ShellModel, Source, View};
use serde_json::json;

/// The tile's title, which its button is named by.
const TILE: &str = "Add or change a property";
/// The heading of the task the tile opens.
const HEADING: &str = "Home and debts: add or change a property";
/// The sample's one property, and its id.
const HOME: &str = "Family home";
const HOME_ID: &str = "home";

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> HomeDebtsModel {
    let mut model = HomeDebtsModel::default();
    model.refresh(shell);
    model
}

/// Adds a property named `name` to the sample household, as the CLI would, owned by its first person.
fn add_property(shell: &mut ShellModel, id: &str, name: &str) -> Got<()> {
    let property = json!({
        "household": UK,
        "property": {
            "id": id, "name": name, "usage": "Other", "owners": [["ellis", 1.0]],
            "observations": [{ "as_of": { "year": 2026, "month": 4 }, "value": 150000.0 }],
            "cost_basis": null, "growth": "None", "pack": {},
        },
    });
    shell.command(ADD_PROPERTY, property)?;
    Ok(())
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

/// The value of the field named `label`, as a screen reader hears it.
fn field_value(window: &Fixture, label: &str) -> String {
    let tree = window.tree();
    window.by_label(label).and_then(|f| tree.value_of(f.node).map(str::to_owned)).unwrap_or_default()
}

/// Types `text` into the field named `label`, by keyboard, and commits it.
fn type_into(window: &mut Fixture, label: &str, text: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// Clicks the control named `label`.
fn press(window: &mut Fixture, label: &str) -> Got<()> {
    let found = window.by_label(label).ok_or_else(|| format!("{label} is on the screen"))?;
    window.click(&found).idle(4);
    Ok(())
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = retirecraft_ui::screens::common::read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

#[test]
fn the_tile_counts_the_properties_and_opens_its_task_in_the_hub_s_place_and_cancel_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let status = model_of(&mut shell.borrow_mut().model).property_tile_status();
    let TileStatus::Count(one) = &status else { return Err(format!("{status:?} counts the sample's home").into()) };
    assert!(shown(&window).iter().any(|t| t == one), "the tile says {one}");
    assert!(window.by_label(TILE).is_some() && !task_open(&window), "the hub offers the tile");
    open_task(&mut window);
    assert!(task_open(&window), "the tile opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Add a property").is_none(), "the task takes the hub's place");
    assert_eq!(shell.borrow().model.view(), View::HomeAndDebts, "in the same menu entry");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    let names = control_names(&window);
    for label in ["Name", "Used as", "Owners", "Opening value", "Value grows"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is asked in the task: {names:?}");
    }
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(focused_name(&window).starts_with("Back to Home and debts"), "Tab goes on: {}", focused_name(&window));
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");

    add_property(&mut shell.borrow_mut().model, "cottage", "Cottage")?;
    let more = model_of(&mut shell.borrow_mut().model).property_tile_status();
    assert!(matches!(&more, TileStatus::Count(two) if two != one), "the count follows the properties: {more:?}");
    Ok(())
}

#[test]
fn the_task_s_heading_takes_the_focus_when_the_screen_is_measured_before_it_is_drawn() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut screen = HomeDebtsScreen::default();
    let mut window = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    add_form_takes_the_focus(&mut window, TILE, HEADING);
    Ok(())
}

#[test]
fn a_new_property_added_by_keyboard_records_its_opening_value_and_returns_to_the_hub_with_the_focus_on_the_tile()
-> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    let before = model_of(&mut shell.borrow_mut().model).properties().len();
    open_task(&mut window);
    type_into(&mut window, "Name", "Cottage");
    type_into(&mut window, "Opening value", "250000");
    let reached = tab_to(&mut window, "Add the property");
    assert!(focused_name(&window).starts_with("Add the property"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.contains("Cottage")), "and the live region says what was added: {said:?}");
    let after = model_of(&mut shell.borrow_mut().model);
    assert!(after.properties().len() > before, "a property is added");
    let added = after.properties().iter().find(|p| p.name == "Cottage").ok_or("the property typed")?;
    assert!(added.latest().is_some_and(|o| o.value > 0.0), "with the opening value typed: {added:?}");
    assert!(added.owners.len() > 1, "owned by both, as a new property starts: {:?}", added.owners);
    Ok(())
}

#[test]
fn changing_a_property_in_its_task_keeps_its_id_and_its_values_and_changes_nothing_until_confirmed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let count = model.properties().len();
    let home = model.properties().iter().find(|p| p.id == HOME_ID).cloned().ok_or("the sample's home")?;
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some(HOME_ID.to_owned())));
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    assert_eq!(draft.name, home.name, "the fields show the property chosen");
    // Confirming with nothing changed changes nothing, and closes the task.
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    assert!(model.property_task().is_none() && shell.generation() == generation, "nothing was changed");
    assert!(model.take_said().iter().any(|s| s == "Nothing was changed."), "and it says so");

    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some(HOME_ID.to_owned())));
    draft.name = "Renamed home".to_owned();
    draft.growth = Growth::Fixed(0.02);
    draft.cost_basis = Some(200_000.0);
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft));
    assert_eq!(shell.generation(), generation, "nothing changes while the draft is typed");
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    assert!(model.property_task().is_none(), "the confirm closes the task: {:?}", model.problem());
    let after = model_of(&mut shell);
    assert_eq!(after.properties().len(), count, "no property is added");
    let changed = after.properties().iter().find(|p| p.id == HOME_ID).ok_or("the property keeps its id")?;
    assert_eq!(changed.name, "Renamed home", "and has its new name");
    assert_eq!((changed.growth.clone(), changed.cost_basis), (Growth::Fixed(0.02), Some(200_000.0)));
    assert_eq!(changed.observations, home.observations, "its recorded values are its own task's, and kept");
    assert!(shell.unsaved(), "the change waits to be saved");
    Ok(())
}

#[test]
fn owner_shares_that_do_not_add_up_are_refused_beside_the_owners_and_nothing_is_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    let generation = shell.generation();
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    model.apply(&mut shell, HomeDebtsIntent::ChooseProperty(Some(HOME_ID.to_owned())));
    let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    let owners = draft.owners.clone();
    draft.owners = owners.iter().map(|(id, _)| (id.clone(), 0.7)).collect();
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft.clone()));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    let refused = model.property_task().and_then(|t| t.problem.clone());
    assert!(matches!(refused, Some((PropertyField::Owners, _))), "said beside the owners: {refused:?}");
    assert_eq!(shell.generation(), generation, "nothing was saved");
    // One owner named who is not of the household is refused the same way.
    draft.owners = vec![("someone else".to_owned(), 1.0)];
    model.apply(&mut shell, HomeDebtsIntent::EditPropertyTask(draft));
    model.apply(&mut shell, HomeDebtsIntent::ConfirmPropertyTask);
    let refused = model.property_task().and_then(|t| t.problem.clone());
    assert!(matches!(refused, Some((PropertyField::Owners, _))), "said beside the owners: {refused:?}");
    assert_eq!(shell.generation(), generation, "nothing was saved");
    // The screen says it beside the owners.
    let why = refused.map(|(_, why)| why).ok_or("a refusal")?;
    let mut screen = HomeDebtsScreen::default();
    screen.model = model;
    let drawn = measured_window(shell, move |ui, shell| screen.show(ui, shell));
    assert!(shown(&drawn).contains(&why), "beside the owners: {:?}", shown(&drawn));

    // In the window, a share above all of it is refused beside the share field, and the owners stay as they were.
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    let share = "Ellis (sample)'s share";
    type_into(&mut window, share, "150");
    let outside = shown(&window).iter().any(|t| t.contains("outside what") && t.contains(share));
    assert!(outside, "the field says why: {:?}", shown(&window));
    press(&mut window, "Save the changes")?;
    let kept = model_of(&mut shell.borrow_mut().model).properties().first().map(|p| p.owners.clone());
    assert_eq!(kept, Some(owners), "the shares are as they were");
    Ok(())
}

#[test]
fn a_new_property_without_a_name_is_refused_beside_it_and_what_was_typed_is_kept() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    type_into(&mut window, "Opening value", "250000");
    let typed = field_value(&window, "Opening value");
    let said = said_after(&mut window, 4, |window| {
        if let Some(confirm) = window.by_label("Add the property") {
            window.click(&confirm).idle(4);
        }
    });
    let why = "Give the property a name.";
    assert!(task_open(&window), "the task stays open");
    assert!(shown(&window).iter().any(|t| t == why), "said beside Name: {:?}", shown(&window));
    assert!(said.iter().any(|s| s == why), "and announced: {said:?}");
    assert_eq!(field_value(&window, "Opening value"), typed, "with what was typed");
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn cancel_after_typing_asks_first_and_keep_editing_gives_the_focus_back_to_cancel() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Cottage");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Cancel after typing asks first");
    press(&mut window, "Keep editing")?;
    assert!(window.by_label("Keep editing").is_none() && task_open(&window), "Keep editing keeps the task");
    assert_eq!(field_value(&window, "Name"), "Cottage", "with what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn back_and_escape_close_the_task_as_cancel_does_asking_first_only_after_typing() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(focused_name(&window).starts_with("Back to Home and debts"), "{}", focused_name(&window));
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed Back closes at once");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Name", "Cottage");
    press(&mut window, "Back to Home and debts")?;
    assert!(window.by_label("Keep editing").is_some(), "Back after typing asks first");
    press(&mut window, "Discard")?;
    assert!(!task_open(&window), "Discard closes the task");

    open_task(&mut window);
    assert_eq!(focused_name(&window), HEADING);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));

    open_task(&mut window);
    type_into(&mut window, "Name", "Cottage");
    assert!(focused_name(&window).starts_with("Name"), "the focus is in the field: {}", focused_name(&window));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field after typing asks, as Cancel does");
    assert!(!shell.borrow().model.unsaved(), "nothing was added");
    Ok(())
}

#[test]
fn choosing_another_property_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_property(&mut shell.borrow_mut().model, "cottage", "Cottage")?;
    window.idle(3);
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    press(&mut window, HOME)?;
    assert_eq!(field_value(&window, "Name"), HOME, "the fields show the property chosen");
    type_into(&mut window, "Name", "Renamed home");
    press(&mut window, "Cottage")?;
    assert!(window.by_label("Keep editing").is_some(), "choosing another asks before what was typed is dropped");
    press(&mut window, "Keep editing")?;
    assert_eq!(field_value(&window, "Name"), "Renamed home", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with(HOME), "and the choice made: {}", focused_name(&window));
    press(&mut window, "Cottage")?;
    press(&mut window, "Discard")?;
    assert_eq!(field_value(&window, "Name"), "Cottage", "Discard moves to the property chosen");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn a_property_chosen_shows_its_recorded_values_and_removing_it_is_previewed_first_and_closes_the_task() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    // A debt secured on the home: the preview says what its removal does to it.
    let debt = json!({
        "household": UK,
        "liability": {
            "id": "home-loan", "name": "Home loan", "kind": "Mortgage", "owners": [["ellis", 1.0]],
            "observations": [{ "as_of": { "year": 2026, "month": 4 }, "balance": 90000.0 }],
            "rate": [{ "from": { "year": 2026, "month": 4 }, "annual_rate": 0.04 }],
            "repayment": { "Term": { "ends": { "year": 2040, "month": 4 } } },
            "secured_on": HOME_ID,
        },
    });
    shell.borrow_mut().model.command(ADD_LIABILITY, debt)?;
    window.idle(3);
    open_task(&mut window);
    let chart = format!("Recorded values of {HOME}, in the money of each month");
    assert!(window.by_label(&chart).is_none(), "a new property has no values to show");
    press(&mut window, HOME)?;
    assert!(window.by_label("Save the changes").is_some(), "the confirm says what it does");
    assert!(window.by_label(&chart).is_some(), "the task shows the property's recorded values");
    let generation = shell.borrow().model.generation();
    press(&mut window, "Remove the property…")?;
    assert!(window.by_label("Keep it").is_some(), "the removal question asks first");
    let lines = shown(&window);
    assert!(lines.iter().any(|t| t.contains("home-loan")), "with what it changes: {lines:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "the preview changes nothing");
    press(&mut window, "Keep it")?;
    assert!(task_open(&window), "Keep it leaves the task open");
    let focused = focused_name(&window);
    assert!(focused.starts_with("Remove the property"), "with the focus back on Remove: {focused}");
    press(&mut window, "Remove the property…")?;
    press(&mut window, "Remove")?;
    let left = model_of(&mut shell.borrow_mut().model);
    assert!(!left.properties().iter().any(|p| p.id == HOME_ID), "the confirm removes it");
    assert!(!task_open(&window), "and closes the task");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes to the tile: {}", focused_name(&window));
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_or_the_what_if_mode_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Name", "Renamed home");
    let other = other_scenario(&shell.borrow().model).ok_or("another plan")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));

    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Name", "Renamed home");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
        window.idle(2);
    });
    assert!(!task_open(&window), "turning what-if on closes it too");
    assert!(said.iter().any(|s| s.contains("What-if was switched on, so the task was closed")), "{said:?}");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(false));
    window.idle(4);
    let kept = model_of(&mut shell.borrow_mut().model).properties().first().map(|p| p.name.clone());
    assert_eq!(kept.as_deref(), Some(HOME), "the name typed was saved nowhere");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed at all");
    Ok(())
}

#[test]
fn the_task_closes_when_another_household_opens_and_says_the_household_changed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, HomeDebtsIntent::OpenPropertyTask);
    assert!(model.property_task().is_some(), "the task opens");
    shell.apply(Intent::Open(Source::Sample));
    model.refresh(&mut shell);
    assert!(model.property_task().is_none(), "the task closed");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("household changed")), "it says the household changed: {said:?}");
    Ok(())
}

#[test]
fn two_properties_of_one_name_are_told_apart_and_the_task_names_each_control_once() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_property(&mut shell.borrow_mut().model, "home-2", HOME)?;
    window.idle(3);
    let items = model_of(&mut shell.borrow_mut().model).property_items();
    let mut names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), items.len(), "no two choices share a name: {names:?}");
    open_task(&mut window);
    let second = format!("{HOME} (2)");
    assert!(window.by_label(&second).is_some(), "the second is told apart by its place");
    press(&mut window, &second)?;
    assert_eq!(field_value(&window, "Name"), HOME, "and is the property of that name");
    let names = control_names(&window);
    assert_eq!(names.iter().filter(|n| *n == "Name").count(), 1, "the task has one Name: {names:?}");
    assert_eq!(shared_names(names), Vec::<String>::new(), "and no other name twice");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_task_closes_when_its_property_is_changed_elsewhere_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Name", "Renamed home");
    // The CLI, or Undo, changes the home while its task is open.
    let mut home = serde_json::to_value(
        model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.id == HOME_ID).ok_or("the home")?,
    )?;
    home["cost_basis"] = json!(123000.0);
    let said = said_after(&mut window, 4, |window| {
        let changed = shell.borrow_mut().model.command(UPDATE_PROPERTY, json!({ "household": UK, "property": home }));
        assert!(changed.is_ok(), "{changed:?}");
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed rather than undo that change on confirm");
    let closed = said.iter().find(|s| s.contains("This property was changed elsewhere, so its task was closed"));
    assert!(closed.is_some_and(|s| s.contains("not saved")), "and says so: {said:?}");
    assert!(said.iter().all(|s| !s.contains(HOME_ID)), "naming no id: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
    let kept = model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.id == HOME_ID).cloned();
    assert!(kept.is_some_and(|p| p.name == HOME && p.cost_basis.is_some()), "the change made elsewhere stands");
    Ok(())
}

#[test]
fn a_property_sharing_its_name_is_named_with_its_place_in_the_removal_question_and_what_is_said() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    add_property(&mut shell.borrow_mut().model, "home-2", HOME)?;
    window.idle(3);
    let second = format!("{HOME} (2)");
    open_task(&mut window);
    press(&mut window, &second)?;
    press(&mut window, "Remove the property…")?;
    let asked = shown(&window).iter().any(|t| t.starts_with(&format!("Remove {second}?")));
    assert!(asked, "the removal question names it so: {:?}", shown(&window));
    press(&mut window, "Keep it")?;
    press(&mut window, "Cancel")?;
    // A change to it is said with the same name.
    {
        let mut shell = shell.borrow_mut();
        let mut model = model_of(&mut shell.model);
        model.apply(&mut shell.model, HomeDebtsIntent::OpenPropertyTask);
        model.apply(&mut shell.model, HomeDebtsIntent::ChooseProperty(Some("home-2".to_owned())));
        let mut draft = model.property_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.cost_basis = Some(99_000.0);
        model.apply(&mut shell.model, HomeDebtsIntent::EditPropertyTask(draft));
        model.take_said();
        model.apply(&mut shell.model, HomeDebtsIntent::ConfirmPropertyTask);
        let said = model.take_said();
        assert!(said.iter().any(|s| *s == format!("Changed the property {second}.")), "{said:?}");
    }
    window.idle(3);

    open_task(&mut window);
    type_into(&mut window, "Name", HOME);
    let reached = tab_to(&mut window, "Add the property");
    assert!(focused_name(&window).starts_with("Add the property"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert!(said.iter().any(|s| s.contains(&format!("Added the property {HOME} (3)."))), "{said:?}");
    Ok(())
}

#[test]
fn a_value_recorded_elsewhere_leaves_the_task_open_with_what_was_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    type_into(&mut window, "Name", "Renamed home");
    let record = json!({
        "household": UK, "property": HOME_ID, "as_of": { "year": 2027, "month": 4 }, "value": 430000.0,
    });
    shell.borrow_mut().model.command(RECORD_PROPERTY_VALUE, record)?;
    window.idle(4);
    assert!(task_open(&window), "a value recorded elsewhere changes nothing the task holds");
    assert_eq!(field_value(&window, "Name"), "Renamed home", "and what was typed is kept");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the change is saved");
    let saved = model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.id == HOME_ID).cloned();
    let saved = saved.ok_or("the home")?;
    assert_eq!(saved.name, "Renamed home");
    assert!(saved.observations.len() > 1, "with the value recorded elsewhere kept: {:?}", saved.observations);
    Ok(())
}

#[test]
fn the_chosen_property_s_chart_sits_under_the_task_s_heading() -> Got<()> {
    let (_dir, mut window, _shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    let headings = headings_in_order(&window);
    let level = |name: &str| headings.iter().find(|(n, _)| n.starts_with(name)).and_then(|(_, level)| *level);
    let task = level(HEADING).ok_or("the task's heading")?;
    let chart = level("Recorded values of").ok_or("the chart's heading")?;
    assert!(chart > task, "the chart is deeper than the task's heading: {headings:?}");
    assert_eq!(skipped_levels(&headings), Vec::<String>::new(), "and no level is skipped");
    Ok(())
}

#[test]
fn a_switch_to_a_fixed_rate_held_without_its_rate_counts_as_typed_and_is_refused_beside_the_rate() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    let reached = tab_to(&mut window, "Value grows");
    assert!(focused_name(&window).starts_with("Value grows"), "{reached:?}");
    // Open the list, move to the next way (a fixed yearly rate) and pick it: the switch is held until it is typed.
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Yearly growth").is_some(), "the switch is held, waiting for the rate");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let why = "Type the yearly rate, or choose another way for the value to grow.";
    assert!(task_open(&window), "the confirm is refused");
    assert!(shown(&window).iter().any(|t| t == why), "beside the rate: {:?}", shown(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was saved");
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "the held switch counts as typed, so Cancel asks first");
    Ok(())
}

#[test]
fn a_new_property_s_opening_value_is_recorded_for_the_month_typed() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Cottage");
    type_into(&mut window, "Opening value", "250000");
    type_into(&mut window, "Month of the opening value", "2024-09");
    let reached = tab_to(&mut window, "Add the property");
    assert!(focused_name(&window).starts_with("Add the property"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "the property is added");
    let added = model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.name == "Cottage").cloned();
    let month = added.and_then(|p| p.latest().map(|o| o.as_of)).ok_or("its opening value")?;
    assert_eq!((month.year, month.month), (2024, 9), "recorded for the month typed");
    Ok(())
}

#[test]
fn a_lowest_growth_above_the_highest_is_refused_beside_the_lowest() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    press(&mut window, "Advanced: about this property")?;
    type_into(&mut window, "Lowest yearly growth", "5");
    type_into(&mut window, "Highest yearly growth", "2");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(task_open(&window), "the confirm is refused");
    let tree = window.tree();
    let lowest = window.by_label("Lowest yearly growth").ok_or("the lowest growth")?;
    let said = tree.description_of(lowest.node).unwrap_or_default().to_owned();
    assert!(said.starts_with("Lowest yearly growth is above highest yearly growth"), "said beside it: {said:?}");
    assert!(!shell.borrow().model.unsaved(), "nothing was saved");
    Ok(())
}

#[test]
fn the_task_closes_when_its_property_s_owner_changes_elsewhere() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    open_task(&mut window);
    press(&mut window, HOME)?;
    assert!(window.by_label("Save the changes").is_some(), "the home is chosen");
    // Another screen, the CLI or Undo makes the home one person's alone while its task is open.
    let mut home = serde_json::to_value(
        model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.id == HOME_ID).ok_or("the home")?,
    )?;
    home["owners"] = json!([["ellis", 1.0]]);
    let said = said_after(&mut window, 4, |window| {
        let changed = shell.borrow_mut().model.command(UPDATE_PROPERTY, json!({ "household": UK, "property": home }));
        assert!(changed.is_ok(), "{changed:?}");
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed, so its confirm can't put the old owners back");
    let closed = "This property was changed elsewhere, so its task was closed.";
    assert!(said.iter().any(|s| s == closed), "and says so, nothing having been typed: {said:?}");
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
    let owners = model_of(&mut shell.borrow_mut().model).properties().iter().find(|p| p.id == HOME_ID).cloned();
    assert_eq!(owners.map(|p| p.owners.len()), Some(1), "the owner set elsewhere stands");
    Ok(())
}
