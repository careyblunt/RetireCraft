//! Start's list of the saved households (docs/07 §11.2, §9.2; #389): every household of the data folder, a file that
//! does not read named with its reason, the open one marked, and opening one through the same path as any open.

use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::theme::TextSize;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, sample, scenarios};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::shell::start::{StartRow, empty_line};
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

/// A data folder holding two copies of the flat sample, "First household" and "Second household", a file that is not a
/// household at all and one written by a newer version of the app; and a shell over it with none open, on Start.
fn data_folder() -> Got<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let store = Store::new(dir.path());
    for (id, name) in [("first", "First household"), ("second", "Second household")] {
        let mut household = sample::household()?;
        household.id = id.to_owned();
        household.name = name.to_owned();
        household.sample = false;
        store.save(&household, None)?;
    }
    let households = dir.path().join("households");
    std::fs::write(households.join("broken.yaml"), "this: [is not, a household")?;
    // A copy of a household whose schema version is past this build's.
    let newer = std::fs::read_to_string(households.join("first.yaml"))?;
    let newer = newer.replacen("schema_version:", "schema_version: 9999\nold_schema_version:", 1);
    std::fs::write(households.join("later.yaml"), newer)?;
    let root = dir.path().to_path_buf();
    Ok((dir, ShellModel::new(move || Session::new(Store::new(root.clone())))))
}

fn rows(model: &ShellModel) -> Vec<StartRow> {
    model.start_rows().unwrap_or_default()
}

fn row<'a>(rows: &'a [StartRow], id: &str) -> Option<&'a StartRow> {
    rows.iter().find(|row| row.id == id)
}

#[test]
fn start_lists_each_household_and_names_each_file_that_does_not_read_with_its_reason() -> Got<()> {
    let (_dir, model) = data_folder()?;
    let rows = rows(&model);
    for (id, name) in [("first", "First household"), ("second", "Second household")] {
        let found = row(&rows, id).ok_or(id)?;
        assert_eq!(found.name, name);
        assert!(found.opens() && !found.open && !found.unsaved, "{found:?}");
    }
    // Neither file is left out: each is named by its file, can't be opened, and says why in its own words.
    let broken = row(&rows, "broken").ok_or("the damaged file is listed")?;
    let later = row(&rows, "later").ok_or("the newer file is listed")?;
    for unreadable in [broken, later] {
        assert!(unreadable.name.ends_with(".yaml") && unreadable.name.starts_with(&unreadable.id), "{unreadable:?}");
        assert!(!unreadable.opens(), "{unreadable:?}");
    }
    let (broken_why, later_why) = (broken.reason.as_deref().unwrap_or(""), later.reason.as_deref().unwrap_or(""));
    assert_ne!(broken_why, later_why, "each reason comes from its own error");
    assert!(later_why.contains("newer version of RetireCraft"), "{later_why}");
    Ok(())
}

#[test]
fn a_household_opened_is_marked_open_and_its_unsaved_changes_are_said_in_words() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::Show(View::Start));
    let clean = rows(&model);
    let clean = row(&clean, "second").ok_or("second")?.clone();
    assert!(clean.open && !clean.unsaved, "{clean:?}");
    let renamed = model.command(
        scenarios::RENAME_SCENARIO,
        json!({ "household": "second", "id": sample::SCENARIO, "name": "Renamed" }),
    );
    assert!(renamed.is_ok(), "{renamed:?}");
    model.apply(Intent::Show(View::Start));
    let rows = rows(&model);
    let (first, second) = (row(&rows, "first").ok_or("first")?, row(&rows, "second").ok_or("second")?);
    assert!(second.open && second.unsaved, "{second:?}");
    assert!(!first.open && !first.unsaved, "{first:?}");
    // Not colour alone: the words of the row change with each state, open and then unsaved.
    assert!(clean.details.len() > first.details.len(), "{clean:?}");
    assert!(second.details.starts_with(&clean.details) && second.details.len() > clean.details.len(), "{second:?}");
    Ok(())
}

/// The shell over `model`, in a window, drawn for a few frames.
fn window_of(model: ShellModel) -> (Fixture, Rc<RefCell<Shell>>) {
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    (fixture, shell)
}

