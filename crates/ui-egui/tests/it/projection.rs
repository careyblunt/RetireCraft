//! The projection screen: the result it shows, the form that changes it, and what a keyboard and a screen reader reach
//! (docs/07 §11.2, §11.4; rules 15, 21).

use crate::accounts::said_after;
use crate::overview::open_fold;
use crate::uk::scrolled;
use crate::{QUICK_PATHS, RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Session, sample};
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::i18n::set_lang;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

fn screen() -> ProjectionScreen {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    if let Ok(household) = sample::household() {
        let _ = session.hold(household);
    }
    let mut screen = ProjectionScreen::new(session, sample::ID, sample::SCENARIO);
    // Few paths: no test waits on a run at the default size unless it needs one. The run goes on its own thread; a
    // test has no frames to wait through.
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    screen
}

/// The screen in a window, drawn for a few frames, and a handle to it.
fn window() -> (Fixture, Rc<RefCell<ProjectionScreen>>) {
    let screen = Rc::new(RefCell::new(screen()));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.window(vec2(1000.0, 1400.0)).idle(4);
    (fixture, screen)
}

fn names(fixture: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

fn total_tax(screen: &Rc<RefCell<ProjectionScreen>>) -> f64 {
    screen.borrow().output().map_or(f64::NAN, |o| o.summary.total_tax)
}

#[test]
fn the_chart_is_named_in_words_with_its_bands_and_the_share_of_paths_is_said_as_an_outcome() {
    let (mut window, _) = window();
    // The sources are one step away, behind the figures' disclosure (R18, #344).
    open_fold(&mut window, "Figures used");
    let images = names(&window, AccessRole::Image);
    assert!(
        images.iter().any(|name| name.contains("simulated paths") && name.contains("median")),
        "the chart's name says what it shows: {images:?}"
    );
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("simulated paths last to the end of the plan")), "{labels:?}");
    assert!(labels.iter().any(|l| l.contains("Dashed line")), "a key says what each mark is, not colour alone");
    assert!(labels.iter().any(|l| l.contains("not advice")), "the disclaimer is shown (R18)");
    assert!(labels.iter().any(|l| l.contains("test data")), "the figures name their source (R18)");
}

#[test]
fn every_control_has_a_name_and_the_runtime_finds_nothing_wrong() {
    let (window, _) = window();
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

#[test]
fn the_keyboard_reaches_the_form_and_the_year_and_moves_the_focus() {
    let (mut window, _) = window();
    let mut reached = Vec::new();
    for _ in 0..4 {
        window.key(Key::Tab, Modifiers::NONE);
        assert!(window.focused().is_some(), "egui's own focus moves with Tab");
        let tree = window.tree();
        reached.extend(tree.name_of(tree.focused_key()).map(str::to_owned));
    }
    assert!(reached.iter().any(|name| name.starts_with("Flat tax rate")), "the pack's field is reached: {reached:?}");
    assert!(reached.iter().any(|name| name.starts_with("Tax year")), "the year slider is reached: {reached:?}");
}

#[test]
fn the_year_slider_speaks_the_values_of_the_year_it_is_on() {
    let (mut window, _) = window();
    assert_eq!(window.by_role(Role::Node(AccessRole::Slider)).len(), 1, "one year slider");
    let focused = |window: &Fixture| {
        let tree = window.tree();
        (tree.name_of(tree.focused_key()).map(str::to_owned), tree.value_of(tree.focused_key()).map(str::to_owned))
    };
    for _ in 0..4 {
        window.key(Key::Tab, Modifiers::NONE);
        if focused(&window).0.is_some_and(|name| name.starts_with("Tax year")) {
            break;
        }
    }
    let (name, before) = focused(&window);
    assert!(name.is_some_and(|n| n.starts_with("Tax year")), "Tab reaches the year slider");
    assert!(before.as_deref().is_some_and(|v| v.contains("net worth")), "{before:?}");
    window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    let (_, after) = focused(&window);
    assert_ne!(after, before, "a step to the next year changes what is spoken");
}

#[test]
fn a_committed_edit_of_the_rate_projects_again_and_is_announced() {
    let (mut window, screen) = window();
    let before = total_tax(&screen);
    // A thousand paths from the edit on, so its run is still going when it is checked. The run that asking starts is
    // cancelled at once and taken, so none is going before the edit.
    screen.borrow_mut().set_paths(retirecraft_ops::project::DEFAULT_PATHS);
    screen.borrow_mut().cancel();
    screen.borrow_mut().wait();
    // The cancelled run leaves the single path without its fan, so the page is drawn again before the form is found.
    window.idle(2);
    let field = window.by_label("Flat tax rate");
    assert!(field.is_some(), "the form has the pack's rate field");
    if let Some(field) = field {
        window.click(&field);
    }
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE);
    assert!(screen.borrow().running(), "the edit starts a run off the window's thread");
    // The window keeps drawing while the run goes, and the frame that takes its result announces it.
    let mut said = take_output(window.ctx()).announcements;
    let landed = wait_until(RUN_TIMEOUT, || {
        if !screen.borrow().running() {
            return true;
        }
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
        false
    });
    assert!(landed, "the run lands within {RUN_TIMEOUT:?}");
    assert!(said.iter().any(|s| s.contains("Projection updated")), "the new result is announced: {said:?}");
    let after = total_tax(&screen);
    assert!(after > before, "a higher rate takes more tax: {before} then {after}");
}

