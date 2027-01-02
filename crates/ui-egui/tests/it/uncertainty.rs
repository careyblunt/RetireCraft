//! The Uncertainty screen on a UK household: its view model run headless (docs/07 §11.7 C11), and what a keyboard and
//! a screen reader reach in it (C9, rule 21).

use crate::overview::{expanded, open_fold};
use crate::uk::{self, scrolled};
use crate::{QUICK_PATHS, RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use craft::ui::testing::focus::AccessActionKind;
use retirecraft_ops::analysis::MONTE_CARLO;
use retirecraft_ops::project::MAX_PATHS;
use retirecraft_ops::{Session, sample, scenarios};
use retirecraft_ui::UncertaintyScreen;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use retirecraft_ui::uncertainty::{Depletion, DepletionBin, MonteCarloOut, failures_text};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// Living costs the UK household's savings can't always carry, so some simulated paths run short.
const STRETCHED: f64 = 48_000.0;

/// Living costs the UK household's savings carry on every simulated path.
const FRUGAL: f64 = 8_000.0;

/// Living costs no simulated path of the UK household can carry.
const RUINOUS: f64 = 2_000_000.0;

fn screen(session: Session, paths: u32) -> UncertaintyScreen {
    set_lang(craft::i18n::Lang::EN);
    let mut screen = UncertaintyScreen::new(session, uk::ID, sample::SCENARIO, None);
    screen.set_paths(paths);
    screen.wait();
    screen
}

#[test]
fn the_depletion_histogram_adds_up_to_the_paths_that_ran_short() {
    let session = uk::session(Some(STRETCHED));
    let screen = screen(session.clone(), 200);
    let Some(model) = screen.model() else { panic!("the run lands: {:?}", screen.failure()) };
    let Some(depletion) = model.depletion else { panic!("monte_carlo gives the diagnostics") };
    assert!(depletion.failed > 0, "the stretched household has paths that run short");
    let binned: u32 = depletion.bins.iter().map(|b| b.paths).sum();
    assert_eq!(binned, depletion.failed, "each path that ran short is in one bin");
    assert_eq!(depletion.early + depletion.late, depletion.failed, "and is early or late");
    assert!((0.0..=1.0).contains(&model.gauge.success_rate));
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": 200 });
    let ops = retirecraft_ops::call(&session, MONTE_CARLO, args).and_then(read::<MonteCarloOut>).ok();
    assert_eq!(Some(model.gauge.success_rate), ops.map(|o| o.result.success_rate), "the screen's rate is the op's");
}

#[test]
fn a_cancelled_run_leaves_the_previous_result_shown() {
    let mut screen = screen(uk::session(Some(STRETCHED)), 100);
    let before = screen.model();
    assert!(before.is_some(), "a first result");
    // The longest run there is, cancelled at once: it can't finish first.
    screen.set_paths(MAX_PATHS);
    assert!(screen.running());
    screen.cancel();
    screen.wait();
    assert!(screen.cancelled(), "the run says it was cancelled");
    assert!(screen.failure().is_none(), "which is not a failure");
    assert_eq!(screen.model(), before, "and the result before it stays shown");
}

// The view: names, roles and the keyboard (C9).

fn window() -> (Fixture, Rc<RefCell<UncertaintyScreen>>) {
    window_of(200)
}

/// The window of a run of `paths` paths.
fn window_of(paths: u32) -> (Fixture, Rc<RefCell<UncertaintyScreen>>) {
    let screen = Rc::new(RefCell::new(screen(uk::session(Some(STRETCHED)), paths)));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    fixture.window(vec2(1280.0, 1400.0)).idle(4);
    (fixture, screen)
}

fn names(fixture: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

#[test]
fn the_screen_names_its_charts_and_tables_and_says_what_is_not_built() {
    let (window, _) = window();
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|n| n.starts_with("When the paths that ran short") && n.contains("paths")), "{images:?}");
    let tables = names(&window, AccessRole::Table);
    assert!(tables.iter().any(|n| n.starts_with("Net worth at key ages, in")), "real or nominal is said: {tables:?}");
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("Back-test cohorts are not built")), "{labels:?}");
    assert!(labels.iter().any(|l| l.contains("stress-test editor is not built")), "{labels:?}");
    assert!(labels.iter().any(|l| l.contains("not advice")), "the not-advice line (R18)");
}

