//! The Households screen's "Change the household" task (docs/07 §11.2 "Start", §11.9, docs/ui-style-guide.md §4,
//! #457): a person's name, date of birth and pack facts, a second person added and one removed, over the England UK
//! sample, by its view model and by keyboard. The People section of the Income screen moved here; its tests with it.

use crate::accounts::{Got, UK, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::events::value_shown;
use crate::income::{control_names, shared_names};
use crate::overview::{disclosure, expanded};
use crate::uk::measured_window;
use craft::egui::{Event, Key, Modifiers, accesskit, vec2};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use craft::ui::testing::input::key_press;
use retirecraft_ops::{Session, call, edit, sample};
use retirecraft_store::Store;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::data::{Birth, FieldType, Kinds};
use retirecraft_ui::screens::household::{HouseholdIntent, HouseholdModel, PersonField};
use retirecraft_ui::screens::household_view::HouseholdScreen;
use retirecraft_ui::screens::income::IncomeModel;
use retirecraft_ui::shell::model::OpenAnswer;
use retirecraft_ui::shell::results::{Month, read};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, change_label, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The heading of the task.
const HEADING: &str = "Households: change the household";

/// The open household's name.
fn household_name(shell: &ShellModel) -> String {
    read_household(shell).map(|r| r.household.name).unwrap_or_default()
}

/// The task's view model over the shell's household.
fn model(shell: &ShellModel) -> HouseholdModel {
    let mut model = HouseholdModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

/// The shell over the UK household, on Start, in a window drawn for a few frames.
fn start() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window(View::Start)
}

/// Presses the open household's "Change" action on Start's list, as a screen reader presses it.
fn open_task(window: &mut Fixture, shell: &Rc<RefCell<Shell>>) {
    let change = change_label(&household_name(&shell.borrow().model));
    let action = window.by_label(&change);
    assert!(action.is_some(), "the open household's row offers {change}");
    if let Some(action) = action {
        window.click(&action).idle(4);
    }
}

/// Whether the task is open: its heading is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label(HEADING).is_some()
}

/// Whether the focus is on Start's list of households, where a closed task gives it back.
fn on_the_list(window: &Fixture, shell: &Rc<RefCell<Shell>>) -> bool {
    let focused = focused_name(window);
    focused.starts_with("Your households") || focused.starts_with(&household_name(&shell.borrow().model))
}