#[test]
fn a_value_the_pack_refuses_is_said_with_its_path_and_the_last_result_stays() {
    let mut screen = screen();
    let before = screen.output().map(|o| o.summary.total_tax);
    screen.set_field("no_such_field", json!(1));
    screen.wait();
    assert_eq!(screen.failure().map(|f| f.code.as_str()), Some("invalid_plan"));
    assert!(screen.failure().is_some_and(|f| f.issues.iter().any(|(path, _)| path.contains("no_such_field"))));
    assert_eq!(screen.output().map(|o| o.summary.total_tax), before, "the last good result stays on screen");
}

/// The flat tax rate the shown result ran with.
fn rate(screen: &Rc<RefCell<ProjectionScreen>>) -> Option<serde_json::Value> {
    screen.borrow().output().and_then(|o| o.scenario_pack.get("rate").cloned())
}

/// Draws frames until the screen's run lands, collecting what was announced and each scenario value the screen showed.
fn until_landed(window: &mut Fixture, screen: &Rc<RefCell<ProjectionScreen>>) -> (Vec<String>, Vec<serde_json::Value>) {
    let (mut said, mut shown) = (take_output(window.ctx()).announcements, Vec::new());
    let landed = wait_until(RUN_TIMEOUT, || {
        if !screen.borrow().running() {
            return true;
        }
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
        shown.extend(rate(screen));
        false
    });
    assert!(landed, "the run lands within {RUN_TIMEOUT:?}");
    (said, shown)
}

#[test]
fn of_two_edits_in_a_row_only_the_second_lands_and_is_announced_once() {
    let (mut window, screen) = window();
    let before = rate(&screen);
    screen.borrow_mut().set_field("rate", json!(0.31));
    screen.borrow_mut().set_field("rate", json!(0.37));
    let (said, shown) = until_landed(&mut window, &screen);
    assert!(!screen.borrow().running());
    let rate = rate(&screen);
    assert_eq!(rate, Some(json!(0.37)), "the second edit's result is the one shown");
    assert!(shown.iter().all(|v| Some(v) == before.as_ref() || *v == json!(0.37)), "the first never landed: {shown:?}");
    let updates = said.iter().filter(|s| s.contains("Projection updated")).count();
    assert_eq!(updates, 1, "one announcement for the result that landed: {said:?}");
}