#[test]
fn the_screen_does_not_repeat_the_share_of_paths_that_last_and_links_to_the_overview_that_says_it() {
    let (mut window, screen) = window();
    let spoken: Vec<String> = [AccessRole::Label, AccessRole::Heading, AccessRole::Image, AccessRole::Group]
        .into_iter()
        .flat_map(|role| names(&window, role))
        .filter(|n| n.contains("paths last to the end of the plan") || n.starts_with("Simulated paths that last"))
        .collect();
    assert!(spoken.is_empty(), "the share is the Overview's figure, said there once: {spoken:?}");
    let buttons = names(&window, AccessRole::Button);
    let link = buttons.iter().find(|n| n.starts_with("See the share of simulated paths that last"));
    assert!(link.is_some(), "a link back to the Overview: {buttons:?}");
    assert!(!screen.borrow_mut().take_overview_request(), "nothing is asked until the link is pressed");
    let Some(button) = window
        .by_role(Role::Node(AccessRole::Button))
        .into_iter()
        .find(|b| window.tree().name_of(b.node).is_some_and(|n| n.starts_with("See the share of simulated paths")))
    else {
        panic!("the link is a button")
    };
    window.access(AccessActionKind::Click, &button).idle(2);
    assert!(screen.borrow_mut().take_overview_request(), "pressed, it asks the shell for the Overview");
}

#[test]
fn the_about_fold_of_the_histogram_starts_closed_and_opens_only_on_a_click() {
    let (mut window, _) = window();
    assert_eq!(expanded(&window, "About this chart"), Some(false), "it starts closed");
    window.idle(10);
    assert_eq!(expanded(&window, "About this chart"), Some(false), "and nothing opens it by itself");
    let text =
        |window: &Fixture| window.texts().iter().any(|t| t.text.contains("first tax year in which its spending"));
    assert!(!text(&window), "its text is not shown while it is closed");
    open_fold(&mut window, "About this chart");
    assert!(text(&window), "opened, it says what a path that ran short is");
}

#[test]
fn the_keyboard_steps_the_histogram_and_each_step_is_spoken() {
    let (mut window, screen) = window();
    let depletion = screen.borrow().model().and_then(|m| m.depletion);
    let fullest = depletion.as_ref().and_then(|d| d.fullest().and_then(|at| d.bins.get(at)).cloned());
    let Some(fullest) = fullest else { panic!("the stretched household has paths that ran short") };
    let focused = |window: &Fixture| {
        let tree = window.tree();
        (tree.name_of(tree.focused_key()).map(str::to_owned), tree.value_of(tree.focused_key()).map(str::to_owned))
    };
    for _ in 0..12 {
        window.key(Key::Tab, Modifiers::NONE);
        if focused(&window).0.is_some_and(|n| n.starts_with("Tax year of the first shortfall")) {
            break;
        }
    }
    let (name, before) = focused(&window);
    assert!(name.is_some_and(|n| n.starts_with("Tax year of the first shortfall")), "Tab reaches the slider");
    assert!(before.as_deref().is_some_and(|v| v.contains("paths that ran short")), "{before:?}");
    let start = format!("Tax year {} (", fullest.tax_year);
    assert!(
        before.as_deref().is_some_and(|v| v.starts_with(&start)),
        "the slider starts on the fullest bin, not on an empty first one: {before:?}"
    );
    window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    assert_ne!(focused(&window).1, before, "a step to the next tax year changes what is spoken");
}

