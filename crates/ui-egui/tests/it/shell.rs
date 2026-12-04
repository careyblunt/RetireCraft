//! The app shell: its view model run headless (docs/07 §11.7 C11), the typed results of the operations it calls (C2),
//! and what a keyboard and a screen reader reach in it (C9, rule 21).

use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, edit, figures, history, project, sample, scenarios, what_if};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::projection::read_what_if;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Balances, FiguresList, Replayed, Saved, Scenarios, read};
use retirecraft_ui::shell::warnings::{Group, ShellWarning, WarningStore};
use retirecraft_ui::shell::{Committed, Intent, OpenAnswer, Shell, ShellModel, Source, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// A shell with the sample household open.
fn with_sample() -> ShellModel {
    set_lang(craft::i18n::Lang::EN);
    let mut model = ShellModel::new(Session::without_store);
    model.apply(Intent::Open(Source::Sample));
    model
}

/// A data folder holding two copies of the sample, `first` and `second`, and a shell over it with none open.
fn two_households() -> Result<(tempfile::TempDir, ShellModel), Box<dyn std::error::Error>> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let store = Store::new(dir.path());
    for id in ["first", "second"] {
        let mut household = sample::household()?;
        household.id = id.to_owned();
        store.save(&household, None)?;
    }
    let root = dir.path().to_path_buf();
    Ok((dir, ShellModel::new(move || Session::new(Store::new(root.clone())))))
}

fn scenario_name(model: &ShellModel, id: &str) -> Option<String> {
    model.scenarios().iter().find(|s| s.id == id).map(|s| s.name.clone())
}

fn rename(model: &mut ShellModel, name: &str) {
    let household = model.household().unwrap_or_default().to_owned();
    let renamed = model
        .command(scenarios::RENAME_SCENARIO, json!({ "household": household, "id": sample::SCENARIO, "name": name }));
    assert!(renamed.is_ok(), "{renamed:?}");
}

#[test]
fn switching_the_scenario_makes_the_cached_results_stale_and_they_are_made_again_for_it() {
    let mut model = with_sample();
    let cloned = model.command(
        scenarios::CLONE_SCENARIO,
        json!({ "household": sample::ID, "from": sample::SCENARIO, "id": "other", "name": "Other" }),
    );
    assert!(cloned.is_ok(), "{cloned:?}");
    assert!(model.projection().is_some(), "Overview's results are made when asked for");
    let before = model.cached_key().map(|(h, s, g)| (h.to_owned(), s.to_owned(), g));
    model.apply(Intent::SelectScenario("other".to_owned()));
    assert!(before.is_some_and(|(_, _, g)| g < model.generation()), "the cached results are older than the switch");
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("Other")), "the switch is announced: {said:?}");
    if let Some(screen) = model.projection() {
        screen.wait();
    }
    assert_eq!(model.cached_key().map(|(_, s, _)| s.to_owned()), Some("other".to_owned()), "made again for it");
}

#[test]
fn undo_and_redo_go_through_the_ops_journal() {
    let mut model = with_sample();
    let before = scenario_name(&model, sample::SCENARIO);
    rename(&mut model, "Renamed");
    assert_eq!(scenario_name(&model, sample::SCENARIO).as_deref(), Some("Renamed"));
    assert_eq!(model.can_undo_redo(), (true, false));
    let generation = model.generation();
    model.apply(Intent::Undo);
    assert_eq!(scenario_name(&model, sample::SCENARIO), before, "undo puts the name back");
    assert!(model.generation() > generation, "and makes cached results stale");
    assert_eq!(model.can_undo_redo(), (false, true));
    model.apply(Intent::Redo);
    assert_eq!(scenario_name(&model, sample::SCENARIO).as_deref(), Some("Renamed"), "redo makes the change again");
    let toasts = model.take_toasts();
    assert!(toasts.iter().any(|t| t.text.contains("Undone") && t.text.contains(scenarios::RENAME_SCENARIO)));
    assert!(toasts.iter().any(|t| t.text.contains("Redone")));
    // With nothing left to redo, the refusal is an error toast with its code, not silence.
    model.apply(Intent::Redo);
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "a refused redo is said");
}