#[test]
fn a_run_that_lands_while_the_layout_is_measured_is_announced_once() {
    let mut screen = screen();
    screen.set_paths(50);
    screen.set_field("rate", json!(0.31));
    // The edit's run finishes before the window's first frame, whose scrolled layout is still being measured: the frame
    // that takes the run says it all the same (#212).
    let finished = wait_until(RUN_TIMEOUT, || !screen.working());
    assert!(finished, "the run finishes within {RUN_TIMEOUT:?}");
    let screen = Rc::new(RefCell::new(screen));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    window.window(vec2(1000.0, 1400.0));
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..2 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(!screen.borrow().running(), "the first frames take the run");
    let updates = said.iter().filter(|s| s.contains("Projection updated")).count();
    assert_eq!(updates, 1, "the run is announced, once: {said:?}");
}

#[test]
fn a_field_typed_in_while_a_run_goes_keeps_what_was_typed_when_the_run_lands() {
    let (mut window, screen) = window();
    // A thousand paths from the edit on, so its run is still going while the second value is typed. The run that
    // asking starts is cancelled at once and taken, so none is going before the edit.
    screen.borrow_mut().set_paths(retirecraft_ops::project::DEFAULT_PATHS);
    screen.borrow_mut().cancel();
    screen.borrow_mut().wait();
    // The cancelled run leaves the single path without its fan, so the page is drawn again before the form is found.
    window.idle(2);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE);
    assert!(screen.borrow().running());
    // A second value, typed and not yet committed.
    window.key(Key::A, Modifiers::COMMAND).type_text("42");
    until_landed(&mut window, &screen);
    window.idle(2);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the field is still there") };
    let value = window.tree().value_of(field.node).map(str::to_owned);
    assert!(value.as_deref().is_some_and(|v| v.contains("42")), "the draft being typed is kept: {value:?}");
    assert_eq!(rate(&screen), Some(json!(0.35)));
}

#[test]
fn the_disclaimer_shown_is_the_operation_s_in_english() {
    // The window shows its own translation of the disclaimer it knows by code; in English it must be the operation's
    // own words (R18). How later years get theirs is behind the figures' disclosure (#344).
    let (mut window, _) = window();
    open_fold(&mut window, "Figures used");
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l == retirecraft_ops::project::DISCLAIMER), "{labels:?}");
    assert!(labels.iter().any(|l| l.starts_with("Later tax years use")), "how later years get figures (P6)");
}

#[test]
fn the_chart_s_name_starts_with_its_visible_heading() {
    let (window, _) = window();
    let headings = names(&window, AccessRole::Heading);
    let heading = headings.iter().find(|l| l.starts_with("Net worth, ")).cloned();
    let Some(heading) = heading else { panic!("the chart has a heading: {headings:?}") };
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|name| name.starts_with(&heading)), "{heading:?} then {images:?}");
}

#[test]
fn a_value_typed_and_tabbed_away_from_is_the_one_projected() {
    // Leaving the field commits what was typed, so the field and the result never disagree.
    let (mut window, screen) = window();
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("42").key(Key::Tab, Modifiers::NONE);
    until_landed(&mut window, &screen);
    window.idle(2);
    assert_eq!(rate(&screen), Some(json!(0.42)), "the result ran with the value left in the field");
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the field is still there") };
    let value = window.tree().value_of(field.node).map(str::to_owned);
    assert!(value.as_deref().is_some_and(|v| v.contains("42")), "{value:?}");
}

/// A rate typed above the pack's range and left with Tab is refused as every other form refuses it: nothing is committed
/// or run, and the field says why beside it and announces it, once (C9, #327). It used to be held to the range and
/// committed with no word, so the plan held a rate nobody typed.
#[test]
fn a_rate_above_its_range_left_with_tab_is_refused_said_and_announced_once() {
    let (mut window, screen) = window();
    let before = rate(&screen);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("150");
    let said = said_after(&mut window, 6, |window| {
        window.key(Key::Tab, Modifiers::NONE);
    });
    assert!(!screen.borrow().running(), "nothing is committed, so nothing runs");
    // Bounded: a run, had one started, ends at its few paths.
    screen.borrow_mut().wait();
    assert_eq!(rate(&screen), before, "the scenario keeps its rate");
    let refused: Vec<&String> = said.iter().filter(|s| s.contains("outside what Flat tax rate takes")).collect();
    assert_eq!(refused.len(), 1, "the refusal is announced, once: {said:?}");
    let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&refused[0].as_str()), "in the words shown beside the field: {texts:?}");
}