#[test]
fn a_finished_run_is_announced() {
    let screen = Rc::new(RefCell::new({
        set_lang(craft::i18n::Lang::EN);
        let mut s = UncertaintyScreen::new(uk::session(None), uk::ID, sample::SCENARIO, None);
        s.set_paths(50);
        s
    }));
    // The run finishes before the window's first frame, whose layout is still being measured: the frame that takes
    // the run says it all the same (#205).
    let finished = wait_until(RUN_TIMEOUT, || !screen.borrow().working());
    assert!(finished, "the run finishes within {RUN_TIMEOUT:?}");
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    window.window(vec2(1280.0, 1400.0));
    let mut said = Vec::new();
    let landed = wait_until(RUN_TIMEOUT, || {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
        !screen.borrow().running() && screen.borrow().runs() > 0
    });
    assert!(landed, "the run is taken within {RUN_TIMEOUT:?}");
    // A frame after the one that took the run says nothing more of it.
    window.frame(vec![]);
    said.extend(take_output(window.ctx()).announcements);
    let announced = said.iter().filter(|s| s.starts_with("Simulated paths finished")).count();
    assert_eq!(announced, 1, "the finished run is announced, once: {said:?}");
}

#[test]
fn early_and_late_failures_are_not_split_when_nobody_retires_within_the_plan() {
    set_lang(craft::i18n::Lang::EN);
    let bins = vec![DepletionBin { tax_year: "2050".to_owned(), ages: String::new(), age: None, paths: 7 }];
    let depletion = Depletion { bins, failed: 7, early: 0, late: 0, window_years: 5, retirement: None };
    let text = failures_text(&depletion);
    assert!(text.contains("Nobody retires"), "{text}");
    assert!(!text.contains("0 did so") && !text.contains(" 0 "), "no count of an undefined split: {text}");
}

// The run in the shell (C3, C8).

/// The stored UK household open in a shell, with its savings stretched so some paths run short.
fn shell() -> std::io::Result<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let (dir, sessions) = uk::stored(Some(STRETCHED))?;
    let mut model = ShellModel::new(sessions);
    model.apply(Intent::Open(Source::Stored(uk::ID.to_owned())));
    Ok((dir, model))
}

/// Waits until the shell's Uncertainty run has finished, without taking it.
fn finish(model: &mut ShellModel) {
    let finished = wait_until(RUN_TIMEOUT, || model.uncertainty().is_some_and(|s| !s.working()));
    assert!(finished, "the Uncertainty run finishes within {RUN_TIMEOUT:?}");
}

#[test]
fn a_run_that_finishes_behind_another_view_is_taken_and_cancel_then_says_nothing() {
    let Ok((_dir, mut model)) = shell() else { panic!("a data folder") };
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    screen.set_paths(50);
    model.apply(Intent::Show(View::CashFlow));
    finish(&mut model);
    let _ = model.take_toasts();
    model.apply(Intent::CancelRun);
    let toasts: Vec<String> = model.take_toasts().into_iter().map(|t| t.text).collect();
    assert!(!toasts.iter().any(|t| t.contains("cancelled")), "a finished run is not called cancelled: {toasts:?}");
    model.poll();
    assert_eq!(model.status().progress, None, "the finished run no longer shows as going");
    assert!(model.warning_count().is_some(), "its warnings are stored and counted, on whatever view");
    assert!(model.uncertainty().is_some_and(|s| s.model().is_some() && !s.cancelled()), "and its result is shown");
}

#[test]
fn a_saved_result_under_the_what_if_mode_says_whose_it_is_and_its_warnings_keep_their_own_key() {
    let Ok((_dir, mut model)) = shell() else { panic!("a data folder") };
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    screen.set_paths(50);
    screen.wait();
    model.poll();
    model.apply(Intent::SetWhatIf(true));
    // The what-if run is stopped before it gives a result: the household's own stays shown.
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    // The longest run there is, cancelled at once: it can't finish first.
    screen.set_paths(MAX_PATHS);
    screen.cancel();
    screen.wait();
    assert!(screen.shows_other_mode(), "the result shown is of the household as saved, and says so");
    assert!(screen.model().is_some_and(|m| !m.what_if));
    model.poll();
    assert_eq!(model.warning_count(), None, "no what-if warnings are claimed from the saved run");
    // The screen says so in words, where a reader finds it.
    model.apply(Intent::Show(View::Uncertainty));
    let (window, _) = shell_window(model);
    let labels = names(&window, AccessRole::Label);
    assert!(
        labels.iter().any(|l| l.starts_with("This result is of the household as saved, not of the what-if copy")),
        "{labels:?}"
    );
}