#[test]
fn opening_another_household_with_unsaved_changes_asks_first() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert_eq!(model.household(), Some("first"));
    rename(&mut model, "Changed");
    assert!(model.unsaved());

    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    assert!(model.pending().is_some(), "the open waits for an answer");
    assert_eq!(model.household(), Some("first"), "and the household stays open meanwhile");
    model.apply(Intent::AnswerOpen(OpenAnswer::Cancel));
    assert_eq!((model.household(), model.unsaved()), (Some("first"), true), "Cancel keeps it, changes and all");

    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::AnswerOpen(OpenAnswer::Save));
    assert_eq!(model.household(), Some("second"), "Save saves, then opens the other");
    assert_eq!(model.can_undo_redo(), (false, false), "the closed household's journal went with it");

    // Nothing unsaved: no question.
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert!(model.pending().is_none());
    assert_eq!(scenario_name(&model, sample::SCENARIO).as_deref(), Some("Changed"), "the save was written");

    rename(&mut model, "Changed again");
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::AnswerOpen(OpenAnswer::DontSave));
    assert_eq!(model.household(), Some("second"));
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert_eq!(scenario_name(&model, sample::SCENARIO).as_deref(), Some("Changed"), "Don't Save lost the change");
}

fn warning(code: &str, year: Option<i32>, person: Option<&str>, account: Option<&str>) -> ShellWarning {
    ShellWarning {
        code: code.to_owned(),
        issue: false,
        tax_year: year.map(|y| (y, y.to_string())),
        person: person.map(str::to_owned),
        account: account.map(str::to_owned),
        path: None,
        data: json!({ "amount": 1200 }),
    }
}

#[test]
fn warnings_group_issues_first_then_by_tax_year_person_and_account() {
    let mut store = WarningStore::default();
    let run = vec![
        warning("general_code", None, None, None),
        warning("account_code", None, None, Some("isa")),
        warning("late_code", Some(2040), Some("alex"), None),
        warning("person_code", None, Some("alex"), Some("isa")),
        warning("early_code", Some(2030), None, None),
    ];
    assert_eq!(store.put("one run", run.clone()), run.len(), "every warning of a first run is new");
    store.put("another run", vec![ShellWarning::issue("bad_value", "people[0].age", "Too old.")]);
    let groups: Vec<Group> = store.groups().into_iter().map(|(group, _)| group).collect();
    assert_eq!(
        groups,
        [
            Group::Issues,
            Group::TaxYear(2030, "2030".to_owned()),
            Group::TaxYear(2040, "2040".to_owned()),
            Group::Person("alex".to_owned()),
            Group::Account("isa".to_owned()),
            Group::General,
        ]
    );
    for (_, warnings) in store.groups() {
        for warning in warnings {
            let text = warning.text();
            assert!(text.contains(&warning.code), "the code is shown: {text}");
            assert!(!warning.issue || text.contains("Too old"), "an Issue shows its message: {text}");
            assert!(warning.issue || text.contains("1200"), "a warning shows its data: {text}");
        }
    }
    let bare = ShellWarning::issue("stopped", "", "").text();
    assert!(bare.contains("stopped") && !bare.trim_end().ends_with(':'), "no empty data part: {bare}");
    assert_eq!(store.put("one run", run), 0, "the same warnings again are none new");
    assert_eq!(store.count(), 6);
}

#[test]
fn a_finished_run_puts_its_warnings_in_the_store_and_says_how_many_are_new() {
    let mut model = with_sample();
    if let Some(screen) = model.projection() {
        screen.wait();
    }
    model.poll();
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("finished")), "the finished run is announced: {said:?}");
    let new = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).count();
    assert_eq!(new > 0, model.warnings().count() > 0, "a new-warnings toast exactly when there are warnings");
}

/// Runs the current scenario's projection to its end and takes its warnings.
fn run_to_end(model: &mut ShellModel) {
    if let Some(screen) = model.projection() {
        screen.wait();
    }
    model.poll();
}