/// Whether the chart's name, the readout of the year slider or any label speaks of where the simulated paths are,
/// which only a fan has (the progress line names the paths too, and is not that).
fn speaks_of_simulated_paths(window: &Fixture) -> bool {
    let tree = window.tree();
    let slider = window.by_role(Role::Node(AccessRole::Slider));
    let readouts = slider.iter().filter_map(|key| tree.value_of(key.node).map(str::to_owned));
    let spoken = names(window, AccessRole::Image).into_iter().chain(names(window, AccessRole::Label)).chain(readouts);
    spoken
        .into_iter()
        .any(|text| text.contains("percentile") || text.contains("median") || text.contains("paths last to the end"))
}

#[test]
fn an_edit_draws_its_single_path_at_once_with_no_fan_from_the_old_input_and_the_fan_follows_for_the_new_one() {
    let (mut window, screen) = window();
    assert!(speaks_of_simulated_paths(&window), "the first result has its fan");
    // The longest run there is, so the single path is on screen alone for as long as the checks below take.
    screen.borrow_mut().set_paths(retirecraft_ops::project::MAX_PATHS);
    screen.borrow_mut().set_field("rate", json!(0.37));
    window.idle(3);
    assert!(screen.borrow().running(), "Monte Carlo is still going");
    assert_eq!(rate(&screen), Some(json!(0.37)), "the single path is the new input's");
    assert!(screen.borrow().output().is_some_and(|o| o.monte_carlo.is_none()), "no bands from the old input");
    assert!(!speaks_of_simulated_paths(&window), "nothing spoken quotes percentiles of the old input");
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("Running the projection")), "the progress line shows: {labels:?}");
    assert!(!labels.iter().any(|l| l.contains("simulated paths last to the end")), "no share of paths either");
    // The fan, when it lands, is the new input's.
    screen.borrow_mut().set_paths(200);
    let (said, shown) = until_landed(&mut window, &screen);
    window.idle(2);
    assert_eq!(rate(&screen), Some(json!(0.37)));
    assert!(shown.iter().all(|v| *v == json!(0.37)), "no other input was drawn: {shown:?}");
    assert!(screen.borrow().output().is_some_and(|o| o.monte_carlo.is_some()), "the fan landed");
    assert!(speaks_of_simulated_paths(&window), "and is spoken");
    let updates = said.iter().filter(|s| s.contains("Projection updated")).count();
    assert!(updates <= 1, "announced at most once: {said:?}");
}

#[test]
fn an_edit_the_pack_refuses_is_announced_though_no_run_goes() {
    let (mut window, screen) = window();
    screen.borrow_mut().set_field("no_such_field", json!(1));
    window.frame(vec![]);
    let said = take_output(window.ctx()).announcements;
    assert!(!screen.borrow().running(), "Monte Carlo is not started for values that cannot be projected");
    assert!(said.iter().any(|s| s.contains("could not run")), "{said:?}");
}