/// The shell over `model`, in a window, drawn for a few frames.
fn shell_window(model: ShellModel) -> (Fixture, Rc<RefCell<Shell>>) {
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 2000.0)).idle(4);
    (fixture, shell)
}

/// The number in a name such as "Warnings: 3" or "Show all warnings (3)".
fn number_in(name: &str) -> Option<usize> {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[test]
fn show_all_warnings_counts_what_the_panel_and_the_top_bar_count() {
    let Ok((_dir, mut model)) = shell() else { panic!("a data folder") };
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    screen.set_paths(50);
    screen.wait();
    let uncertainty = screen.warnings().len();
    let Some(overview) = model.projection() else { panic!("Overview's screen") };
    overview.set_paths(50);
    overview.wait();
    model.poll();
    assert!(uncertainty > 0, "the Uncertainty run has warnings of its own, so the counts can differ");
    model.apply(Intent::Show(View::Overview));
    let (window, _) = shell_window(model);
    let buttons = names(&window, AccessRole::Button);
    let top = buttons.iter().find(|b| b.starts_with("Warnings: ")).and_then(|b| number_in(b));
    let all = buttons.iter().find(|b| b.starts_with("Show all warnings")).and_then(|b| number_in(b));
    assert!(top.is_some(), "{buttons:?}");
    assert_eq!(all, top, "the Overview's button says the count the top bar and the panel give: {buttons:?}");
}

#[test]
fn an_edit_drops_the_uncertainty_run_s_warnings_until_it_runs_again() {
    let Ok((_dir, mut model)) = shell() else { panic!("a data folder") };
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    screen.set_paths(50);
    screen.wait();
    model.poll();
    let before = model.warning_count();
    assert!(before.is_some_and(|n| n > 0), "the Uncertainty run's warnings are counted: {before:?}");
    let renamed = model
        .command(scenarios::RENAME_SCENARIO, json!({ "household": uk::ID, "id": sample::SCENARIO, "name": "Edited" }));
    assert!(renamed.is_ok(), "{renamed:?}");
    model.poll();
    assert_eq!(model.warning_count(), None, "the stale run's warnings are not the scenario's now");
}

/// The "N new warnings" toasts of the Uncertainty run, made again after a poll as the window makes it.
fn uncertainty_toasts(model: &mut ShellModel) -> Vec<String> {
    model.poll();
    model.take_toasts();
    if let Some(screen) = model.uncertainty() {
        screen.wait();
    }
    model.poll();
    model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).map(|t| t.text).collect()
}

#[test]
fn an_edit_that_changes_no_warning_does_not_say_the_uncertainty_run_s_again() {
    let Ok((_dir, mut model)) = shell() else { panic!("a data folder") };
    let Some(screen) = model.uncertainty() else { panic!("Uncertainty's screen") };
    screen.set_paths(QUICK_PATHS);
    assert!(!uncertainty_toasts(&mut model).is_empty(), "the first run's warnings are new");
    for name in ["Retire later", "Retire later still"] {
        let args = json!({ "household": uk::ID, "id": sample::SCENARIO, "name": name });
        let renamed = model.command(scenarios::RENAME_SCENARIO, args);
        assert!(renamed.is_ok(), "{renamed:?}");
        let toasts = uncertainty_toasts(&mut model);
        assert!(toasts.is_empty(), "after renaming to {name}, nothing is toasted: {toasts:?}");
    }
}

// How the paths that ran short differed from the ones that lasted (#641).

/// The names of every group, label and heading on the screen: where a tile's sentence is.
fn spoken(window: &Fixture) -> Vec<String> {
    [AccessRole::Group, AccessRole::Label, AccessRole::Heading]
        .into_iter()
        .flat_map(|role| names(window, role))
        .collect()
}