/// Types `text` into the field named `label`, by keyboard, and commits it.
fn type_into(window: &mut Fixture, label: &str, text: &str) {
    let reached = tab_to(window, label);
    assert!(focused_name(window).starts_with(label), "Tab reaches {label}: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

#[test]
fn the_open_household_s_row_opens_its_task_in_start_s_place_and_cancel_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    assert!(!task_open(&window), "Start shows its list");
    open_task(&mut window, &shell);
    assert!(task_open(&window), "the action opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    assert!(window.by_label("Your households").is_none(), "the task takes Start's place");
    assert_eq!(shell.borrow().model.view(), View::Start, "in the same menu entry");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the task screen too");
    let names = control_names(&window);
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two controls share a name");
    for label in ["Name", "Date of birth", "Remove the person…", "Save the changes", "Cancel"] {
        assert!(names.iter().any(|n| n.starts_with(label)), "{label} is named by its label: {names:?}");
    }
    // A person's dates in a plan are changed on Plans, not here.
    assert!(!names.iter().any(|n| n.starts_with("Life expectancy")), "no plan's dates here: {names:?}");
    window.key(Key::Tab, Modifiers::NONE).idle(1);
    assert!(focused_name(&window).starts_with("Back to Households"), "Tab goes on: {}", focused_name(&window));
    let reached = tab_to(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "with nothing typed it closes at once");
    assert!(on_the_list(&window, &shell), "the focus goes back to the list: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn only_the_open_household_s_row_offers_the_task() -> Got<()> {
    let (dir, model) = uk_shell()?;
    let mut other = sample::household()?;
    other.id = "other".to_owned();
    other.name = "Other household".to_owned();
    other.sample = false;
    Store::new(dir.path()).save(&other, None)?;
    let mut model = model;
    model.apply(Intent::Show(View::Start));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let open = household_name(&shell.borrow().model);
    assert!(window.by_label(&change_label(&open)).is_some(), "the open household's row offers it");
    assert!(window.by_label(&change_label("Other household")).is_none(), "a household not open does not");
    Ok(())
}

#[test]
fn leaving_the_task_after_typing_asks_first_and_with_nothing_typed_does_not() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    open_task(&mut window, &shell);
    type_into(&mut window, "Name", "Renamed");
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
    assert!(on_the_list(&window, &shell), "the focus goes back to the list: {}", focused_name(&window));
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");

    // Opened again, nothing is typed: Escape on the heading closes it at once.
    open_task(&mut window, &shell);
    assert_eq!(focused_name(&window), HEADING);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    Ok(())
}

#[test]
fn a_name_and_a_date_of_birth_are_saved_only_once_confirmed_and_the_task_returns_to_the_list() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    let first = model(&shell.borrow().model).people().first().cloned().ok_or("a person")?;
    open_task(&mut window, &shell);
    let generation = shell.borrow().model.generation();
    type_into(&mut window, "Name", "Renamed");
    // A year earlier: the pension claims the sample makes stay at or after the State Pension age.
    type_into(&mut window, "Date of birth", "1967-03-10");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing is changed before the confirm");
    let reached = tab_to(&mut window, "Save the changes");
    assert!(focused_name(&window).starts_with("Save the changes"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(!task_open(&window), "the task closes: {said:?}");
    assert!(on_the_list(&window, &shell), "the focus goes back to the list: {}", focused_name(&window));
    assert!(said.iter().any(|s| s.contains("Renamed")), "and says what changed: {said:?}");
    let now = model(&shell.borrow().model).people().iter().find(|p| p.id == first.id).cloned().ok_or("still there")?;
    assert_eq!(now.name, "Renamed", "the name is saved, under the same id");
    assert_ne!(now.birth, first.birth, "and the date of birth");
    assert_eq!(now.pack, first.pack, "the pack's facts are kept");
    Ok(())
}

#[test]
fn a_task_closes_when_its_plan_changes_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model(&shell);
    model.apply(&mut shell, HouseholdIntent::Open);
    let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task opens")?;
    draft.name = "Renamed".to_owned();
    model.apply(&mut shell, HouseholdIntent::Edit(draft));
    let reading = read_household(&shell)?;
    let shown = shell.scenario().map(str::to_owned);
    let other = reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| Some(s) != shown.as_ref());
    shell.apply(Intent::SelectScenario(other.ok_or("another scenario")?));
    model.refresh(&shell);
    assert!(model.task().is_none(), "the task closed");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("The plan changed") && s.contains("not saved")), "{said:?}");
    assert!(!shell.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn a_task_closes_when_what_if_is_switched_on_or_off_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model(&shell);
    for on in [true, false] {
        model.apply(&mut shell, HouseholdIntent::Open);
        let mut draft = model.task().map(|t| t.draft.clone()).ok_or("the task opens")?;
        draft.name = "Renamed".to_owned();
        model.apply(&mut shell, HouseholdIntent::Edit(draft));
        model.take_said();
        shell.apply(Intent::SetWhatIf(on));
        assert_eq!(shell.what_if(), on, "what-if is switched");
        model.refresh(&shell);
        assert!(model.task().is_none(), "the task closed when what-if was switched to {on}");
        let said = model.take_said();
        let words = if on { "What-if was switched on" } else { "What-if was switched off" };
        assert!(said.iter().any(|s| s.contains(words) && s.contains("not saved")), "{said:?}");
        let names: Vec<String> = model.people().iter().map(|p| p.name.clone()).collect();
        assert!(!names.iter().any(|n| n == "Renamed"), "the name typed is in neither: {names:?}");
        assert!(shell.what_if_edits().is_empty() && !shell.unsaved(), "nothing is held or changed");
    }
    Ok(())
}