#[test]
fn a_hosted_screen_hands_a_typed_rate_to_the_shell_and_shows_the_value_in_force_when_it_is_refused() {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    if let Ok(household) = sample::household() {
        let _ = session.hold(household);
    }
    let mut hosted = ProjectionScreen::hosted(session, sample::ID, sample::SCENARIO, None);
    hosted.set_paths(QUICK_PATHS);
    hosted.wait();
    let screen = Rc::new(RefCell::new(hosted));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.window(vec2(1000.0, 1400.0)).idle(4);
    let before = rate(&screen);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE).idle(2);
    let commits = screen.borrow_mut().take_commits();
    assert_eq!(commits.len(), 1, "one command for the shell, not a draft run");
    assert_eq!(rate(&screen), before, "the screen does not run it itself");
    // The shell's session refused it: the field shows the value in force, not the refused one.
    screen.borrow_mut().refused();
    window.key(Key::Tab, Modifiers::NONE).idle(3);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the field is still there") };
    let value = window.tree().value_of(field.node).map(str::to_owned);
    assert!(value.as_deref().is_some_and(|v| !v.contains("35")), "{value:?}");
}

/// What the Flat tax rate field shows.
fn rate_shown(window: &Fixture) -> Option<String> {
    let field = window.by_label("Flat tax rate")?;
    window.tree().value_of(field.node).map(str::to_owned)
}

/// An optional choice emptied on a hosted screen shows what the run used once it lands, with no value left from before:
/// the pack has no rate, so the field must not still say 35 % (#327, AGENTS 15).
#[test]
fn a_hosted_screen_s_emptied_choice_shows_no_old_value_once_the_run_lands() {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    if let Ok(household) = sample::household() {
        let _ = session.hold(household);
    }
    let mut hosted = ProjectionScreen::hosted(session.clone(), sample::ID, sample::SCENARIO, None);
    hosted.set_paths(QUICK_PATHS);
    hosted.wait();
    let screen = Rc::new(RefCell::new(hosted));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.window(vec2(1000.0, 1400.0)).idle(4);
    // What the shell does with the screen's commands: sends them to the session, then has the screen run again.
    let apply = |window: &mut Fixture| {
        let commits = screen.borrow_mut().take_commits();
        assert_eq!(commits.len(), 1, "one command for the shell");
        for (name, args) in commits {
            let done = retirecraft_ops::call(&session, name, args);
            assert!(done.is_ok(), "the session takes the command: {done:?}");
        }
        screen.borrow_mut().rerun(None);
        // Bounded: the run is a few paths.
        screen.borrow_mut().wait();
        window.idle(3);
    };
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE).idle(2);
    apply(&mut window);
    assert_eq!(rate(&screen), Some(json!(0.35)));
    assert!(rate_shown(&window).is_some_and(|v| v.contains("35")), "{:?}", rate_shown(&window));
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the field is still there") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).key(Key::Backspace, Modifiers::NONE).key(Key::Tab, Modifiers::NONE).idle(2);
    apply(&mut window);
    assert_eq!(rate(&screen), None, "the pack has no rate");
    let value = rate_shown(&window);
    assert!(value.as_deref().is_some_and(|v| !v.contains("35")), "the field shows no old rate: {value:?}");
}

/// A hosted screen on the sample, drawn in a window, with the session it reads.
fn hosted_window() -> (Session, Fixture, Rc<RefCell<ProjectionScreen>>) {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    if let Ok(household) = sample::household() {
        let _ = session.hold(household);
    }
    let mut hosted = ProjectionScreen::hosted(session.clone(), sample::ID, sample::SCENARIO, None);
    hosted.set_paths(QUICK_PATHS);
    hosted.wait();
    let screen = Rc::new(RefCell::new(hosted));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.window(vec2(1000.0, 1400.0)).idle(4);
    (session, window, screen)
}

/// What the shell does once the household changed: the screen runs again, and the run lands. Bounded: the run is a
/// few paths.
fn rerun_landed(window: &mut Fixture, screen: &Rc<RefCell<ProjectionScreen>>) {
    screen.borrow_mut().rerun(None);
    screen.borrow_mut().wait();
    window.idle(3);
}

/// The rate the field shows for a pack rate, as a whole percent ("20" for 0.2).
fn percent(rate: Option<serde_json::Value>) -> String {
    rate.and_then(|r| r.as_f64()).map(|r| (r * 100.0).round().to_string()).unwrap_or_default()
}