/// The names of the nodes of the window that start with `start`.
fn named(window: &Fixture, start: &str) -> Vec<String> {
    let tree = window.tree();
    tree.keys()
        .into_iter()
        .filter_map(|key| tree.name_of(key))
        .filter(|n| n.starts_with(start))
        .map(str::to_owned)
        .collect()
}

#[test]
fn choosing_a_household_on_start_opens_it_and_start_then_marks_it_open() -> Got<()> {
    let (_dir, model) = data_folder()?;
    let (mut window, shell) = window_of(model);
    // Each row is named by the household's name and then its details; the damaged file by its file, with its reason.
    let row_name = named(&window, "Second household").into_iter().find(|n| n.len() > "Second household".len());
    let row_name = row_name.ok_or("the row is named by the household's name, then its details")?;
    assert!(!named(&window, "broken.yaml").is_empty(), "the damaged file is on the screen");
    // Its whole reason is read out, whatever the screen cuts off.
    let reason = rows(&shell.borrow().model).into_iter().find(|row| row.id == "broken").and_then(|row| row.reason);
    let reason = reason.ok_or("the damaged file has a reason")?;
    let tree = window.tree();
    let said = tree.keys().into_iter().filter(|key| tree.name_of(*key).is_some_and(|n| n.starts_with("broken.yaml")));
    let said: Vec<String> = said.filter_map(|key| tree.description_of(key)).map(str::to_owned).collect();
    assert!(said.iter().any(|d| d.contains(&reason)), "{said:?}");
    let target = window.by_label(&row_name).ok_or("the row is a control")?;
    window.click(&target).idle(4);
    assert_eq!(shell.borrow().model.household(), Some("second"), "the household chosen is open");
    assert_ne!(shell.borrow().model.view(), View::Start, "and shown");
    shell.borrow_mut().model.apply(Intent::Show(View::Start));
    window.idle(4);
    // The row's name grows by the words that say it is open.
    let marked = named(&window, &row_name).into_iter().any(|n| n.len() > row_name.len());
    assert!(marked, "the open household's row says so: {:?}", named(&window, "Second household"));
    Ok(())
}

#[test]
fn choosing_the_open_household_goes_to_it_and_neither_asks_nor_loses_its_unsaved_changes() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    let renamed = model.command(
        scenarios::RENAME_SCENARIO,
        json!({ "household": "second", "id": sample::SCENARIO, "name": "Renamed" }),
    );
    assert!(renamed.is_ok() && model.unsaved(), "{renamed:?}");
    model.apply(Intent::Show(View::Start));
    let (mut window, shell) = window_of(model);
    let row_name = named(&window, "Second household, ").into_iter().find(|n| !n.contains("data folder"));
    let target = row_name.and_then(|name| window.by_label(&name)).ok_or("the open household's row")?;
    window.click(&target).idle(4);
    let shell = shell.borrow();
    assert!(shell.model.pending().is_none(), "no question about its own unsaved changes");
    assert_eq!((shell.model.household(), shell.model.unsaved()), (Some("second"), true), "still open, still unsaved");
    assert_ne!(shell.model.view(), View::Start, "it is shown");
    Ok(())
}

#[test]
fn the_list_is_reached_by_f6_and_enter_opens_the_row_the_arrows_move_to() -> Got<()> {
    let (_dir, model) = data_folder()?;
    let (mut window, shell) = window_of(model);
    // F6 goes rail, top bar, content: the content's first stop is the list.
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
    }
    let tree = window.tree();
    let focused = tree.name_of(tree.focused_key()).unwrap_or_default().to_owned();
    assert!(focused.starts_with("Your households"), "F6 lands on the list: {focused}");
    // The rows are in id order: the damaged file first, then the first household. The arrows move along them.
    let mut reached = Vec::new();
    for _ in 0..4 {
        window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
        let tree = window.tree();
        let name = tree.name_of(tree.focused_key()).unwrap_or_default().to_owned();
        let done = name.starts_with("First household");
        reached.push(name);
        if done {
            break;
        }
    }
    assert!(reached.last().is_some_and(|n| n.starts_with("First household")), "the arrows reach the row: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.household(), Some("first"), "Enter opens the row the arrows moved to");
    Ok(())
}

#[test]
fn an_empty_data_folder_shows_the_empty_line() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    assert_eq!(model.start_rows().map(|rows| rows.len()), Ok(0));
    let (window, _shell) = window_of(model);
    assert!(window.by_label(empty_line()).is_some(), "Start says there are none");
    Ok(())
}