#[test]
fn another_person_chosen_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    let people = model(&shell.borrow().model).people().to_vec();
    let (first, second) = match people.as_slice() {
        [first, second, ..] => (first.clone(), second.clone()),
        _ => return Err("the couple has two people".into()),
    };
    open_task(&mut window, &shell);
    type_into(&mut window, "Name", "Renamed");
    // Tab arrives at the choice made; the arrows move to the other person, and Space chooses them.
    let to_other = |window: &mut Fixture| {
        let reached = tab_to(window, &first.name);
        assert!(focused_name(window).starts_with(&first.name), "Tab reaches the choice: {reached:?}");
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
        assert!(
            focused_name(window).starts_with(&second.name),
            "the arrow reaches {}: {}",
            second.name,
            focused_name(window)
        );
        window.key(Key::Space, Modifiers::NONE).idle(4);
    };
    to_other(&mut window);
    assert!(window.by_label("Keep editing").is_some(), "choosing another person after typing asks first");
    if let Some(keep) = window.by_label("Keep editing") {
        window.click(&keep).idle(4);
    }
    assert!(window.by_label("Keep editing").is_none() && task_open(&window), "Keep editing keeps the task");
    assert_eq!(value_shown(&window, "Name")?, "Renamed", "what was typed is kept");
    assert!(
        focused_name(&window).starts_with(&first.name),
        "the choice is put back, focused: {}",
        focused_name(&window)
    );
    to_other(&mut window);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    assert!(task_open(&window), "Discard stays in the task");
    assert_eq!(value_shown(&window, "Name")?, second.name, "and shows the other person's values");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed");
    Ok(())
}

#[test]
fn a_household_of_one_offers_no_removal_and_says_why() -> Got<()> {
    let (dir, mut model) = uk_shell()?;
    let gone = self::model(&model).people().last().cloned().ok_or("a second person")?;
    remove_what_they_own(&mut model, &gone.id)?;
    model.command(edit::REMOVE_PERSON, json!({ "household": UK, "id": gone.id, "confirm": true }))?;
    model.apply(Intent::Show(View::Start));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    open_task(&mut window, &shell);
    assert!(task_open(&window), "the task opens");
    assert!(window.by_label("Remove the person…").is_none(), "no removal is offered");
    let line = "The household's only person can't be removed: a household has one or two people.";
    assert!(window.by_label(line).is_some(), "a line says why");
    drop(dir);
    Ok(())
}

#[test]
fn a_task_closes_when_another_household_opens_and_says_the_household_changed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = model(&shell);
    model.apply(&mut shell, HouseholdIntent::Open);
    assert!(model.task().is_some(), "the task opens");
    shell.apply(Intent::Open(Source::Sample));
    model.refresh(&shell);
    assert!(model.task().is_none(), "the task closed");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("household changed")), "it says the household changed: {said:?}");
    Ok(())
}

/// Removes the accounts and entitlements person `who` owns, which keep a person from being removed.
fn remove_what_they_own(shell: &mut ShellModel, who: &str) -> Got<()> {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    let accounts = model.accounts().iter().filter(|a| a.owner == who).map(|a| (edit::REMOVE_ACCOUNT, a.id.clone()));
    let entitlements =
        model.entitlements().iter().filter(|e| e.owner == who).map(|e| (edit::REMOVE_ENTITLEMENT, e.id.clone()));
    for (op, id) in accounts.chain(entitlements).collect::<Vec<_>>() {
        shell.command(op, json!({ "household": UK, "id": id, "confirm": true }))?;
    }
    Ok(())
}