/// After Undo and Redo the rate field shows the value in force, not the one typed before: the field was filled from
/// the result before the Undo, and must be filled again from the run after it (#340, AGENTS 15).
#[test]
fn a_hosted_screen_s_field_shows_the_value_in_force_after_undo_and_redo() {
    let (session, mut window, screen) = hosted_window();
    let before = rate(&screen);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE).idle(2);
    for (name, args) in screen.borrow_mut().take_commits() {
        let done = retirecraft_ops::call(&session, name, args);
        assert!(done.is_ok(), "the session takes the command: {done:?}");
    }
    rerun_landed(&mut window, &screen);
    assert_eq!(rate(&screen), Some(json!(0.35)));
    assert!(rate_shown(&window).is_some_and(|v| v.contains("35")), "{:?}", rate_shown(&window));

    let undone = retirecraft_ops::call(&session, retirecraft_ops::history::UNDO, serde_json::Value::Null);
    assert!(undone.is_ok(), "the session undoes it: {undone:?}");
    rerun_landed(&mut window, &screen);
    assert_eq!(rate(&screen), before, "the run after Undo has the rate before");
    let value = rate_shown(&window);
    assert!(
        value.as_deref().is_some_and(|v| v.contains(&percent(before.clone())) && !v.contains("35")),
        "the field shows the rate in force after Undo: {value:?}"
    );

    let redone = retirecraft_ops::call(&session, retirecraft_ops::history::REDO, serde_json::Value::Null);
    assert!(redone.is_ok(), "the session redoes it: {redone:?}");
    rerun_landed(&mut window, &screen);
    let value = rate_shown(&window);
    assert!(
        value.as_deref().is_some_and(|v| v.contains("35")),
        "the field shows the rate in force after Redo: {value:?}"
    );
}

/// A value typed and not yet committed is kept when a run it did not start lands: one the shell starts for a change
/// made elsewhere does not take it away.
#[test]
fn a_value_still_being_typed_is_kept_when_a_rerun_lands() {
    let (_session, mut window, screen) = hosted_window();
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("42");
    rerun_landed(&mut window, &screen);
    assert!(screen.borrow_mut().take_commits().is_empty(), "nothing was committed");
    let value = rate_shown(&window);
    assert!(value.as_deref().is_some_and(|v| v.contains("42")), "the value being typed is kept: {value:?}");
}

/// Why a typed rate was refused stays beside the field when a later run lands, until it is typed in again (C9, #327):
/// the field, filled again from the run, shows the value in force, and the reason with it (#340).
#[test]
fn a_refused_value_s_reason_stays_when_a_later_run_lands() {
    let (_session, mut window, screen) = hosted_window();
    let before = rate(&screen);
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the pack's rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("150").key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(screen.borrow_mut().take_commits().is_empty(), "the refused value is not committed");
    let refused = |window: &Fixture| window.texts().iter().any(|t| t.text.contains("outside what Flat tax rate takes"));
    assert!(refused(&window), "the field says why beside it");
    rerun_landed(&mut window, &screen);
    assert!(refused(&window), "and still says it once a later run lands");
    let value = rate_shown(&window);
    assert!(
        value.as_deref().is_some_and(|v| v.contains(&percent(before.clone())) && !v.contains("150")),
        "the field shows the rate in force: {value:?}"
    );
}

