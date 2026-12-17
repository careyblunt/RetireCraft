//! The Spending screen's "Change the sustainable spending search" task (docs/ui-style-guide.md §3 and §4, docs/07
//! §7.10, #503): its tile, its one confirm, which hands the run its settings and runs it again, the places it belongs
//! to, and leaving it, by its view model and by keyboard in a window over the England UK sample.

use crate::accounts::{Got, focused_name, said_after, tab_to, window_over};
use crate::events::pick;
use crate::spending::{SEARCH_HEADING, SEARCH_TILE, landed, polled_until, quick_shell, screen};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::rule_task::RuleKind;
use retirecraft_ui::screens::search_task::{SearchIntent, search_tile_status};
use retirecraft_ui::screens::spending::{SpendingIntent, SpendingModel};
use retirecraft_ui::screens::spending_run::{Scope, Settings};
use retirecraft_ui::screens::spending_view::SpendingScreen;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The task's confirm.
const CONFIRM: &str = "Search again with these settings";
/// The share's field.
const SHARE: &str = "Share of simulated paths the level is to reach";
/// The choice of the spending scaled.
const SCOPE: &str = "Spending the search scales";
/// The choice that scales the discretionary spending only.
const DISCRETIONARY: &str = "Discretionary expenses only";

/// The spending window with its first run landed before it is drawn, so the page no longer changes under the keyboard,
/// and the run's "N new warnings" toast taken unshown: an open toast takes Escape first, as an open list does.
fn settled_window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::SpendingRule));
    assert!(polled_until(&mut model, landed), "the run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::SpendingRule);
    Ok((dir, window, shell))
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

/// Opens the task from its tile by keyboard: its heading takes the focus.
fn open_task(window: &mut Fixture) {
    let reached = tab_to(window, SEARCH_TILE);
    assert!(focused_name(window).starts_with(SEARCH_TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(focused_name(window), SEARCH_HEADING, "the tile opens the task, its heading taking the focus");
}

/// Whether the task is open: its confirm is on the screen.
fn task_open(window: &Fixture) -> bool {
    window.by_label(CONFIRM).is_some()
}

/// The texts the window shows.
fn texts(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The run's settings as the shell holds them.
fn settings(shell: &Rc<RefCell<Shell>>) -> Settings {
    shell.borrow().model.spending_settings()
}

#[test]
fn the_tile_says_the_settings_in_a_few_words_and_never_nothing_yet() {
    let all = search_tile_status(Settings::default(), Some(0.8));
    let other = search_tile_status(Settings { rate: Some(0.9), scope: Scope::DiscretionaryOnly, paths: None }, None);
    for status in [&all, &other] {
        assert!(matches!(status, TileStatus::Count(_)), "the settings are said, not Nothing yet: {status:?}");
    }
    assert!(all.text().contains("80%"), "the share the last result was searched at: {}", all.text());
    assert!(all.text().contains("default"), "said to be the default (docs/07 §7.10): {}", all.text());
    assert!(other.text().contains("90%"), "the share set: {}", other.text());
    assert!(!other.text().contains("default"), "a share set is not the default: {}", other.text());
    assert_ne!(all.text(), other.text(), "the spending scaled is said too");
    // Unknown until a result says it, the default share is not made up.
    let unknown = search_tile_status(Settings::default(), None).text();
    assert!(!unknown.contains('%'), "no share is named before a result says it: {unknown}");
}

#[test]
fn the_confirm_runs_the_search_again_with_the_settings_typed_and_nothing_changes_before_it() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    assert!(polled_until(&mut shell, landed), "the first run lands");
    let before = shell.spending_settings();
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
    let mut draft = model.search_task().map(|t| t.draft).ok_or("the task opens")?;
    assert_eq!((draft.rate, draft.scope), (before.rate, before.scope), "it starts from the run's settings");
    draft.rate = Some(0.9);
    draft.scope = Scope::DiscretionaryOnly;
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
    assert_eq!(shell.spending_settings(), before, "the draft changes nothing");
    let run = shell.spending().ok_or("the run")?;
    assert!(!run.running() && run.settings() == before, "and starts no run");
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Confirm));
    assert!(model.search_task().is_none(), "the task closes: {:?}", model.problem());
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Changed the settings of the search")), "and says so: {said:?}");
    let now = shell.spending_settings();
    assert_eq!((now.rate, now.scope), (Some(0.9), Scope::DiscretionaryOnly), "the run asks for what was typed");
    assert_eq!(now.paths, before.paths, "and keeps the paths it draws");
    assert!(polled_until(&mut shell, landed), "the search runs again and lands");
    let ran = shell.spending().and_then(|r| r.landed().map(|l| l.settings));
    assert_eq!(ran, Some(now), "at the settings typed");
    assert!(!shell.unsaved(), "they are the run's, so nothing of the household changes");
    Ok(())
}

#[test]
fn the_task_opens_and_closes_without_the_problem_the_hub_showed() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    // A refused removal leaves a problem on the hub. The rule's inline editor that made one here is a task of its own
    // now (#502).
    model.apply(&mut shell, SpendingIntent::AskRemove("no-such-expense".to_owned()));
    assert!(model.problem().is_some(), "the hub shows a problem");
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
    assert!(model.search_task().is_some(), "the task opens");
    assert!(model.problem().is_none(), "without the hub's problem: {:?}", model.problem());
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Close));
    assert!(model.search_task().is_none() && model.problem().is_none(), "and closes without one");
    Ok(())
}

