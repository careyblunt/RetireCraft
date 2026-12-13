//! Start's Rename, Duplicate and Delete of a household (docs/07 §11.8 item 2, #390), each through its operation, in a
//! data folder of the test's own.

use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, sample};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::shell::model::{Asking, ToastKind};
use retirecraft_ui::shell::start::StartRow;
use retirecraft_ui::shell::{
    Intent, Manage, ManageAnswer, Shell, ShellModel, Source, View, key_overrides, manage_label,
};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

/// A data folder holding two copies of the flat sample, "First household" and "Second household", and a file that is
/// not a household at all; and a shell over it with none open, on Start.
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
    std::fs::write(dir.path().join("households").join("broken.yaml"), "this: [is not, a household")?;
    let root = dir.path().to_path_buf();
    Ok((dir, ShellModel::new(move || Session::new(Store::new(root.clone())))))
}

fn rows(model: &ShellModel) -> Vec<StartRow> {
    model.start_rows().unwrap_or_default()
}

fn row(model: &ShellModel, id: &str) -> Option<StartRow> {
    rows(model).into_iter().find(|row| row.id == id)
}

/// Whether the household `id` has its file in the data folder.
fn on_disk(dir: &Path, id: &str) -> bool {
    dir.join("households").join(format!("{id}.yaml")).exists()
}

/// The files of the trash folder whose names start with `id`.
fn trashed(dir: &Path, id: &str) -> usize {
    let Ok(read) = std::fs::read_dir(dir.join(".trash")) else { return 0 };
    read.filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&format!("{id}-")))
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".yaml"))
        .count()
}

fn rename(model: &mut ShellModel, id: &str, name: &str) {
    model.apply(Intent::Manage(Manage::Rename, id.to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Rename(name.to_owned())));
    model.apply(Intent::Show(View::Start));
}

#[test]
fn rename_is_an_edit_that_undo_takes_back() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    rename(&mut model, "first", "Renamed household");
    assert!(model.managing().is_none(), "the question closed");
    assert_eq!(row(&model, "first").map(|r| r.name), Some("Renamed household".to_owned()));
    model.apply(Intent::Undo);
    let back = row(&model, "first").ok_or("first")?;
    assert_eq!(back.name, "First household", "undo restores the name");
    assert!(!back.unsaved, "{back:?}");
    Ok(())
}

#[test]
fn renaming_a_household_that_is_not_open_marks_it_unsaved_says_so_and_save_writes_it() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::Show(View::Start));
    model.take_toasts();
    rename(&mut model, "first", "Renamed household");
    let first = row(&model, "first").ok_or("first")?;
    assert!(first.unsaved && first.details.contains("unsaved"), "said in words on its row: {first:?}");
    let said = model.take_toasts();
    assert!(said.iter().any(|t| t.kind == ToastKind::Done && t.text.contains("unsaved")), "{said:?}");
    assert!(!row(&model, "second").ok_or("second")?.unsaved, "the open household is untouched");
    assert!(model.unsaved(), "Save is offered");
    model.apply(Intent::Save);
    let written = std::fs::read_to_string(dir.path().join("households").join("first.yaml"))?;
    assert!(written.contains("Renamed household"), "Save writes the new name");
    assert!(!row(&model, "first").ok_or("first")?.unsaved);
    Ok(())
}

#[test]
fn a_rename_made_with_no_household_open_is_asked_about_before_one_opens() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    rename(&mut model, "first", "Renamed household");
    assert!(model.household().is_none() && model.unsaved(), "the rename is unsaved, with nothing open");
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    let asked = model.pending().ok_or("the open waits for an answer, so the rename is not dropped unasked")?;
    assert!(asked.name.contains("Renamed household"), "the question names the household with the change: {asked:?}");
    Ok(())
}

#[test]
fn a_name_the_operation_refuses_keeps_the_question_open_and_says_why() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    model.apply(Intent::Manage(Manage::Rename, "first".to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Rename("   ".to_owned())));
    let waiting = model.managing().ok_or("the question stays open")?;
    assert!(waiting.refused.is_some(), "{waiting:?}");
    assert_eq!(row(&model, "first").map(|r| r.name), Some("First household".to_owned()), "nothing changed");
    Ok(())
}

#[test]
fn duplicate_adds_one_household_under_the_name_given() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    let before = rows(&model).len();
    model.apply(Intent::Manage(Manage::Duplicate, "first".to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Duplicate("Copied household".to_owned())));
    model.apply(Intent::Show(View::Start));
    let after = rows(&model);
    assert_eq!(after.len(), before + 1, "{after:?}");
    let copy = after.iter().find(|r| r.name == "Copied household").ok_or("the copy is listed")?;
    assert!(on_disk(dir.path(), &copy.id) && !copy.unsaved, "the copy is written at once: {copy:?}");
    Ok(())
}