/// The rules of the pack's own check, `holds` in `crates/juris-uk/src/data.rs`, which the form must match or the pack
/// refuses what the form sends (`field_not_applicable`): a missing field or one of another type holds for no comparison,
/// `ne` included, and numbers compare as numbers (#219, #262). The UI reaches no pack directly (R1), so the cases are
/// written out here.
#[test]
fn a_condition_holds_by_the_pack_s_rules() {
    use retirecraft_ui::screens::data::{CmpOp, Condition, FieldValue};
    use retirecraft_ui::screens::fields::holds;
    let values = json!({ "count": 1, "on": true, "mode": "fixed" });
    let when = |field: &str, op: CmpOp, value: FieldValue| Condition { field: field.to_owned(), op, value };
    let ops = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
    for op in ops {
        assert!(!holds(&when("absent", op, FieldValue::Number(1.0)), &values), "{op:?} on a missing field");
        assert!(!holds(&when("mode", op, FieldValue::Number(1.0)), &values), "{op:?} on a value of another type");
    }
    // An integer 1 is the number 1.0.
    assert!(holds(&when("count", CmpOp::Eq, FieldValue::Number(1.0)), &values));
    assert!(!holds(&when("count", CmpOp::Ne, FieldValue::Number(1.0)), &values));
    assert!(holds(&when("count", CmpOp::Le, FieldValue::Number(1.0)), &values));
    assert!(holds(&when("count", CmpOp::Lt, FieldValue::Number(2.0)), &values));
    assert!(!holds(&when("count", CmpOp::Gt, FieldValue::Number(1.0)), &values));
    assert!(holds(&when("on", CmpOp::Eq, FieldValue::Bool(true)), &values));
    assert!(holds(&when("mode", CmpOp::Ne, FieldValue::Choice("prices".to_owned())), &values));
    assert!(!holds(&when("mode", CmpOp::Ne, FieldValue::Choice("fixed".to_owned())), &values));
}

/// No UK or US scenario field has a `shown_when` yet, so the scenario's form is given fields of its own here (#262).
#[test]
fn the_scenario_form_sends_no_value_for_a_field_an_edit_hides() {
    use retirecraft_ops::project::{ConditionOut, FieldOut};
    use retirecraft_ui::projection::scenario_edits;
    let field = |name: &str, shown_when: Option<ConditionOut>| FieldOut {
        name: name.to_owned(),
        label: name.to_owned(),
        kind: "rate".to_owned(),
        min: None,
        max: None,
        required: false,
        advanced: false,
        regions: Vec::new(),
        choices: Vec::new(),
        fields: Vec::new(),
        shown_when,
        help: None,
        unit: None,
    };
    let when = |field: &str, op: &str, value: serde_json::Value| {
        Some(ConditionOut { field: field.to_owned(), op: op.to_owned(), value })
    };
    let fields = [
        field("rise", None),
        // Shown while the rise is fixed; held as an integer, compared with 1.0.
        field("rate", when("rise", "eq", json!(1.0))),
        // Shown on the rate, so it goes when the rate does.
        field("cap", when("rate", "gt", json!(0))),
        // Shown on a field that has no value: `ne` holds for it no more than the pack's check does.
        field("other", when("absent", "ne", json!(1))),
    ];
    let values = json!({ "rise": 1, "rate": 0.02, "cap": 0.05 });
    let edit = |edits: Vec<(&str, serde_json::Value)>| {
        let edits = edits.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        let mut sent = scenario_edits(&fields, &values, edits);
        sent.sort_by(|a, b| a.0.cmp(&b.0));
        sent
    };

    // While the rise holds, an edit of the rate goes as it is.
    assert_eq!(edit(vec![("rate", json!(0.03))]), [("rate".to_owned(), json!(0.03))]);
    // A rise that hides the rate drops the rate's edit and empties the rate and the cap that hangs on it.
    let sent = edit(vec![("rise", json!(0)), ("rate", json!(0.03))]);
    assert!(sent.contains(&("rise".to_owned(), json!(0))), "{sent:?}");
    assert!(sent.contains(&("rate".to_owned(), serde_json::Value::Null)), "{sent:?}");
    assert!(sent.contains(&("cap".to_owned(), serde_json::Value::Null)), "{sent:?}");
    assert!(!sent.contains(&("rate".to_owned(), json!(0.03))), "{sent:?}");
    // A field whose condition is on a missing field is not shown, so its edit is not sent.
    assert!(edit(vec![("other", json!(0.01))]).is_empty());
}