#[test]
fn settings_confirmed_by_keyboard_are_said_in_the_live_region_and_the_focus_goes_back_to_the_tile() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let before = settings(&shell);
    let status_before: Vec<String> = texts(&window).into_iter().filter(|t| t.contains("of paths,")).collect();
    open_task(&mut window);
    assert!(
        field_value(&window, SHARE).contains("80"),
        "the share shows the one searched at: {}",
        field_value(&window, SHARE)
    );
    type_into(&mut window, SHARE, "90");
    pick(&mut window, SCOPE, DISCRETIONARY)?;
    assert_eq!(settings(&shell), before, "nothing changes before the confirm");
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(
        said.iter().any(|s| s.starts_with("Changed the settings of the search")),
        "the live region says so: {said:?}"
    );
    window.idle(4);
    assert!(!task_open(&window), "the task closes");
    assert!(
        focused_name(&window).starts_with(SEARCH_TILE),
        "the focus goes back to the tile: {}",
        focused_name(&window)
    );
    let now = settings(&shell);
    assert!(now.rate.is_some_and(|r| (r - 0.9).abs() < 1e-9) && now.scope == Scope::DiscretionaryOnly, "{now:?}");
    let status_now: Vec<String> = texts(&window).into_iter().filter(|t| t.contains("of paths,")).collect();
    assert!(!status_now.is_empty() && status_now != status_before, "the tile says the new settings: {status_now:?}");
    Ok(())
}

#[test]
fn a_share_outside_what_the_search_takes_is_refused_beside_it_and_what_was_typed_is_kept() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let before = settings(&shell);
    open_task(&mut window);
    pick(&mut window, SCOPE, DISCRETIONARY)?;
    for typed in ["0", "101"] {
        let said = said_after(&mut window, 4, |window| type_into(window, SHARE, typed));
        assert!(said.iter().any(|s| s.contains("outside what")), "{typed}% is refused, and said: {said:?}");
        assert!(texts(&window).iter().any(|t| t.contains("outside what")), "and shown beside the share");
        assert!(task_open(&window), "the task stays open");
        assert_eq!(field_value(&window, SCOPE), DISCRETIONARY, "with what was typed");
    }
    assert_eq!(settings(&shell), before, "nothing was changed");
    Ok(())
}