#[test]
fn delete_moves_the_file_to_the_trash_and_cancel_leaves_it() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    let Some(Asking::Delete(preview)) = model.managing().map(|m| m.asking.clone()) else {
        return Err("the delete previews and asks".into());
    };
    assert!(!preview.unsaved && !preview.open && preview.unreadable.is_none(), "{preview:?}");
    model.apply(Intent::AnswerManage(ManageAnswer::Cancel));
    assert!(model.managing().is_none() && on_disk(dir.path(), "first"), "cancel leaves it");
    assert_eq!(trashed(dir.path(), "first"), 0);
    model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: false }));
    assert!(!on_disk(dir.path(), "first"), "the file is gone from the households");
    assert_eq!(trashed(dir.path(), "first"), 1, "and is in the trash folder");
    assert!(row(&model, "first").is_none(), "and from the list");
    Ok(())
}

#[test]
fn a_file_that_does_not_read_offers_delete_alone_and_its_preview_says_why() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    let broken = row(&model, "broken").ok_or("broken")?;
    assert!(broken.deletes() && !broken.renames(), "{broken:?}");
    model.apply(Intent::Manage(Manage::Rename, "broken".to_owned()));
    assert!(model.managing().is_none(), "no rename is asked");
    model.apply(Intent::Manage(Manage::Delete, "broken".to_owned()));
    let Some(Asking::Delete(preview)) = model.managing().map(|m| m.asking.clone()) else {
        return Err("the delete previews and asks".into());
    };
    assert!(preview.unreadable.is_some(), "{preview:?}");
    model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: false }));
    assert_eq!(trashed(dir.path(), "broken"), 1);
    Ok(())
}

#[test]
fn a_household_with_unsaved_changes_is_deleted_only_when_they_are_given_up() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    rename(&mut model, "first", "Renamed household");
    model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    let Some(Asking::Delete(preview)) = model.managing().map(|m| m.asking.clone()) else {
        return Err("the delete previews and asks".into());
    };
    assert!(preview.unsaved, "the preview says it has unsaved changes");
    model.take_toasts();
    model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: false }));
    assert!(on_disk(dir.path(), "first"), "kept without the discard");
    let said = model.take_toasts();
    assert!(said.iter().any(|t| t.kind == ToastKind::Error), "and the refusal is said: {said:?}");
    model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: true }));
    assert!(!on_disk(dir.path(), "first") && trashed(dir.path(), "first") == 1, "deleted with it");
    Ok(())
}

#[test]
fn deleting_the_open_household_closes_it_and_shows_start() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    model.apply(Intent::Show(View::Start));
    model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    let Some(Asking::Delete(preview)) = model.managing().map(|m| m.asking.clone()) else {
        return Err("the delete previews and asks".into());
    };
    assert!(preview.open, "the preview says it is open");
    model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: false }));
    assert_eq!(trashed(dir.path(), "first"), 1);
    assert_eq!((model.household(), model.view()), (None, View::Start), "nothing is open, and Start shows");
    assert!(!model.unsaved(), "nothing of it is left unsaved");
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

/// The names of the nodes of the window that contain `part`.
fn named(window: &Fixture, part: &str) -> Vec<String> {
    let tree = window.tree();
    tree.keys()
        .into_iter()
        .filter_map(|key| tree.name_of(key))
        .filter(|n| n.contains(part))
        .map(str::to_owned)
        .collect()
}

/// The names and descriptions of the window's nodes, in one text.
fn read_out(window: &Fixture) -> String {
    let tree = window.tree();
    let keys = tree.keys();
    let names = keys.iter().filter_map(|key| tree.name_of(*key));
    let descriptions = keys.iter().filter_map(|key| tree.description_of(*key));
    names.chain(descriptions).collect::<Vec<_>>().join("\n")
}

#[test]
fn what_if_hides_the_actions_and_says_why() -> Got<()> {
    let (_dir, mut model) = data_folder()?;
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::Show(View::Start));
    let (mut window, shell) = window_of(model);
    let delete = manage_label(Manage::Delete, "First household");
    assert!(window.by_label(&delete).is_some(), "offered outside the mode");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
    shell.borrow_mut().model.apply(Intent::Show(View::Start));
    window.idle(4);
    for what in [Manage::Rename, Manage::Duplicate, Manage::Delete] {
        assert!(window.by_label(&manage_label(what, "First household")).is_none(), "{what:?} is hidden");
    }
    let why = shell.borrow().model.manage_refusal().ok_or("the mode refuses")?;
    assert!(window.by_label(why).is_some(), "the reason is shown");
    shell.borrow_mut().model.apply(Intent::Manage(Manage::Delete, "first".to_owned()));
    assert!(shell.borrow().model.managing().is_none(), "and asked for anyway, nothing is asked");
    Ok(())
}

