//! The Spending screen's "Add or change an expense" task (docs/ui-style-guide.md §3 and §4, #501): its tile, its first
//! question, its one confirm, and leaving it, by its view model and by keyboard in a window over the England UK sample.

use crate::accounts::{Got, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::spending::{
    HEADING, TILE, add_discretionary, charted, choose_expense, drawn_until, polled_until, quick_shell, screen,
    spending_window, task_draft,
};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::data::SpendingClass;
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::spending::SpendingIntent;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use std::cell::RefCell;
use std::rc::Rc;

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

/// Opens the task from its tile by keyboard: its heading takes the focus.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, TILE);
    assert!(focused_name(window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(focused_name(window), HEADING, "the tile opens the task, its heading taking the focus");
}

/// Whether the task is open: its confirm for a new expense, or for one chosen, is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label("Add the expense").is_some() || window.by_label("Save the changes").is_some()
}

/// The names of the current plan's expenses.
fn expense_names(shell: &Rc<RefCell<Shell>>) -> Vec<String> {
    screen(&mut shell.borrow_mut().model).expenses().iter().map(|s| s.name.clone()).collect()
}

/// The spending window with its first run landed before it is drawn, so the page no longer changes under the keyboard,
/// and the run's "N new warnings" toast taken unshown: an open toast takes Escape first, as an open list does.
fn settled_window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::Expenses));
    assert!(polled_until(&mut model, charted), "the chart's run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::Expenses);
    Ok((dir, window, shell))
}

#[test]
fn the_tile_counts_the_expenses_and_the_first_question_tells_two_of_one_name_apart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let before = model.expenses().len();
    assert!(matches!(model.expense_tile_status(), TileStatus::Count(_)), "the sample has expenses");
    add_discretionary(&mut model, &mut shell, "Holidays", 3_000.0);
    model.take_said();
    add_discretionary(&mut model, &mut shell, "Holidays", 1_000.0);
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Added the expense Holidays (2)")), "said as it is listed: {said:?}");
    model.refresh(&shell);
    let status = model.expense_tile_status().text();
    let counted = status.split_whitespace().next().and_then(|n| n.parse::<usize>().ok());
    assert_eq!(counted, Some(before + 2), "the status counts every expense: {status}");
    assert!(status.ends_with("expenses"), "in the collection's own word: {status}");
    let names: Vec<String> = model.expense_items().into_iter().map(|item| item.name).collect();
    assert!(names.contains(&"Holidays (1)".to_owned()) && names.contains(&"Holidays (2)".to_owned()), "{names:?}");
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "no two choices share a name: {names:?}");
    Ok(())
}

#[test]
fn with_no_expense_the_tile_says_nothing_yet() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let ids: Vec<String> = model.expenses().iter().map(|s| s.id.clone()).collect();
    for id in ids {
        model.apply(&mut shell, SpendingIntent::AskRemove(id));
        model.apply(&mut shell, SpendingIntent::ConfirmRemove);
    }
    model.refresh(&shell);
    assert_eq!(model.expense_tile_status(), TileStatus::Nothing);
    Ok(())
}

#[test]
fn changing_an_expense_saves_nothing_until_its_one_confirm_and_one_undo_takes_it_back() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let stream = model.expenses().first().map(|s| (*s).clone()).ok_or("an expense")?;
    let count = model.expenses().len();
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(stream.id.clone())));
    let mut draft = task_draft(&model).ok_or("the task is open")?;
    assert_eq!(draft.amount, Some(stream.annual_amount), "choosing it fills the fields with its values");
    assert!(!model.expense_task().is_some_and(|t| t.changed()), "and nothing is typed yet");
    // Two fields changed: each was saved as it was committed before (#501); now neither is until the confirm.
    let generation = shell.generation();
    draft.amount = Some(stream.annual_amount + 1_000.0);
    draft.class = SpendingClass::Discretionary;
    model.apply(&mut shell, SpendingIntent::EditExpense(draft));
    assert_eq!(shell.generation(), generation, "the draft changes nothing");
    model.apply(&mut shell, SpendingIntent::ConfirmExpense);
    assert!(model.expense_task().is_none(), "the task closes: {:?}", model.problem());
    model.refresh(&shell);
    let changed = model.expenses().into_iter().find(|s| s.id == stream.id).cloned().ok_or("the same expense")?;
    assert!(changed.annual_amount > stream.annual_amount && changed.class == SpendingClass::Discretionary);
    assert_eq!(model.expenses().len(), count, "and none is added");
    // One command: one Undo takes back both fields.
    shell.apply(Intent::Undo);
    model.refresh(&shell);
    let undone = model.expenses().into_iter().find(|s| s.id == stream.id).cloned();
    assert_eq!(undone.as_ref(), Some(&stream), "one undo takes the whole change back");
    Ok(())
}