#[test]
fn cancel_back_and_escape_ask_first_after_typing_and_close_at_once_with_nothing_typed() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    let before = settings(&shell);
    // Cancel after typing asks; Keep editing gives the focus back to Cancel.
    open_task(&mut window);
    type_into(&mut window, SHARE, "90");
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let keep = window.by_label("Keep editing").ok_or("Cancel after typing asks first")?;
    window.click(&keep).idle(4);
    assert!(task_open(&window) && field_value(&window, SHARE).contains("90"), "Keep editing keeps what was typed");
    assert!(focused_name(&window).starts_with("Cancel"), "the focus goes back to Cancel: {}", focused_name(&window));
    // Back asks too; Discard closes the task with nothing changed.
    let reached = tab_to(&mut window, "Back to Spending");
    assert!(focused_name(&window).starts_with("Back to Spending"), "Tab reaches Back: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        if let Some(discard) = window.by_label("Discard") {
            window.click(&discard);
        }
    });
    assert!(!task_open(&window), "Discard closes the task");
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and says so: {said:?}");
    window.idle(4);
    assert!(
        focused_name(&window).starts_with(SEARCH_TILE),
        "the focus goes back to the tile: {}",
        focused_name(&window)
    );
    // Opened again, nothing is typed: Escape on the heading closes it at once.
    open_task(&mut window);
    assert!(field_value(&window, SHARE).contains("80"), "the task opens afresh: {}", field_value(&window, SHARE));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(!task_open(&window) && window.by_label("Keep editing").is_none(), "Escape closes it without asking");
    assert!(focused_name(&window).starts_with(SEARCH_TILE), "after Escape: {}", focused_name(&window));
    // Escape in a field after typing asks, as Cancel does.
    open_task(&mut window);
    type_into(&mut window, SHARE, "90");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_some(), "Escape in the field asks first");
    // Escape with the question open answers only the question: it keeps what was typed.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep editing").is_none(), "Escape closes the question");
    assert!(task_open(&window) && field_value(&window, SHARE).contains("90"), "and leaves the task as it was");
    assert_eq!(settings(&shell), before, "nothing was changed throughout");
    Ok(())
}

/// The id of a scenario of the open household other than the one shown.
fn other_scenario(shell: &ShellModel) -> Option<String> {
    let first = shell.scenario()?.to_owned();
    let reading = read_household(shell).ok()?;
    reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first)
}

/// Opens the task, types a share, then does `change` to the shell: the task closes, says `words` and that what was
/// typed was not saved, the tile takes the focus, and the run's settings are those `change` left.
fn closes_on(
    window: &mut Fixture,
    shell: &Rc<RefCell<Shell>>,
    words: &str,
    change: impl FnOnce(&mut ShellModel),
) -> Got<()> {
    open_task(window);
    type_into(window, SHARE, "90");
    let mut left = None;
    let said = said_after(window, 4, |window| {
        let mut shell = shell.borrow_mut();
        change(&mut shell.model);
        left = Some(shell.model.spending_settings());
        drop(shell);
        window.idle(2);
    });
    assert!(!task_open(window), "the task closed: {words}");
    let closed = said.iter().any(|s| s.contains(words) && s.contains("not saved"));
    assert!(closed, "and says so, and that what was typed was not saved: {said:?}");
    window.idle(2);
    assert!(focused_name(window).starts_with(SEARCH_TILE), "the tile takes the focus: {}", focused_name(window));
    assert_eq!(Some(settings(shell)), left, "nothing typed reached the run");
    Ok(())
}

#[test]
fn the_task_closes_when_its_plan_changes_or_what_if_is_switched() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    for on in [true, false] {
        let words = if on { "What-if was switched on" } else { "What-if was switched off" };
        closes_on(&mut window, &shell, words, |model| model.apply(Intent::SetWhatIf(on)))?;
    }
    let other = other_scenario(&shell.borrow().model).ok_or("another scenario")?;
    closes_on(&mut window, &shell, "The plan changed", |model| model.apply(Intent::SelectScenario(other)))?;
    Ok(())
}