#[test]
fn the_delete_question_is_read_from_the_accessibility_tree_and_escape_keeps_the_household() -> Got<()> {
    let (dir, model) = data_folder()?;
    let (mut window, shell) = window_of(model);
    // Each row names its actions with the household; a file that does not read offers Delete alone.
    assert!(!named(&window, &manage_label(Manage::Delete, "broken.yaml")).is_empty());
    assert!(named(&window, &manage_label(Manage::Rename, "broken.yaml")).is_empty());
    let delete = window.by_label(&manage_label(Manage::Delete, "First household")).ok_or("the row's Delete")?;
    window.click(&delete).idle(4);
    assert!(shell.borrow().model.managing().is_some(), "the question is open");
    let said = read_out(&window);
    for words in ["Delete First household?", "no unsaved changes", "trash folder"] {
        assert!(said.contains(words), "{words:?} is read out: {said}");
    }
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.managing().is_none(), "Escape closes it");
    assert!(on_disk(dir.path(), "first") && trashed(dir.path(), "first") == 0, "and keeps the household");
    assert!(window.focused().is_some(), "the focus is not lost");
    Ok(())
}

#[test]
fn the_keyboard_reaches_rename_from_the_row_and_the_name_typed_is_taken() -> Got<()> {
    let (_dir, model) = data_folder()?;
    let (mut window, shell) = window_of(model);
    // F6 goes rail, top bar, content: the content's first stop is the list. The rows are in id order.
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
    }
    let focused = |window: &Fixture| {
        let tree = window.tree();
        tree.name_of(tree.focused_key()).unwrap_or_default().to_owned()
    };
    for _ in 0..4 {
        if focused(&window).starts_with("First household") {
            break;
        }
        window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
    }
    assert!(focused(&window).starts_with("First household"), "{}", focused(&window));
    let rename = manage_label(Manage::Rename, "First household");
    for _ in 0..3 {
        if focused(&window) == rename {
            break;
        }
        window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    }
    assert_eq!(focused(&window), rename, "the row's actions are reached from it");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.managing().is_some(), "Enter asks for the name");
    assert!(focused(&window).starts_with("Name"), "the name field has the focus: {}", focused(&window));
    window.key(Key::A, Modifiers::COMMAND).type_text("Keyed household").idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let model = &shell.borrow().model;
    assert!(model.managing().is_none(), "Enter renames");
    assert_eq!(row(model, "first").map(|r| r.name), Some("Keyed household".to_owned()));
    Ok(())
}

/// The name of the node that has the focus.
#[test]
fn deleting_the_last_household_gives_the_focus_to_the_next_stop_on_start() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    // Leave one household: the others go first, without the window.
    for id in ["second", "broken"] {
        model.apply(Intent::Manage(Manage::Delete, id.to_owned()));
        model.apply(Intent::AnswerManage(ManageAnswer::Delete { discard_unsaved: false }));
    }
    model.apply(Intent::Show(View::Start));
    assert_eq!(rows(&model).len(), 1, "one household is left");
    let (mut window, shell) = window_of(model);
    let delete = window.by_label(&manage_label(Manage::Delete, "First household")).ok_or("the row's Delete")?;
    window.click(&delete).idle(4);
    let proceed = window.by_label("Delete").ok_or("the question's Delete")?;
    window.click(&proceed).idle(4);
    assert!(shell.borrow().model.managing().is_none() && trashed(dir.path(), "first") == 1, "it was deleted");
    assert!(rows(&shell.borrow().model).is_empty(), "the list is empty");
    // The next stop in Tab order has it: the Create a household button.
    let tree = window.tree();
    let focused = (tree.name_of(tree.focused_key()).map(str::to_owned), tree.role_of(tree.focused_key()));
    let expected = (Some("Create a household".to_owned()), Some(Role::Node(AccessRole::Button)));
    assert_eq!(focused, expected, "the focus is not lost with the row");
    Ok(())
}

#[test]
fn with_no_household_open_save_writes_a_rename_made_on_start() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    rename(&mut model, "first", "Renamed household");
    let (mut window, shell) = window_of(model);
    let save = window.by_label("Save changes").ok_or("Save is offered with no household open")?;
    window.click(&save).idle(4);
    let written = std::fs::read_to_string(dir.path().join("households").join("first.yaml"))?;
    assert!(written.contains("Renamed household"), "the click saved the new name");
    assert!(!shell.borrow().model.unsaved(), "nothing is left unsaved");
    Ok(())
}

#[test]
fn the_delete_question_of_an_unsaved_household_says_the_changes_are_lost_and_its_button_deletes() -> Got<()> {
    let (dir, mut model) = data_folder()?;
    rename(&mut model, "first", "Renamed household");
    let (mut window, _shell) = window_of(model);
    let delete = window.by_label(&manage_label(Manage::Delete, "Renamed household")).ok_or("the row's Delete")?;
    window.click(&delete).idle(4);
    let proceed = window.by_label("Delete and lose the changes").ok_or("the button says the changes are lost")?;
    window.click(&proceed).idle(4);
    assert!(!on_disk(dir.path(), "first") && trashed(dir.path(), "first") == 1, "the household is in the trash");
    Ok(())
}