#[test]
fn an_expense_added_by_keyboard_is_said_in_the_live_region_and_the_focus_goes_back_to_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let before = expense_names(&shell).len();
    open_task(&mut window);
    type_into(&mut window, "Name", "Travel");
    type_into(&mut window, "Yearly amount", "4000");
    assert!(!expense_names(&shell).contains(&"Travel".to_owned()), "nothing is added before the confirm");
    let reached = tab_to(&mut window, "Add the expense");
    assert!(focused_name(&window).starts_with("Add the expense"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(said.iter().any(|s| s.starts_with("Added the expense Travel")), "the live region says so: {said:?}");
    window.idle(4);
    assert!(!task_open(&window), "the task closes");
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    let names = expense_names(&shell);
    assert!(names.len() > before && names.contains(&"Travel".to_owned()), "it is added: {names:?}");
    Ok(())
}

#[test]
fn a_refused_confirm_keeps_what_was_typed_and_says_why_beside_the_amount() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let generation = shell.borrow().model.generation();
    open_task(&mut window);
    type_into(&mut window, "Name", "Travel");
    let reached = tab_to(&mut window, "Add the expense");
    assert!(focused_name(&window).starts_with("Add the expense"), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    let why = "Type the yearly amount.";
    assert!(said.iter().any(|s| s == why), "the refusal is said: {said:?}");
    assert!(task_open(&window), "the task stays open");
    assert_eq!(field_value(&window, "Name"), "Travel", "with what was typed");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == why), "and the task shows why: {texts:?}");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

#[test]
fn cancel_back_and_escape_ask_first_after_typing_and_close_at_once_with_nothing_typed() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let generation = shell.borrow().model.generation();
    // Cancel after typing asks; Keep editing gives the focus back to Cancel.
    open_task(&mut window);
    type_into(&mut window, "Name", "Travel");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let keep = window.by_label("Keep editing").ok_or("Cancel after typing asks first")?;
    window.click(&keep).idle(4);
    assert!(task_open(&window) && field_value(&window, "Name") == "Travel", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    // Back asks too; Discard closes the task with nothing changed.
    let reached = tab_to(&mut window, "Back to Expenses");
    assert!(focused_name(&window).starts_with("Back to Expenses"), "Tab reaches Back: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        if let Some(discard) = window.by_label("Discard") {
            window.click(&discard);
        }
    });
    assert!(!task_open(&window), "Discard closes the task");
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and says so: {said:?}");
    window.idle(4);
    assert!(focused_name(&window).starts_with(TILE), "the focus goes back to the tile: {}", focused_name(&window));
    // Opened again, nothing is typed: Escape on the heading closes it at once.
    open_task(&mut window);
    assert!(field_value(&window, "Name").is_empty(), "the task opens afresh, with nothing of the last draft");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(TILE), "after Escape: {}", focused_name(&window));
    // Escape in a field after typing asks, as Cancel does.
    open_task(&mut window);
    type_into(&mut window, "Name", "Travel");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field asks first");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed throughout");
    Ok(())
}

#[test]
fn choosing_another_expense_after_typing_asks_first_and_keep_editing_puts_the_choice_back() -> Got<()> {
    let (_dir, mut window, shell) = spending_window(View::Expenses)?;
    {
        let mut shell = shell.borrow_mut();
        let mut model = screen(&mut shell.model);
        add_discretionary(&mut model, &mut shell.model, "Hobbies", 2_000.0);
    }
    assert!(drawn_until(&mut window, &shell, charted), "the chart's run lands");
    window.idle(4);
    let generation = shell.borrow().model.generation();
    choose_expense(&mut window, "Living costs");
    type_into(&mut window, "Name", "Renamed costs");
    let radio = window.by_label("Hobbies").ok_or("the other expense's choice")?;
    window.click(&radio).idle(4);
    let keep = window.by_label("Keep editing").ok_or("choosing another asks before what was typed is dropped")?;
    window.click(&keep).idle(4);
    assert_eq!(field_value(&window, "Name"), "Renamed costs", "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with("Living costs"), "and the choice made: {}", focused_name(&window));
    let radio = window.by_label("Hobbies").ok_or("the other expense's choice")?;
    window.click(&radio).idle(4);
    let discard = window.by_label("Discard").ok_or("asked again")?;
    window.click(&discard).idle(4);
    assert_eq!(field_value(&window, "Name"), "Hobbies", "Discard moves to the expense chosen");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

#[test]
fn the_task_closes_when_its_plan_changes_and_what_was_typed_is_saved_into_neither() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    choose_expense(&mut window, "Living costs");
    type_into(&mut window, "Name", "Renamed costs");
    let other = other_scenario(&shell.borrow().model).ok_or("another scenario")?;
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.apply(Intent::SelectScenario(other.clone()));
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("The plan changed, so the task was closed") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    window.idle(2);
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
    assert!(!expense_names(&shell).contains(&"Renamed costs".to_owned()), "nothing was saved into {other}");
    assert!(!shell.borrow().model.unsaved(), "nothing was changed at all");
    Ok(())
}

#[test]
fn the_task_closes_when_what_if_is_switched_on_or_off_and_what_was_typed_is_not_saved() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    for on in [true, false] {
        choose_expense(&mut window, "Living costs");
        type_into(&mut window, "Name", "Renamed costs");
        let said = said_after(&mut window, 4, |window| {
            shell.borrow_mut().model.apply(Intent::SetWhatIf(on));
            window.idle(2);
        });
        assert_eq!(shell.borrow().model.what_if(), on, "what-if is switched");
        assert!(!task_open(&window), "the task closed when what-if was switched to {on}");
        let words = if on { "What-if was switched on" } else { "What-if was switched off" };
        let closed = said.iter().any(|s| s.contains(words) && s.contains("not saved"));
        assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
        window.idle(2);
        assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
        assert!(!expense_names(&shell).contains(&"Renamed costs".to_owned()), "the name typed is in neither");
        let model = &shell.borrow().model;
        assert!(model.what_if_edits().is_empty() && !model.unsaved(), "nothing is held");
    }
    Ok(())
}