#[test]
fn the_count_and_the_panel_are_the_current_scenarios_latest_run_alone() {
    let mut model = with_sample();
    let cloned = model.command(
        scenarios::CLONE_SCENARIO,
        json!({ "household": sample::ID, "from": sample::SCENARIO, "id": "other", "name": "Other" }),
    );
    assert!(cloned.is_ok(), "{cloned:?}");
    assert_eq!(model.warning_count(), None, "before a run nothing is known, not zero");
    assert!(model.current_warnings().is_none());
    run_to_end(&mut model);
    let first = model.warning_count().unwrap_or_default();
    assert!(first > 0, "the sample's run warns, so a sum across runs would show");

    model.apply(Intent::SelectScenario("other".to_owned()));
    assert_eq!(model.warning_count(), None, "the other scenario has not run yet");
    run_to_end(&mut model);
    let own = model.projection().map(|screen| screen.output().map_or(0, |o| o.warnings.len()));
    assert_eq!(model.warning_count(), own, "the count is the other scenario's run alone");
    assert!(model.warnings().count() > model.warning_count().unwrap_or_default(), "the first run's are still kept");
}

#[test]
fn save_in_the_question_that_fails_keeps_the_household_open_and_says_why() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    // The file changes on disk behind the session's back, so the save is refused (R8).
    let file = Store::new(dir.path()).household_path("first").expect("a household path");
    let text = std::fs::read_to_string(&file).expect("the household's file");
    std::fs::write(&file, format!("{text}\n# changed elsewhere\n")).expect("the file is written");
    model.take_toasts();

    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    model.apply(Intent::AnswerOpen(OpenAnswer::Save));
    assert_eq!(model.household(), Some("first"), "nothing switches");
    assert!(model.unsaved(), "the changes are still there");
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "the failed save is said");
}

// The typed results (C2): each operation the shell calls reads into its struct, on the sample household.

fn sample_session() -> Session {
    let session = Session::without_store();
    let held = sample::household().and_then(|household| session.hold(household));
    assert!(held.is_ok(), "{held:?}");
    session
}

fn call(session: &Session, op: &str, args: Value) -> Result<Value, retirecraft_ops::OpError> {
    retirecraft_ops::call(session, op, args)
}

#[test]
fn list_scenarios_reads_into_its_result() {
    let listed = call(&sample_session(), scenarios::LIST_SCENARIOS, json!({"household": sample::ID}))
        .and_then(read::<Scenarios>);
    assert!(listed.is_ok_and(|l| l.scenarios.iter().any(|s| s.id == sample::SCENARIO)));
}

#[test]
fn list_figures_reads_into_its_result() {
    let listed =
        call(&sample_session(), figures::LIST_FIGURES, json!({"household": sample::ID})).and_then(read::<FiguresList>);
    assert!(listed.is_ok_and(|l| !l.pack.is_empty() && !l.years.is_empty()));
}

#[test]
fn list_balances_reads_into_its_result() {
    let listed =
        call(&sample_session(), edit::LIST_BALANCES, json!({"household": sample::ID})).and_then(read::<Balances>);
    assert!(listed.is_ok_and(|l| !l.balances.is_empty()));
}

#[test]
fn undo_and_redo_read_into_their_result() {
    let session = sample_session();
    let args = json!({"household": sample::ID, "id": sample::SCENARIO, "name": "Renamed"});
    assert!(call(&session, scenarios::RENAME_SCENARIO, args).is_ok());
    let undone = call(&session, history::UNDO, Value::Null).and_then(read::<Replayed>);
    assert!(undone.is_ok_and(|r| r.operation == scenarios::RENAME_SCENARIO && r.household.is_some()));
    assert!(call(&session, history::REDO, Value::Null).and_then(read::<Replayed>).is_ok());
}

#[test]
fn save_reads_into_its_result() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    let saved = call(model.session(), history::SAVE, json!({"household": "first"})).and_then(read::<Saved>);
    assert!(saved.is_ok_and(|s| s.saved.iter().any(|row| row.household == "first" && row.written)));
}

// The view: names, roles and the keyboard (C9).