#[test]
fn a_person_is_removed_after_a_preview_of_what_goes_with_them_and_one_can_then_be_added() {
    let (_dir, mut shell) = uk_shell().expect("the UK household opens");
    let mut model = model(&shell);
    assert!(!model.can_add_person(), "the couple has room for no one else");
    let gone = model.people().last().cloned().expect("a second person");
    // While they own accounts the operation refuses, and the screen says so rather than asking.
    model.apply(&mut shell, HouseholdIntent::AskRemove(gone.id.clone()));
    assert!(model.removal().is_none() && model.problem().is_some(), "said why: {:?}", model.problem());
    remove_what_they_own(&mut shell, &gone.id).expect("their accounts and entitlements are removed");
    model.refresh(&shell);
    let generation = shell.generation();
    model.apply(&mut shell, HouseholdIntent::AskRemove(gone.id.clone()));
    let problem = model.problem().map(str::to_owned);
    let removal = model.removal().cloned().unwrap_or_else(|| panic!("the preview is shown: {problem:?}"));
    assert!(removal.name == gone.name && !removal.changes.is_empty(), "it says what goes with them: {removal:?}");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.apply(&mut shell, HouseholdIntent::ConfirmRemove);
    model.refresh(&shell);
    assert!(model.people().iter().all(|p| p.id != gone.id), "the confirm removes them");
    let mut income = IncomeModel::default();
    income.refresh(&mut shell);
    assert!(income.accounts().iter().all(|a| a.owner != gone.id), "and what was theirs");

    // The household's only person stays: asking says why and previews nothing.
    let only = model.people().first().cloned().expect("one person left");
    model.apply(&mut shell, HouseholdIntent::AskRemove(only.id.clone()));
    assert!(model.removal().is_none(), "nothing is previewed: {:?}", model.removal());
    let why = model.problem().unwrap_or_default();
    assert!(why.contains(&only.name) && why.contains("only person"), "it says they are the only person: {why}");

    // A new person needs a date of birth, a retirement month and a life expectancy: none is made up.
    assert!(model.can_add_person(), "there is room for one more");
    model.apply(&mut shell, HouseholdIntent::Open);
    model.apply(&mut shell, HouseholdIntent::Choose(None));
    let mut draft = model.task().map(|t| t.draft.clone()).expect("the task is on a new person");
    draft.name = "Robin".to_owned();
    model.apply(&mut shell, HouseholdIntent::Edit(draft.clone()));
    let generation = shell.generation();
    model.apply(&mut shell, HouseholdIntent::Confirm);
    let refused = model.task().and_then(|t| t.problem.clone());
    assert!(matches!(refused, Some((PersonField::Birth, _))), "said beside the date of birth: {refused:?}");
    assert_eq!(shell.generation(), generation, "nothing is made up");
    draft.birth = Some(Birth { year: 1970, month: 3, day: 14 });
    model.apply(&mut shell, HouseholdIntent::Edit(draft.clone()));
    model.apply(&mut shell, HouseholdIntent::Confirm);
    assert!(model.task().is_some_and(|t| t.problem.is_some()), "nor a plan's dates");
    assert_eq!(shell.generation(), generation, "nothing is made up");
    draft.retirement = Some(Month { year: 2035, month: 3 });
    draft.life_expectancy = Some(90);
    model.apply(&mut shell, HouseholdIntent::Edit(draft));
    model.apply(&mut shell, HouseholdIntent::Confirm);
    assert!(model.problem().is_none(), "{:?}", model.problem());
    assert!(model.task().is_none(), "the task closes once they are added");
    model.refresh(&shell);
    let added = model.people().iter().find(|p| p.name == "Robin").cloned().expect("the new person is added");
    let scenarios = &model.reading().expect("read").household.scenarios;
    assert!(scenarios.iter().all(|s| s.people.contains_key(&added.id)), "every scenario gives them a retirement");
    let mut income = IncomeModel::default();
    income.refresh(&mut shell);
    assert!(
        income.timeline_rows().iter().any(|r| r.label == "Robin" && !r.items.is_empty()),
        "and they are on the timeline"
    );
}