#[test]
fn the_task_closes_when_its_settings_are_changed_elsewhere() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    // The automation interface sets the share.
    closes_on(&mut window, &shell, "changed elsewhere", |model| {
        let next = Settings { rate: Some(0.7), ..model.spending_settings() };
        model.set_spending_settings(next);
    })?;
    assert_eq!(settings(&shell).rate, Some(0.7), "the change made elsewhere stands");
    Ok(())
}

#[test]
fn a_link_to_add_an_expense_keeps_the_task_with_something_typed_and_says_why() -> Got<()> {
    let (_dir, mut window, shell) = settled_window()?;
    open_task(&mut window);
    type_into(&mut window, SHARE, "90");
    shell.borrow_mut().model.ask_form(AddForm::Expense);
    window.idle(4);
    assert!(task_open(&window) && field_value(&window, SHARE).contains("90"), "what was typed is kept");
    assert_eq!(shell.borrow().model.view(), View::SpendingRule, "the kept task's tab is shown (#508)");
    assert_eq!(focused_name(&window), SEARCH_HEADING, "and the task's heading takes the focus");
    let shown = texts(&window);
    assert!(shown.iter().any(|t| t.starts_with("Change the sustainable spending search is still open")), "{shown:?}");
    // With nothing typed, it gives way to the expense task.
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    if let Some(discard) = window.by_label("Discard") {
        window.click(&discard).idle(4);
    }
    open_task(&mut window);
    shell.borrow_mut().model.ask_form(AddForm::Expense);
    window.idle(4);
    assert!(!task_open(&window), "the search task gives way");
    assert_eq!(shell.borrow().model.view(), View::Expenses, "the link lands on Expenses (#508)");
    assert!(window.by_label("Add the expense").is_some(), "to the expense task");
    Ok(())
}

/// The lead's ruling: at the reference window size, 1920×1080, the tiles are seen without scrolling (ui-style-guide
/// §2). The search's tile sits beside the rule's tile, as the Spending rule hub (#509) has it.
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
    let region = bounds("Spending rule").ok_or("the screen's region")?;
    let tile = bounds(SEARCH_TILE).ok_or("the tile's panel")?;
    // In view means inside the screen's own region, above the status bar, not merely inside the window (#498 review).
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert!(tile.top() >= region.top() && tile.bottom() <= region.bottom(), "the tile is in view: {tile:?} {region:?}");
    Ok(())
}

/// The data folder, the window, the shell, and the flag that lands the run, of [`unpolled_window`].
type Unpolled = (tempfile::TempDir, Fixture, Rc<RefCell<ShellModel>>, Rc<Cell<bool>>);

/// The Spending screen alone over the UK shell, with nothing polling the shell: its run lands only once the flag
/// returned is set, so a test can open the task before a result says the default share.
fn unpolled_window() -> Got<Unpolled> {
    let (dir, shell) = quick_shell()?;
    let shell = Rc::new(RefCell::new(shell));
    let land = Rc::new(Cell::new(false));
    let (shown, landing) = (shell.clone(), land.clone());
    let mut screen = SpendingScreen::default();
    let mut window = Fixture::new(move |ui| {
        let mut shell = shown.borrow_mut();
        if landing.get()
            && let Some(run) = shell.spending()
        {
            run.wait();
        }
        screen.show(ui, &mut shell, View::SpendingRule);
    });
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    Ok((dir, window, shell, land))
}

#[test]
fn the_share_shows_the_default_once_a_result_says_it_with_the_task_open() -> Got<()> {
    let (_dir, mut window, _shell, land) = unpolled_window()?;
    open_task(&mut window);
    let before = field_value(&window, SHARE);
    assert!(!before.chars().any(|c| c.is_ascii_digit()), "no share is made up before a result says it: {before}");
    land.set(true);
    window.idle(4);
    assert!(task_open(&window), "the task stays open as the run lands");
    let after = field_value(&window, SHARE);
    assert!(after.contains("80"), "the share shows the one the result was searched at: {after}");
    let shown = texts(&window);
    assert!(shown.iter().any(|t| t.contains("80%") && t.contains("default")), "said to be the default: {shown:?}");
    Ok(())
}