fn diagnostics(session: &Session, paths: u32) -> Option<retirecraft_ui::uncertainty::DiagnosticsOut> {
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": paths });
    let out = retirecraft_ops::call(session, MONTE_CARLO, args).and_then(read::<MonteCarloOut>).ok()?;
    Some(out.result.diagnostics)
}

/// The two comparisons' own names: a tile's sentence starts with its label, then its figure, then its comparison.
const RETURNS: &str = "Returns early in retirement";
const RATES: &str = "Withdrawal rate in the first full year of retirement";

#[test]
fn each_group_shows_the_median_the_run_gives_for_it_in_its_own_comparison() {
    let session = uk::session(Some(STRETCHED));
    let Some(d) = diagnostics(&session, 200) else { panic!("monte_carlo runs") };
    let (Some(failed), Some(lasting)) = (d.failed, d.succeeded) else { panic!("some paths ran short and some lasted") };
    let (window, _) = window();
    let spoken = spoken(&window);
    let figure = |label: &str, value: f64, measure: &str| {
        format!("{label}: {}. {measure}.", retirecraft_ui::format::rate(value))
    };
    for (label, group) in [("Paths that ran short", &failed), ("Paths that lasted", &lasting)] {
        let (Some(early), Some(rate)) = (group.early_retirement_return, group.withdrawal_rate_at_retirement) else {
            panic!("{label} have both figures")
        };
        for (measure, value) in [(RETURNS, early.p50), (RATES, rate.p50)] {
            let wanted = figure(label, value, measure);
            assert!(spoken.iter().any(|n| n.starts_with(&wanted)), "{wanted} in {spoken:?}");
        }
    }
    let median = d.median_withdrawal_rate_at_retirement.map(retirecraft_ui::format::rate);
    let said = |m: &str| spoken.iter().any(|n| n.contains("the median is") && n.contains(m));
    assert!(median.is_some_and(|m| said(&m)), "the all-paths median is said in the rate comparison: {spoken:?}");
}

#[test]
fn the_returns_line_names_the_window_as_a_whole_and_no_year_by_year_rate() {
    let session = uk::session(Some(STRETCHED));
    let Some(d) = diagnostics(&session, 200) else { panic!("monte_carlo runs") };
    let (window, _) = window();
    let spoken = spoken(&window);
    let line = spoken.iter().find(|n| n.starts_with("The return of each path over the first"));
    let Some(line) = line else { panic!("the returns comparison says what it measures: {spoken:?}") };
    assert!(line.contains(&d.early_window_years.to_string()), "it says how many years: {line}");
    assert!(!line.to_lowercase().contains("yearly") && !line.contains("a year"), "it is not a yearly rate: {line}");
    assert!(line.contains("in all"), "it is the whole window's return: {line}");
}

fn group(paths: u32, early: Option<f64>) -> retirecraft_ui::uncertainty::GroupOut {
    use retirecraft_ui::uncertainty::SpreadOut;
    let spread = early.map(|p50| SpreadOut { p10: p50, p50, p90: p50 });
    retirecraft_ui::uncertainty::GroupOut {
        paths,
        early_retirement_return: spread,
        withdrawal_rate_at_retirement: None,
    }
}

fn contrast_window(contrast: retirecraft_ui::uncertainty::Contrast) -> Fixture {
    set_lang(craft::i18n::Lang::EN);
    let mut fixture =
        Fixture::new(move |ui| scrolled(ui, |ui| retirecraft_ui::uncertainty::show_contrast(ui, &contrast)));
    fixture.window(vec2(1280.0, 1400.0)).idle(4);
    fixture
}

#[test]
fn with_nobody_retiring_there_is_one_sentence_and_no_tiles() {
    let window = contrast_window(retirecraft_ui::uncertainty::Contrast {
        window_years: 5,
        failed: Some(group(4, None)),
        lasting: Some(group(6, None)),
        median_rate: None,
        note: String::new(),
    });
    let spoken = spoken(&window);
    let sentences = spoken.iter().filter(|n| n.starts_with("No path gives these figures")).count();
    assert_eq!(sentences, 1, "one sentence: {spoken:?}");
    assert!(!spoken.iter().any(|n| n.starts_with("Paths that ran short: ") || n.starts_with("Paths that lasted: ")));
}