#[test]
fn a_person_is_added_by_keyboard_once_there_is_room() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    let people = self::model(&model);
    let gone = people.people().last().map(|p| p.id.clone()).ok_or("a second person")?;
    remove_what_they_own(&mut model, &gone)?;
    let mut people = self::model(&model);
    people.apply(&mut model, HouseholdIntent::AskRemove(gone));
    people.apply(&mut model, HouseholdIntent::ConfirmRemove);
    let left = people.people().first().map(|p| p.name.clone()).ok_or("one person left")?;
    model.apply(Intent::Show(View::Start));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    open_task(&mut window, &shell);
    // The first question offers a new person now there is room: Tab reaches the choice made, the arrows move on.
    let reached = tab_to(&mut window, &left);
    assert!(focused_name(&window).starts_with(&left), "Tab reaches the choice made: {reached:?}");
    for _ in 0..4 {
        if focused_name(&window).starts_with("A new one") {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(&window).starts_with("A new one"), "the arrows reach a new one: {}", focused_name(&window));
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(window.by_label("Add the person").is_some(), "the confirm says what it does");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    assert_eq!(shared_names(control_names(&window)), Vec::<String>::new(), "no two controls share a name");
    type_into(&mut window, "Name", "Robin");
    type_into(&mut window, "Date of birth", "1970-02-01");
    type_into(&mut window, "Retirement month", "2035-02");
    type_into(&mut window, "Life expectancy", "90");
    let reached = tab_to(&mut window, "Add the person");
    assert!(focused_name(&window).starts_with("Add the person"), "Tab reaches the add button: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(6);
    assert!(!task_open(&window), "the task closes");
    assert!(on_the_list(&window, &shell), "the focus goes back to the list: {}", focused_name(&window));
    let people = self::model(&shell.borrow().model);
    assert!(people.people().iter().any(|p| p.name == "Robin"), "Robin is added");

    // The second person fills the household: the task offers no new one, and says why.
    open_task(&mut window, &shell);
    assert!(window.by_label("A new one").is_none(), "the household is full");
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("one or two people")), "and the task says why: {texts:?}");
    Ok(())
}

#[test]
fn a_person_s_pack_facts_are_a_form_built_from_the_pack_s_fields_and_a_typed_one_is_saved() {
    let (dir, mut window, shell) = start().expect("the window opens");
    let kinds =
        call(shell.borrow().model.session(), edit::LIST_KINDS, json!({ "household": UK })).and_then(read::<Kinds>);
    let fields = kinds.expect("list_kinds reads as Kinds").person_fields.fields;
    assert!(!fields.is_empty(), "the UK pack keeps facts about a person");
    let (advanced, basic): (Vec<_>, Vec<_>) = fields.iter().partition(|f| f.advanced);
    assert!(!advanced.is_empty(), "the UK pack's person facts are advanced (#428)");
    let has_control = |window: &Fixture, label: &str| control_names(window).iter().any(|n| n.starts_with(label));
    // The task opens on the first person: a control for each basic field, named by its label, and the advanced ones
    // folded away under "Advanced", closed, for no person in the sample has a value for one.
    open_task(&mut window, &shell);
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

    // An amount typed into a money field is written to the person's pack under the field's name, once confirmed.
    let money = fields.iter().find(|f| matches!(f.ty, FieldType::Money { .. })).expect("a money field");
    type_into(&mut window, &money.label_key, "1500");
    assert!(!shell.borrow().model.unsaved(), "nothing is changed before the confirm");
    tab_to(&mut window, "Save the changes");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.unsaved(), "the change was made");
    let people = model(&shell.borrow().model);
    let person = people.people().first().expect("a person");
    let written = person.pack.get(money.name.as_str()).and_then(serde_json::Value::as_f64);
    assert_eq!(written, Some(1500.0), "{}", person.pack);

    // Opened again over the person with a value in the fold, it starts open. The user may close it again, value and
    // all. When a value comes back to it, by Redo here, it opens on its own and says so, so nothing set is hidden.
    open_task(&mut window, &shell);
    assert_eq!(expanded(&window, "Advanced"), Some(true), "a fold holding a value starts open");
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
    reopened.apply(Intent::Show(View::Start));
    let again = Rc::new(RefCell::new(Shell::new(reopened)));
    let shown = again.clone();
    let mut fresh = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fresh.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    open_task(&mut fresh, &again);
    assert_eq!(expanded(&fresh, "Advanced"), Some(true), "a fold holding a value starts open");
}