#[test]
fn a_share_typed_before_a_result_lands_is_kept_and_confirmed() -> Got<()> {
    let (_dir, mut window, shell, land) = unpolled_window()?;
    open_task(&mut window);
    let reached = tab_to(&mut window, SHARE);
    assert!(focused_name(&window).starts_with(SHARE), "Tab reaches the share: {reached:?}");
    // Typed, not yet committed, when the run lands.
    window.key(Key::A, Modifiers::COMMAND).type_text("93").idle(1);
    land.set(true);
    window.idle(4);
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(field_value(&window, SHARE).contains("93"), "what was typed stays: {}", field_value(&window, SHARE));
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let rate = shell.borrow().spending_settings().rate;
    assert!(rate.is_some_and(|r| (r - 0.93).abs() < 1e-9), "the share typed is the one searched at: {rate:?}");
    Ok(())
}

#[test]
fn a_result_landing_does_not_fill_the_share_while_the_user_is_in_it() -> Got<()> {
    let (_dir, mut window, _shell, land) = unpolled_window()?;
    open_task(&mut window);
    let reached = tab_to(&mut window, SHARE);
    assert!(focused_name(&window).starts_with(SHARE), "Tab reaches the share: {reached:?}");
    land.set(true);
    window.idle(4);
    let held = field_value(&window, SHARE);
    assert!(!held.chars().any(|c| c.is_ascii_digit()), "nothing is put under the caret: {held}");
    window.key(Key::Tab, Modifiers::NONE).idle(4);
    let after = field_value(&window, SHARE);
    assert!(after.contains("80"), "once the user leaves it, the default shows: {after}");
    Ok(())
}

#[test]
fn the_default_shown_is_not_taken_as_typed() -> Got<()> {
    let (_dir, mut window, shell, land) = unpolled_window()?;
    open_task(&mut window);
    land.set(true);
    window.idle(4);
    assert!(field_value(&window, SHARE).contains("80"), "the default shows: {}", field_value(&window, SHARE));
    // Through the share and on, as a keyboard user passes it, then the confirm.
    let reached = tab_to(&mut window, SHARE);
    assert!(focused_name(&window).starts_with(SHARE), "Tab reaches the share: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    let reached = tab_to(&mut window, CONFIRM);
    assert!(focused_name(&window).starts_with(CONFIRM), "Tab reaches the confirm: {reached:?}");
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(said.iter().any(|s| s == "Nothing was changed."), "nothing was typed: {said:?}");
    assert_eq!(shell.borrow().spending_settings().rate, None, "the share stays the default, not a set 80%");
    Ok(())
}

#[test]
fn a_confirm_of_the_scope_alone_leaves_the_share_the_default() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    assert!(polled_until(&mut shell, landed), "a result says the default share");
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
    let mut draft = model.search_task().map(|t| t.draft).ok_or("the task opens")?;
    draft.scope = Scope::DiscretionaryOnly;
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Confirm));
    let now = shell.spending_settings();
    assert_eq!(now.scope, Scope::DiscretionaryOnly, "the scope is set");
    assert_eq!(now.rate, None, "and the share stays the operation's default, none being written in");
    Ok(())
}

#[test]
fn an_unchanged_confirm_says_nothing_was_changed_and_runs_nothing() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    assert!(polled_until(&mut shell, landed), "the first run lands");
    let before = shell.spending_settings();
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
    model.take_said();
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Confirm));
    assert!(model.search_task().is_none(), "the task closes");
    let said = model.take_said();
    assert!(said.iter().any(|s| s == "Nothing was changed."), "and says nothing was changed: {said:?}");
    assert!(!said.iter().any(|s| s.starts_with("Changed the settings")), "not that it changed: {said:?}");
    assert_eq!(shell.spending_settings(), before, "the settings are as they were");
    assert!(shell.spending().is_some_and(|r| !r.running()), "and no run starts");
    Ok(())
}