/// The shell with the sample open on `view`, in a window, drawn for a few frames.
fn window(view: View) -> (Fixture, Rc<RefCell<Shell>>) {
    let mut model = with_sample();
    model.apply(Intent::Show(view));
    window_of(model)
}

/// The shell over `model`, in a window, drawn for a few frames.
fn window_of(model: ShellModel) -> (Fixture, Rc<RefCell<Shell>>) {
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    (fixture, shell)
}

fn focused_name(fixture: &Fixture) -> String {
    let tree = fixture.tree();
    tree.name_of(tree.focused_key()).unwrap_or_default().to_owned()
}

fn labels(fixture: &Fixture) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(AccessRole::Label))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

#[test]
fn every_control_has_a_name_and_role_and_the_runtime_finds_nothing_wrong() {
    let (mut window, shell) = window(View::Uncertainty);
    shell.borrow_mut().model.apply(Intent::SetPanel(true));
    window.idle(3);
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    // The names start with the visible labels, and the controls are buttons, not drawn shapes.
    for name in ["Households", "Overview", "Undo", "Redo", "Warnings", "Close warnings"] {
        let found = window.by_label(name);
        assert!(found.is_some(), "a control named {name}");
    }
    assert!(!window.by_role(Role::Node(AccessRole::Button)).is_empty());
    assert!(labels(&window).iter().any(|l| l.contains("is not built yet")), "the view says it is not built");
}

#[test]
fn f6_cycles_rail_top_bar_content_panel_and_status_bar_and_shift_f6_goes_back() {
    let (mut window, shell) = window(View::Uncertainty);
    shell.borrow_mut().model.apply(Intent::SetPanel(true));
    window.idle(3);
    let mut reached = Vec::new();
    for _ in 0..6 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
        assert!(window.focused().is_some(), "egui's own focus moves with F6");
        reached.push(focused_name(&window));
    }
    let starts = ["Households", "Scenario", "Overview", "Close warnings", "Figures", "Households"];
    for (name, start) in reached.iter().zip(starts) {
        assert!(name.starts_with(start), "F6 order {reached:?}");
    }
    window.key(Key::F6, Modifiers::SHIFT).idle(2);
    assert!(focused_name(&window).starts_with("Figures"), "Shift+F6 goes back round to the status bar");
}

#[test]
fn escape_closes_the_panel_and_gives_the_focus_back_to_the_warnings_button() {
    let (mut window, shell) = window(View::Uncertainty);
    let opener = window.by_label("Warnings: not run yet");
    assert!(opener.is_some());
    if let Some(opener) = opener {
        window.click(&opener).idle(3);
    }
    assert!(shell.borrow().model.panel(), "the button opens the panel");
    assert!(focused_name(&window).starts_with("Close warnings"), "and the focus goes into it");
    window.key(Key::Escape, Modifiers::NONE).idle(3);
    assert!(!shell.borrow().model.panel(), "Escape closes it");
    assert!(focused_name(&window).starts_with("Warnings"), "and the focus is back on its opener");
}