/// The bounds of the group named `name`: a panel of Start.
fn panel(window: &Fixture, name: &str) -> Option<craft::egui::Rect> {
    let tree = window.tree();
    tree.keys()
        .into_iter()
        .filter(|k| tree.name_of(*k) == Some(name) && tree.role_of(*k) == Some(Role::Node(AccessRole::Group)))
        .find_map(|k| tree.bounds_of(k))
}

#[test]
fn start_puts_open_above_create_and_sample_which_sit_side_by_side_as_high_as_each_other_when_wide_and_stack_when_narrow()
-> Got<()> {
    let (_dir, model) = data_folder()?;
    let (mut window, _shell) = window_of(model);
    // The wide cases are ones where the panels' own heights differ (the sample panel's line wraps, or the larger text
    // wraps it), so only the shared height lines their edges up.
    let cases = [(1100.0, TextSize::Small, true), (1280.0, TextSize::Large, true), (640.0, TextSize::Small, false)];
    for (width, text, side_by_side) in cases {
        window.text_size(text).window(vec2(width, 900.0)).idle(6);
        let width = format!("{width} at {text:?}");
        let open = panel(&window, "Open a household").ok_or("the Open panel is a group")?;
        let create = panel(&window, "Create a new household").ok_or("the Create panel is a group")?;
        let sample = panel(&window, "Open a sample household").ok_or("the Sample panel is a group")?;
        // Open is full width over both: neither short panel starts above its bottom, nor reaches past its sides.
        for short in [create, sample] {
            assert!(short.top() >= open.bottom(), "{width}: {short:?} is under {open:?}");
            assert!(short.left() >= open.left() - 0.5 && short.right() <= open.right() + 0.5, "{width}: {short:?}");
        }
        if side_by_side {
            assert!(create.right() <= sample.left(), "{width}: Create {create:?} is left of Sample {sample:?}");
            // Their edges line up: the shorter is as high as the taller.
            assert!((create.top() - sample.top()).abs() < 0.5, "{width}: tops line up: {create:?} {sample:?}");
            assert!((create.bottom() - sample.bottom()).abs() < 0.5, "{width}: bottoms line up: {create:?} {sample:?}");
        } else {
            assert!(create.bottom() <= sample.top(), "{width}: Create {create:?} is above Sample {sample:?}");
        }
    }
    Ok(())
}

#[test]
fn the_sample_choice_has_go_beside_it_and_opens_the_sample_chosen_not_always_the_first() -> Got<()> {
    let (_dir, model) = data_folder()?;
    let (mut window, shell) = window_of(model);
    // The choice holds the built-in sample first, then the registry's, by name; one past the first is chosen.
    let second = "Sample: England couple";
    // In the wide layout Go sits beside the choice, after it on the same line.
    let tree = window.tree();
    let combo = tree.keys().into_iter().find(|k| {
        tree.name_of(*k).is_some_and(|n| n.starts_with("Sample"))
            && tree.role_of(*k) == Some(Role::Node(AccessRole::ComboBox))
    });
    let combo = combo.and_then(|k| tree.bounds_of(k)).ok_or("the sample choice is a combo box")?;
    let go_button = tree
        .keys()
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Go") && tree.role_of(*k) == Some(Role::Node(AccessRole::Button)));
    let go_button = go_button.and_then(|k| tree.bounds_of(k)).ok_or("Go is a button")?;
    assert!(go_button.left() >= combo.right(), "Go {go_button:?} is right of the choice {combo:?}");
    assert!(
        go_button.top() < combo.bottom() && combo.top() < go_button.bottom(),
        "on the choice's line: {go_button:?} {combo:?}"
    );
    let choice = window.by_label("Sample").ok_or("the sample choice is drawn")?;
    window.click(&choice).idle(2);
    let item = window.by_label(second).ok_or(format!("the choice offers {second}"))?;
    window.click(&item).idle(4);
    let go = window.by_label("Go").ok_or("Go is drawn")?;
    window.click(&go).idle(4);
    assert_eq!(shell.borrow().model.household(), Some(sample::UK_ENGLAND_COUPLE), "Go opens the sample chosen");
    Ok(())
}