#[test]
fn a_group_of_a_person_s_pack_facts_is_a_form_whose_edit_is_saved_under_the_group() -> Got<()> {
    // The US pack's "Already this year" is a group of amounts for a plan that starts part way through a year. It is a
    // real input, so it is drawn as its fields and saved as one value, not shown as a sentence that it can't be changed.
    let (_dir, shell_model) = sample_shell(sample::US_ILLINOIS_COUPLE)?;
    let kinds = call(shell_model.session(), edit::LIST_KINDS, json!({ "household": sample::US_ILLINOIS_COUPLE }))
        .and_then(read::<Kinds>)?;
    let group = kinds
        .person_fields
        .fields
        .iter()
        .find(|f| matches!(f.ty, FieldType::Group { .. }))
        .ok_or("the US pack asks a group of each person")?;
    let FieldType::Group { fields: inner, .. } = &group.ty else { return Err("a group".into()) };
    let first = inner.fields.first().ok_or("the group has fields")?;
    let (mut window, shell) = window_over(shell_model, View::Start);
    open_task(&mut window, &shell);
    if expanded(&window, "Advanced") != Some(true) {
        tab_to(&mut window, "Advanced");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    assert_eq!(expanded(&window, "Advanced"), Some(true), "the fold opens: {:?}", control_names(&window));
    let has_control = |window: &Fixture, label: &str| control_names(window).iter().any(|n| n.starts_with(label));
    assert!(has_control(&window, &first.label_key), "the group's {} has a control", first.label_key);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(
        !texts.iter().any(|t| t.contains("can't be changed on this screen")),
        "nothing is said to be fixed: {texts:?}"
    );
    type_into(&mut window, &first.label_key, "1200");
    tab_to(&mut window, "Save the changes");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let people = model(&shell.borrow().model);
    let written = people
        .people()
        .iter()
        .filter_map(|p| p.pack.get(group.name.as_str()))
        .filter_map(|g| g.get(first.name.as_str()))
        .filter_map(serde_json::Value::as_f64)
        .collect::<Vec<_>>();
    assert_eq!(written, [1200.0], "the amount is saved inside the group, for the one person edited");
    Ok(())
}

/// A screen reader closes the fold in the same frame a value typed into it commits: the fold takes the value as its own
/// edit, not as one that came from outside it, so it stays closed and says nothing (#436 review).
#[test]
fn the_fold_closed_by_a_screen_reader_as_a_value_commits_stays_closed() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let kinds = call(shell.session(), edit::LIST_KINDS, json!({ "household": UK })).and_then(read::<Kinds>)?;
    let label = "Lump sum allowance used";
    let field = kinds.person_fields.fields.iter().find(|f| f.label_key == label).map(|f| f.name.clone());
    let field = field.ok_or("the UK pack asks it")?;
    let screen = Rc::new(RefCell::new(HouseholdScreen::default()));
    screen.borrow_mut().open(&mut shell);
    let shown = screen.clone();
    let mut window = measured_window(shell, move |ui, shell| {
        shown.borrow_mut().show(ui, shell);
    });
    let reached = tab_to(&mut window, "Advanced");
    assert!(focused_name(&window).starts_with("Advanced"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(expanded(&window, "Advanced"), Some(true), "Enter opens it");
    let reached = tab_to(&mut window, label);
    assert!(focused_name(&window).starts_with(label), "Tab reaches it: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("1500").idle(1);
    let header = disclosure(&window, "Advanced").ok_or("the fold's disclosure")?;
    let close = Event::AccessKitActionRequest(accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(header.node.raw()),
        data: None,
    });
    let said = said_after(&mut window, 6, |w| {
        w.frame(vec![key_press(Key::Enter, Modifiers::NONE), close]);
    });
    let held = screen.borrow().model.task().and_then(|t| t.draft.pack.get(&field).and_then(serde_json::Value::as_f64));
    assert_eq!(held, Some(1500.0), "the value committed in that frame");
    assert_eq!(expanded(&window, "Advanced"), Some(false), "the fold stays closed");
    assert!(!said.iter().any(|s| s.starts_with("Advanced")), "and says nothing of opening: {said:?}");
    Ok(())
}

#[test]
fn a_sample_with_no_row_on_start_opens_its_task_from_a_button_that_takes_the_focus_back() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    model.apply(Intent::Open(Source::Registry(UK.to_owned())));
    assert!(model.is_sample(), "the sample is open, held in memory");
    model.apply(Intent::Show(View::Start));
    let rows = model.start_rows().unwrap_or_default();
    assert!(rows.iter().all(|row| !row.open), "the sample has no row of its own");
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let change = change_label(&household_name(&shell.borrow().model));
    let reached = tab_to(&mut window, &change);
    assert!(focused_name(&window).starts_with(&change), "Tab reaches {change}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(task_open(&window), "it opens the task");
    assert_eq!(focused_name(&window), HEADING, "the focus is on the task's heading");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window), "Escape closes it, nothing typed");
    assert!(focused_name(&window).starts_with(&change), "the focus goes back to it: {}", focused_name(&window));
    Ok(())
}