#[test]
fn the_what_if_banner_is_named_in_words_with_keep_and_discard_and_the_mode_is_announced() {
    let (mut window, shell) = window(View::Uncertainty);
    take_output(window.ctx());
    let toggle = window.by_label("What-if");
    assert!(toggle.is_some());
    if let Some(toggle) = toggle {
        window.click(&toggle).idle(2);
    }
    let said = take_output(window.ctx()).announcements;
    assert!(said.iter().any(|s| s.contains("What-if mode is on")), "{said:?}");
    let held = pack_edit(&mut shell.borrow_mut().model, 0.5);
    assert!(matches!(held, Ok(Committed::Held(1))), "{held:?}");
    window.idle(3);
    // The banner says the mode in words, not colour alone, and how many edits it holds.
    let names: Vec<String> =
        window.tree().update().nodes.iter().filter_map(|(_, node)| node.label().map(|l| l.to_string())).collect();
    assert!(names.iter().any(|n| n.contains("What-if: not saved")), "{names:?}");
    assert!(names.iter().any(|n| n.contains("1 edit is held")), "{names:?}");
    for action in ["Keep as new scenario", "Discard"] {
        assert!(window.by_label(action).is_some(), "the banner offers {action}");
    }
    assert!(window.by_label("What-if warnings: not run yet").is_some(), "the count says it is the what-if run's");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

#[test]
fn the_keyboard_reaches_keep_and_discard_and_discard_gives_the_focus_back_to_the_switch() {
    let mut model = with_sample();
    model.apply(Intent::Show(View::Uncertainty));
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.5).expect("the edit is taken");
    let (mut window, shell) = window_of(model);
    // F6 to the rail, then the top bar; then Tab through it to the banner's actions.
    window.key(Key::F6, Modifiers::NONE).idle(2);
    window.key(Key::F6, Modifiers::NONE).idle(2);
    assert!(focused_name(&window).starts_with("Scenario"), "{}", focused_name(&window));
    let mut reached = Vec::new();
    for _ in 0..12 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let name = focused_name(&window);
        reached.push(name.clone());
        if name.starts_with("Discard") {
            break;
        }
    }
    let at = |start: &str| reached.iter().position(|name| name.starts_with(start));
    assert!(at("Keep as new scenario").is_some() && at("Keep as new scenario") < at("Discard"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    take_output(window.ctx());
    assert!(!shell.borrow().model.what_if(), "Discard, taken from the keyboard, ends the mode");
    assert!(focused_name(&window).starts_with("What-if"), "the focus goes to the switch: {}", focused_name(&window));
}

#[test]
fn before_a_run_the_warnings_say_not_run_yet_rather_than_none() {
    let (mut window, shell) = window(View::Uncertainty);
    assert!(window.by_label("Warnings: not run yet").is_some(), "the count does not claim zero");
    shell.borrow_mut().model.apply(Intent::SetPanel(true));
    window.idle(3);
    let shown = labels(&window);
    assert!(shown.iter().any(|l| l.contains("not run yet")), "{shown:?}");
    assert!(!shown.iter().any(|l| l == "No warnings."), "the panel does not claim there are none");
}

#[test]
fn f6_keeps_the_focus_inside_the_unsaved_changes_question() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    let (mut window, shell) = window_of(model);
    assert!(shell.borrow().model.pending().is_some(), "the question is open");
    window.key(Key::Tab, Modifiers::NONE).idle(2);
    let inside = focused_name(&window);
    assert!(window.focused().is_some(), "the question has the focus");
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
        assert!(window.focused().is_some(), "F6 does not drop the focus");
        let now = focused_name(&window);
        assert_eq!(now, inside, "F6 does not move the focus out of the question");
    }
    assert!(shell.borrow().model.pending().is_some(), "and the question is still unanswered");
}

#[test]
fn the_new_warnings_toasts_show_warnings_opens_the_panel() {
    let (mut window, shell) = window(View::Overview);
    let mut action = None;
    // The projection runs on its own thread while the window keeps drawing.
    for _ in 0..600 {
        action = window.by_label("Show warnings");
        if action.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        window.idle(1);
    }
    assert!(action.is_some(), "the run's warnings are toasted with an action");
    assert!(!shell.borrow().model.panel());
    // The card slides in: it is clicked where it rests, found again by its accessibility node.
    window.settle();
    let action = window.by_label("Show warnings");
    assert!(action.is_some(), "the action is exposed to assistive technology");
    if let Some(action) = action {
        window.click(&action).idle(3);
    }
    assert!(shell.borrow().model.panel(), "the action opens the panel");
    assert!(focused_name(&window).starts_with("Close warnings"), "with the focus in it");
}

// The what-if mode (docs/07 §11.7 C4).

/// The scenario's pack values, as its projection used them, with the flat pack's tax rate set to `rate`.
fn pack_with_rate(session: &Session, household: &str, rate: f64) -> Result<Value, retirecraft_ops::OpError> {
    let args = json!({ "household": household, "scenario": sample::SCENARIO, "method": "deterministic" });
    let mut pack = call(session, project::NAME, args).and_then(read::<Output>)?.scenario_pack;
    if let Some(fields) = pack.as_object_mut() {
        fields.insert("rate".to_owned(), json!(rate));
    }
    Ok(pack)
}