#[test]
fn a_figure_that_rounds_to_nothing_is_not_shown_negative() {
    let window = contrast_window(retirecraft_ui::uncertainty::Contrast {
        window_years: 5,
        failed: Some(group(4, Some(-0.0001))),
        lasting: Some(group(6, Some(0.2))),
        median_rate: None,
        note: String::new(),
    });
    let spoken = spoken(&window);
    assert!(spoken.iter().any(|n| n.starts_with("Paths that ran short: ")), "{spoken:?}");
    assert!(!spoken.iter().any(|n| n.contains("-0.0%")), "no negative zero: {spoken:?}");
}

#[test]
fn with_every_path_short_there_is_no_lasting_figure_and_one_sentence_says_why() {
    let session = uk::session(Some(RUINOUS));
    let Some(d) = diagnostics(&session, 100) else { panic!("monte_carlo runs") };
    assert!(d.succeeded.is_none(), "with these living costs no path lasts");
    let screen = Rc::new(RefCell::new(screen(session, 100)));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    window.window(vec2(1280.0, 1400.0)).idle(4);
    let spoken = spoken(&window);
    assert!(!spoken.iter().any(|n| n.starts_with("Paths that lasted: ")), "no lasting figure: {spoken:?}");
    assert!(spoken.iter().any(|n| n.starts_with("Paths that ran short: ")), "the failed figures alone: {spoken:?}");
    let sentences = spoken.iter().filter(|n| n.starts_with("Every simulated path ran short")).count();
    assert_eq!(sentences, 1, "one sentence says why: {spoken:?}");
}

#[test]
fn with_no_path_short_there_is_no_failed_figure_and_one_sentence_says_why() {
    let session = uk::session(Some(FRUGAL));
    let Some(d) = diagnostics(&session, 100) else { panic!("monte_carlo runs") };
    assert!(d.failed.is_none(), "a household with modest living costs has no path that runs short");
    let screen = Rc::new(RefCell::new(screen(session, 100)));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    window.window(vec2(1280.0, 1400.0)).idle(4);
    let spoken = spoken(&window);
    assert!(!spoken.iter().any(|n| n.starts_with("Paths that ran short: ")), "no failed figure: {spoken:?}");
    assert!(spoken.iter().any(|n| n.starts_with("Paths that lasted: ")), "the lasting figures alone: {spoken:?}");
    let sentences = spoken.iter().filter(|n| n.contains("no group of paths that ran short to compare")).count();
    assert_eq!(sentences, 1, "one sentence says why: {spoken:?}");
}

#[test]
fn the_note_is_in_a_fold_that_starts_closed_and_opens_only_on_a_click() {
    let (mut window, screen) = window();
    let note = screen.borrow().landed().and_then(|l| l.monte_carlo.as_ref().map(|m| m.result.diagnostics.note.clone()));
    let Some(note) = note.filter(|n| !n.is_empty()) else { panic!("monte_carlo gives a note") };
    assert_eq!(expanded(&window, "About these comparisons"), Some(false), "it starts closed");
    window.idle(10);
    assert_eq!(expanded(&window, "About these comparisons"), Some(false), "and nothing opens it by itself");
    let shown = |window: &Fixture| window.texts().iter().any(|t| t.text.contains(&note));
    assert!(!shown(&window), "the note is not shown while the fold is closed");
    open_fold(&mut window, "About these comparisons");
    assert!(shown(&window), "opened, it gives the note");
}

// The sample of simulated paths, drawn as lines (#667).

/// The sample `monte_carlo` gives for the stretched household with 200 paths, straight from the operation.
fn ops_sample(session: &Session) -> Option<retirecraft_ui::sampled_paths::SampleOut> {
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": 200, "sample": true });
    let out = retirecraft_ops::call(session, MONTE_CARLO, args).and_then(read::<MonteCarloOut>).ok();
    out.and_then(|o| o.result.sample)
}