#[test]
fn an_expense_changed_elsewhere_closes_its_task_and_says_so() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    choose_expense(&mut window, "Living costs");
    type_into(&mut window, "Name", "Renamed costs");
    let said = said_after(&mut window, 4, |window| {
        // Another screen, the CLI or Undo removes it.
        {
            let mut shell = shell.borrow_mut();
            let mut model = screen(&mut shell.model);
            let id = model.expenses().iter().find(|s| s.name == "Living costs").map(|s| s.id.clone());
            if let Some(id) = id {
                model.apply(&mut shell.model, SpendingIntent::AskRemove(id));
                model.apply(&mut shell.model, SpendingIntent::ConfirmRemove);
            }
        }
        window.idle(2);
    });
    assert!(!task_open(&window), "the task closed");
    let closed = said.iter().any(|s| s.contains("changed elsewhere") && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    window.idle(2);
    assert!(focused_name(&window).starts_with(TILE), "the tile takes the focus: {}", focused_name(&window));
    assert!(!expense_names(&shell).iter().any(|n| n == "Renamed costs" || n == "Living costs"), "nothing came back");
    Ok(())
}

#[test]
fn a_link_to_the_task_keeps_one_with_something_typed_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    open_task(&mut window);
    type_into(&mut window, "Name", "Travel");
    shell.borrow_mut().model.ask_form(AddForm::Expense);
    window.idle(4);
    assert_eq!(field_value(&window, "Name"), "Travel", "what was typed is kept");
    assert_eq!(focused_name(&window), HEADING, "and the task's heading takes the focus");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.starts_with("Add or change an expense is still open")), "it says why: {texts:?}");
    // With nothing typed, the link opens it afresh.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    shell.borrow_mut().model.ask_form(AddForm::Expense);
    window.idle(4);
    assert!(task_open(&window) && field_value(&window, "Name").is_empty(), "a new task opens empty");
    assert_eq!(focused_name(&window), HEADING, "its heading taking the focus");
    Ok(())
}

/// The lead's ruling: at the reference window size, 1920×1080, the tiles are seen without scrolling (ui-style-guide
/// §2). The tile sits where the list and the add button were, above the rule's editor, until the Expenses hub (#508).
#[test]
fn the_tile_is_in_view_without_scrolling_at_1920_by_1080() -> Got<()> {
    let (_dir, mut window, _shell) = settled_window()?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let tree = window.tree();
    let bounds = |name: &str| {
        tree.with_role(Role::Node(AccessRole::Group))
            .into_iter()
            .find(|k| tree.name_of(*k) == Some(name))
            .and_then(|k| tree.bounds_of(k))
    };
    let region = bounds("Expenses").ok_or("the screen's region")?;
    let tile = bounds(TILE).ok_or("the tile's panel")?;
    // In view means inside the screen's own region, above the status bar, not merely inside the window (#498 review).
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert!(tile.top() >= region.top() && tile.bottom() <= region.bottom(), "the tile is in view: {tile:?} {region:?}");
    Ok(())
}

#[test]
fn escape_with_the_removal_question_open_answers_only_the_question() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let generation = shell.borrow().model.generation();
    choose_expense(&mut window, "Living costs");
    let reached = tab_to(&mut window, "Remove the expense");
    assert!(focused_name(&window).starts_with("Remove the expense"), "Tab reaches Remove: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_some(), "the question is asked");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape closes the question");
    assert!(task_open(&window), "and leaves the task open on the expense");
    assert!(window.by_label("Keep editing").is_none(), "without asking about the task");
    assert_eq!(shell.borrow().model.generation(), generation, "nothing was changed");
    Ok(())
}