#[test]
fn settings_changed_elsewhere_close_a_task_with_nothing_typed() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
    model.take_said();
    let next = Settings { rate: Some(0.7), ..shell.spending_settings() };
    shell.set_spending_settings(next);
    model.refresh(&shell);
    assert!(model.search_task().is_none(), "the task closes, though nothing was typed");
    let said = model.take_said();
    assert!(said.iter().any(|s| s.contains("changed elsewhere") && !s.contains("not saved")), "{said:?}");
    Ok(())
}

/// A task of the Spending screen, for the one-at-a-time tests.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    Expense,
    Rule,
    Search,
}

/// Asks for `task`, as its tile or a link does.
fn ask(model: &mut SpendingModel, shell: &mut ShellModel, task: Task) {
    let intent = match task {
        Task::Expense => SpendingIntent::OpenExpenseTask,
        Task::Rule => SpendingIntent::OpenRuleTask,
        Task::Search => SpendingIntent::Search(SearchIntent::Open),
    };
    model.apply(shell, intent);
}

/// Whether `task` is open, and the note at its top saying why it was kept.
fn open_with(model: &SpendingModel, task: Task) -> Option<Option<String>> {
    match task {
        Task::Expense => model.expense_task().map(|t| t.kept.clone()),
        Task::Rule => model.rule_task().map(|t| t.kept.clone()),
        Task::Search => model.search_task().map(|t| t.kept.clone()),
    }
}

/// Types something in `task`, which is open.
fn type_in(model: &mut SpendingModel, shell: &mut ShellModel, task: Task) {
    match task {
        Task::Expense => {
            if let Some(mut draft) = model.expense_task().map(|t| t.draft.clone()) {
                draft.name = "Travel".to_owned();
                model.apply(shell, SpendingIntent::EditExpense(draft));
            }
        }
        Task::Rule => {
            if let Some(mut draft) = model.rule_task().map(|t| t.draft.clone()) {
                draft.kind = match draft.kind {
                    RuleKind::None => RuleKind::Guardrail,
                    RuleKind::Guardrail => RuleKind::None,
                };
                model.apply(shell, SpendingIntent::EditRule(draft));
            }
        }
        Task::Search => {
            if let Some(mut draft) = model.search_task().map(|t| t.draft) {
                draft.scope = Scope::DiscretionaryOnly;
                model.apply(shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
            }
        }
    }
}

#[test]
fn one_task_at_a_time_each_gives_way_to_another_or_is_kept_with_what_was_typed() -> Got<()> {
    let tasks = [Task::Expense, Task::Rule, Task::Search];
    for open in tasks {
        for asked in tasks.into_iter().filter(|t| *t != open) {
            let (_dir, mut shell) = quick_shell()?;
            let mut model = screen(&mut shell);
            // With nothing typed, the open task gives way.
            ask(&mut model, &mut shell, open);
            assert!(open_with(&model, open).is_some(), "{open:?} opens");
            ask(&mut model, &mut shell, asked);
            assert!(open_with(&model, open).is_none(), "{open:?} with nothing typed gives way to {asked:?}");
            assert!(open_with(&model, asked).is_some(), "{asked:?} opens in its place");
            ask(&mut model, &mut shell, Task::Expense);
            model.apply(&mut shell, SpendingIntent::CloseExpenseTask);
            model.apply(&mut shell, SpendingIntent::CloseRuleTask);
            model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Close));
            // With something typed, it is kept and says why, and the other does not open over it.
            ask(&mut model, &mut shell, open);
            type_in(&mut model, &mut shell, open);
            model.take_said();
            ask(&mut model, &mut shell, asked);
            assert!(open_with(&model, asked).is_none(), "{asked:?} does not open over {open:?} with something typed");
            let kept = open_with(&model, open).ok_or(format!("{open:?} is kept"))?;
            assert!(kept.is_some(), "{open:?} says why at its top");
            let said = model.take_said();
            assert!(said.iter().any(|s| s.contains("still open")), "{open:?} says why in the live region: {said:?}");
        }
    }
    Ok(())
}