#[test]
fn the_screen_draws_every_path_the_operation_sampled_and_each_that_ran_short_is_marked_at_its_tax_year() {
    let session = uk::session(Some(STRETCHED));
    let screen = screen(session.clone(), 200);
    let Some(model) = screen.sampled_paths() else { panic!("the run lands with a sample: {:?}", screen.failure()) };
    let Some(sampled) = ops_sample(&session) else { panic!("the operation gives the sample when asked") };
    assert_eq!(model.paths.len(), sampled.paths.len(), "every sampled path is one to draw");
    assert_eq!(model.lines().len(), sampled.paths.len());
    assert!(model.paths.iter().all(|p| p.accounts.len() == model.labels.len()), "a point for every tax year");
    for (drawn, op) in model.paths.iter().zip(&sampled.paths) {
        assert_eq!(drawn.rank, op.rank);
        assert_eq!(drawn.accounts, op.accounts, "the line is the path's balances");
        let at = drawn.short_at.map(|i| model.labels.get(i).cloned());
        assert_eq!(at, op.ran_short.as_ref().map(|y| Some(y.label.clone())), "marked at the tax year it ran short");
    }
    assert!(model.drawn_short() > 0, "the stretched household has paths that ran short, which are drawn");
    assert!(model.drawn_short() <= model.failed as usize, "and no more of them than ran");
}

#[test]
fn a_plain_run_has_a_sample_and_no_path_in_focus() {
    let screen = screen(uk::session(Some(STRETCHED)), 100);
    assert!(screen.sampled_paths().is_some());
    assert!(screen.paths_state().focus.is_none(), "no path is in focus until one is picked");
}

/// Tabs until the focused node's name starts with `name`.
fn tab_to(window: &mut Fixture, name: &str) {
    let reached = (0..60).any(|_| {
        window.key(Key::Tab, Modifiers::NONE);
        let tree = window.tree();
        tree.name_of(tree.focused_key()).is_some_and(|n| n.starts_with(name))
    });
    assert!(reached, "Tab does not reach {name}");
}