/// Commits a change of the current scenario's tax rate, as the Overview's form does.
fn pack_edit(model: &mut ShellModel, rate: f64) -> Result<Committed, retirecraft_ops::OpError> {
    let household = model.household().unwrap_or_default().to_owned();
    let pack = pack_with_rate(model.session(), &household, rate)?;
    let args = json!({ "household": household, "scenario": sample::SCENARIO, "pack": pack });
    model.command(scenarios::SET_SCENARIO_PACK, args)
}

/// The deterministic path of `scenario`: its net worth each year and its tax over the plan.
fn path_of(output: &Output) -> (Vec<f64>, f64) {
    (output.periods.iter().map(|p| p.net_worth).collect(), output.summary.total_tax)
}

fn projected(session: &Session, household: &str, scenario: &str) -> Option<(Vec<f64>, f64)> {
    let args = json!({ "household": household, "scenario": scenario, "method": "deterministic" });
    call(session, project::NAME, args).and_then(read::<Output>).ok().as_ref().map(path_of)
}

/// The `what_if` of `scenario` with the edits the mode holds, as the ops give it, on the deterministic path.
fn what_if_of(model: &ShellModel, scenario: &str) -> Option<(Vec<f64>, f64)> {
    let edits: Vec<Value> = model.what_if_edits().iter().map(|e| json!({ "op": e.op, "args": e.args })).collect();
    let args = json!({
        "household": model.household(),
        "scenario": scenario,
        "edits": edits,
        "method": "deterministic",
        "seed": 7,
    });
    call(model.session(), what_if::NAME, args).and_then(read_what_if).ok().as_ref().map(path_of)
}

/// A stored household open, run once, so the session's dirty state means something (a sample is never dirty).
fn stored() -> Result<(tempfile::TempDir, ShellModel), Box<dyn std::error::Error>> {
    let (dir, mut model) = two_households()?;
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    Ok((dir, model))
}

/// Runs the current scenario's screen to its end, with few Monte Carlo paths.
fn run_quick(model: &mut ShellModel) {
    if let Some(screen) = model.projection() {
        screen.set_paths(40);
        screen.wait();
    }
    model.poll();
}

#[test]
fn in_the_what_if_mode_an_edit_is_held_and_the_screens_show_what_ifs_result_with_the_session_untouched() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let household = "first";
    let before = projected(model.session(), household, sample::SCENARIO);
    assert!(before.is_some());
    model.apply(Intent::SetWhatIf(true));
    assert!(model.take_announcements().iter().any(|s| s.contains("What-if mode is on")));
    assert!(matches!(pack_edit(&mut model, 0.45), Ok(Committed::Held(1))), "the edit is held, not applied");
    run_quick(&mut model);

    let shown = model.projection().and_then(|s| s.output().map(path_of));
    assert!(shown.is_some());
    assert_eq!(shown, what_if_of(&model, sample::SCENARIO), "the screen shows what_if's result");
    assert_ne!(shown, before, "which is not project's");
    assert!(model.projection().is_some_and(|s| s.shows_what_if()));
    assert!(model.status().run_mode.is_some_and(|m| m.contains("what-if")), "the status bar says it was a what-if");
    assert!(model.warning_count().is_some(), "the count is the what-if run's");

    // The session never saw the edit: nothing to save, nothing in its journal, the household as it was.
    assert!(!model.unsaved());
    assert_eq!(model.session().can_undo_redo(), (false, false));
    assert_eq!(projected(model.session(), household, sample::SCENARIO), before);

    // Undo and Redo take back and make again the held edit, not a change of the session.
    assert_eq!(model.can_undo_redo(), (true, false));
    model.apply(Intent::Undo);
    assert!(model.what_if_edits().is_empty());
    assert_eq!(model.can_undo_redo(), (false, true));
    model.apply(Intent::Redo);
    assert_eq!(model.what_if_edits().len(), 1);
    assert_eq!(model.session().can_undo_redo(), (false, false));

    // Save is refused, and said.
    model.take_toasts();
    model.apply(Intent::Save);
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "Save in the mode is refused aloud");
    assert!(!model.unsaved());
}