#[test]
fn a_date_is_written_with_its_whole_year_in_each_region_and_day_and_month_keep_their_order() {
    // en-US writes a short date with two digits of year (4/14/66), which reads as 1966 or 2066. Every date written by
    // `date_text` carries all four digits; en-GB, which already did, is unchanged.
    let _us = crate::RegionGuard::set("en-US");
    let us = retirecraft_ui::format::date_text(1966, 4, 14);
    assert!(us.contains("1966") && us.starts_with('4'), "month first, whole year: {us}");
    drop(_us);
    let _gb = crate::RegionGuard::set("en-GB");
    let gb = retirecraft_ui::format::date_text(1966, 4, 14);
    assert!(gb.contains("1966") && gb.starts_with("14"), "day first, whole year: {gb}");
}

#[test]
fn typing_in_the_open_task_makes_closing_ask_and_say_so() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    open_task(&mut window, &shell);
    assert!(shell.borrow_mut().model.ask_close(), "nothing typed yet: closes at once");
    type_into(&mut window, "Name", "Renamed");
    window.idle(2);
    let mut shell = shell.borrow_mut();
    assert!(!shell.model.ask_close(), "typing not confirmed makes the window ask");
    assert!(shell.model.dropped().iter().any(|l| l == "What was typed and not yet confirmed is not saved."));
    Ok(())
}

#[test]
fn a_task_left_on_another_screen_of_a_household_no_longer_open_is_not_counted() -> Got<()> {
    let (_dir, mut window, shell) = start()?;
    open_task(&mut window, &shell);
    type_into(&mut window, "Name", "Renamed");
    shell.borrow_mut().model.apply(Intent::Show(View::Accounts));
    window.idle(4);
    shell.borrow_mut().model.apply(Intent::Open(Source::Sample));
    shell.borrow_mut().model.apply(Intent::AnswerOpen(OpenAnswer::DontSave));
    window.idle(4);
    assert!(
        shell.borrow_mut().model.ask_close(),
        "nothing is typed for the household open: {:?}",
        shell.borrow().model.dropped()
    );
    Ok(())
}