/// What the window announces over the next `frames` frames.
fn said_after(window: &mut Fixture, frames: usize) -> Vec<String> {
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..frames {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    said
}

#[test]
fn the_keyboard_focuses_one_path_at_a_time_stops_at_both_ends_and_says_so() {
    // Few paths, so that every one is drawn and the stepping is quick.
    let (mut window, screen) = window_of(30);
    let count = screen.borrow().sampled_paths().map_or(0, |m| m.paths.len());
    assert!(count > 2, "a sample to step through");
    tab_to(&mut window, "Previous path");
    assert!(window.tree().name_of(window.tree().focused_key()).is_some(), "the button is focused, by egui's own focus");
    let mut visited = Vec::new();
    // From no path, the previous is the last; back to the first, each one once.
    window.key(Key::Enter, Modifiers::NONE);
    window.idle(2);
    for _ in 1..count {
        visited.push(screen.borrow().paths_state().focus);
        window.key(Key::Enter, Modifiers::NONE);
        window.idle(2);
    }
    visited.push(screen.borrow().paths_state().focus);
    let mut all: Vec<usize> = visited.iter().filter_map(|f| *f).collect();
    assert_eq!(all.len(), count, "each step landed on a path: {visited:?}");
    all.sort_unstable();
    assert_eq!(all, (0..count).collect::<Vec<_>>(), "stepping covers every path, once");
    assert_eq!(screen.borrow().paths_state().focus, Some(0), "it ends on the first");
    let _ = said_after(&mut window, 2);
    window.key(Key::Enter, Modifiers::NONE);
    let said = said_after(&mut window, 3);
    assert_eq!(screen.borrow().paths_state().focus, Some(0), "one more step back stays on the first");
    assert!(said.iter().any(|s| s.contains("no earlier path")), "and says why: {said:?}");
    tab_to(&mut window, "Next path");
    for _ in 1..count {
        window.key(Key::Enter, Modifiers::NONE);
        window.idle(2);
    }
    assert_eq!(screen.borrow().paths_state().focus, Some(count - 1), "forward reaches the last");
    let _ = said_after(&mut window, 2);
    window.key(Key::Enter, Modifiers::NONE);
    let said = said_after(&mut window, 3);
    assert_eq!(screen.borrow().paths_state().focus, Some(count - 1), "and stays there");
    assert!(said.iter().any(|s| s.contains("no later path")), "saying why: {said:?}");
    // "Show no path in focus" keeps the keyboard focus whether or not a path is in focus, and says what it did.
    tab_to(&mut window, "Show no path in focus");
    for first in [true, false] {
        window.key(Key::Enter, Modifiers::NONE);
        let said = said_after(&mut window, 3);
        let tree = window.tree();
        let name = tree.name_of(tree.focused_key()).map(str::to_owned);
        assert!(
            name.is_some_and(|n| n.starts_with("Show no path in focus")),
            "the button keeps the focus, pressed with a path in focus or without"
        );
        assert_eq!(said.iter().any(|s| s == "No path is in focus."), !first, "said only when there was none: {said:?}");
    }
    assert_eq!(screen.borrow().paths_state().focus, None);
}

#[test]
fn the_readout_of_the_focused_path_is_its_own_data_and_the_chart_is_named_by_it() {
    let (mut window, screen) = window();
    tab_to(&mut window, "Next path");
    window.key(Key::Enter, Modifiers::NONE);
    window.idle(3);
    let (model, state) = {
        let screen = screen.borrow();
        (screen.sampled_paths().cloned().expect("a sample"), screen.paths_state())
    };
    let Some(path) = state.focus else { panic!("Next focuses a path") };
    let period = state.period(&model);
    let drawn = &model.paths[path];
    let readout = state.readout(&model);
    assert!(readout.contains(&format!("ranked {} of {}", drawn.rank, model.total)), "its rank: {readout}");
    let whole = |v: f64| retirecraft_ui::format::money(&model.currency, v, retirecraft_money::Style::NoMinor);
    let balance = format!("balance {}", whole(drawn.accounts[period]));
    assert!(readout.contains(&balance), "its balance at the year read: {readout}");
    let withdrawn = format!("{} withdrawn so far", whole(drawn.withdrawn[period]));
    assert!(readout.contains(&withdrawn), "and what it has withdrawn so far: {readout}");
    assert_eq!(
        readout.contains("first ran short in"),
        drawn.short_at.is_some(),
        "it says when it ran short only if it did: {readout}"
    );
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|n| n.starts_with("Simulated paths, one by one") && n.contains(&readout)), "{images:?}");
    let long = images.iter().filter(|n| n.starts_with("Simulated paths, one by one")).map(String::len).max();
    assert!(long.is_some_and(|l| l < 1000), "the chart's description is the summary, not a line for each path");
}

#[test]
fn with_no_path_focused_the_chart_is_described_by_the_year_s_counts_of_the_paths_drawn() {
    let (window, screen) = window();
    let screen = screen.borrow();
    let model = screen.sampled_paths().cloned().expect("a sample");
    let state = screen.paths_state();
    let period = state.period(&model);
    let text = state.readout(&model);
    assert!(text.contains(&format!("{} paths are drawn.", model.paths.len())), "{text}");
    let zero = format!("{} of them are at zero in {}.", model.at_zero(period), model.labels[period]);
    assert!(text.contains(&zero), "{text}");
    assert!(text.contains(&format!("{} of them are drawn.", model.drawn_short())), "those that ran short: {text}");
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|n| n.starts_with("Simulated paths, one by one") && n.contains(&text)), "{images:?}");
    let labels = names(&window, AccessRole::Label);
    assert!(
        labels.iter().any(|l| l.contains("spread evenly from the lowest end balance")),
        "how it was chosen: {labels:?}"
    );
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}