#[test]
fn keep_makes_a_new_scenario_whose_projection_is_the_what_if_result_and_switches_to_it() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let before: Vec<String> = model.scenarios().iter().map(|s| s.id.clone()).collect();
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    let expected = what_if_of(&model, sample::SCENARIO);
    assert!(expected.is_some());
    model.take_announcements();

    model.apply(Intent::KeepWhatIf);
    assert!(!model.what_if(), "Keep ends the mode");
    let new: Vec<String> = model.scenarios().iter().map(|s| s.id.clone()).filter(|id| !before.contains(id)).collect();
    assert_eq!(new.len(), 1, "one new scenario: {new:?}");
    let kept = new.first().cloned().unwrap_or_default();
    assert_eq!(model.scenario(), Some(kept.as_str()), "and it is the current one");
    assert_eq!(projected(model.session(), "first", &kept), expected, "its projection is the what-if result");
    assert_ne!(
        projected(model.session(), "first", sample::SCENARIO),
        expected,
        "the scenario it came from is as it was"
    );
    assert!(model.unsaved(), "the new scenario is a real change, to be saved");
    assert!(model.take_announcements().iter().any(|s| s.contains("Kept")), "Keep is announced");
}

#[test]
fn discard_leaves_no_scenario_and_a_clean_session() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let before = model.scenarios().to_vec();
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    run_quick(&mut model);
    model.take_announcements();

    model.apply(Intent::DiscardWhatIf);
    assert!(!model.what_if());
    assert!(model.what_if_edits().is_empty());
    assert_eq!(model.scenarios(), before.as_slice(), "no scenario is left behind");
    assert!(!model.unsaved());
    assert_eq!(model.can_undo_redo(), (false, false), "nothing to undo");
    assert!(model.take_announcements().iter().any(|s| s.contains("discarded")), "Discard is announced");
    assert_eq!(model.warning_count(), None, "the what-if run's warnings went with it");
}

#[test]
fn a_refused_what_if_edit_is_an_error_toast_that_names_it_and_keep_then_leaves_nothing() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let before = model.scenarios().to_vec();
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    let refused = model.command(
        scenarios::RENAME_SCENARIO,
        json!({ "household": "first", "id": "no-such-scenario", "name": "Nowhere" }),
    );
    assert!(matches!(refused, Ok(Committed::Held(2))), "held like any edit, for what_if to judge: {refused:?}");
    model.take_toasts();
    run_quick(&mut model);
    let errors: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert!(
        errors.iter().any(|t| t.contains('2') && t.contains(scenarios::RENAME_SCENARIO)),
        "the toast names the edit by its number and operation: {errors:?}"
    );
    assert!(model.what_if(), "the mode stays on");

    model.apply(Intent::KeepWhatIf);
    let errors: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert!(errors.iter().any(|t| t.contains('2') && t.contains(scenarios::RENAME_SCENARIO)), "{errors:?}");
    assert!(model.what_if() && model.what_if_edits().len() == 2, "the mode and its edits stay");
    assert_eq!(model.scenarios(), before.as_slice(), "no half-made scenario is left");
    assert!(!model.unsaved());
    assert_eq!(model.session().can_undo_redo(), (false, false));
}

#[test]
fn what_if_reads_into_its_result() {
    let session = sample_session();
    let pack = pack_with_rate(&session, sample::ID, 0.45).expect("the sample projects");
    let args = json!({
        "household": sample::ID,
        "scenario": sample::SCENARIO,
        "edits": [{ "op": scenarios::SET_SCENARIO_PACK, "args": { "scenario": sample::SCENARIO, "pack": pack } }],
        "method": "deterministic",
    });
    let read = call(&session, what_if::NAME, args).and_then(read_what_if);
    assert!(read.is_ok_and(|o| !o.periods.is_empty()), "the result reads as project's");
}
