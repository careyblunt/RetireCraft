//! The app shell: its view model run headless (docs/07 §11.7 C11), the typed results of the operations it calls (C2),
//! and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::overview::{expanded, open_fold};
use crate::{QUICK_PATHS, RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Color32, CornerRadius, Key, Modifiers, Rect, Shape, vec2};
use craft::theme::{Mode, Rgba, Size, contrast_ratio};
use craft::ui::contract::Role;
use craft::ui::runtime::env::{Env, RootEnv};
use craft::ui::runtime::frame::take_output;
use craft::ui::style::UiTokens;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::project::{MAX_PATHS, Output};
use retirecraft_ops::{Session, edit, figures, history, project, sample, scenarios, what_if};
use retirecraft_store::Store;
use retirecraft_ui::i18n::{set_lang, tr, trf};
use retirecraft_ui::projection::read_what_if;
use retirecraft_ui::screens::common::commit;
use retirecraft_ui::screens::spending_run::Settings as SpendingSettings;
use retirecraft_ui::sentences::Context;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::{Balances, FiguresList, Replayed, Saved, Scenarios, SessionStatus, read};
use retirecraft_ui::shell::screens::Group as RailGroup;
use retirecraft_ui::shell::warnings::{Group, ShellWarning, WarningStore};
use retirecraft_ui::shell::{
    AccentSeed, Committed, Destination, Intent, OpenAnswer, Region, Shell, ShellModel, Source, View, key_overrides,
};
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
        screen.set_paths(QUICK_PATHS);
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

/// What `session_status` says: whether anything is unsaved, and whether there is something to undo and to redo.
fn op_status(model: &ShellModel) -> (bool, bool, bool) {
    let status = call(model.session(), history::SESSION_STATUS, Value::Null).and_then(read::<SessionStatus>);
    assert!(status.is_ok(), "{status:?}");
    status.map_or((false, false, false), |s| (s.dirty(), s.can_undo, s.can_redo))
}

#[test]
fn save_and_undo_redo_follow_session_status_a_figures_change_included() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    let shell = |model: &ShellModel| {
        let (undo, redo) = model.can_undo_redo();
        (model.unsaved(), undo, redo)
    };
    assert_eq!(shell(&model), op_status(&model));
    assert_eq!(shell(&model), (false, false, false), "a household just opened");

    // A change to figures alone: no household is dirty, and Save is still offered.
    let years =
        call(model.session(), figures::LIST_FIGURES, json!({"household": "first"})).and_then(read::<FiguresList>);
    let year = years.ok().and_then(|l| l.years.first().map(|y| y.tax_year)).expect("the pack has a year");
    let set = model.command(
        figures::SET_FIGURES,
        json!({"household": "first", "tax_year": year, "figures": {"zero_rate_band": 0.0}}),
    );
    assert!(set.is_ok(), "{set:?}");
    assert_eq!(shell(&model), op_status(&model));
    assert_eq!(shell(&model), (true, true, false));

    model.apply(Intent::Undo);
    assert_eq!(shell(&model), op_status(&model));
    assert_eq!(shell(&model), (false, false, true));

    model.apply(Intent::Redo);
    assert_eq!(shell(&model), op_status(&model));
    assert_eq!(shell(&model), (true, true, false));
}

#[test]
fn save_after_a_figures_only_change_writes_the_figures_and_leaves_the_session_clean() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    let listed =
        call(model.session(), figures::LIST_FIGURES, json!({"household": "first"})).and_then(read::<FiguresList>);
    let (pack, year) =
        listed.ok().and_then(|l| l.years.first().map(|y| (l.pack.clone(), y.tax_year))).expect("the pack has a year");
    let on_disk = || {
        let files = Store::new(dir.path()).figures_files(&pack).expect("the figures files read");
        files.into_iter().find(|f| f.tax_year == year).map(|f| f.text)
    };
    let before = on_disk();
    let set = model.command(
        figures::SET_FIGURES,
        json!({"household": "first", "tax_year": year, "figures": {"zero_rate_band": 0.0}}),
    );
    assert!(set.is_ok(), "{set:?}");
    assert!(op_status(&model).0, "the figures are unsaved");
    model.take_toasts();

    model.apply(Intent::Save);
    assert!(!op_status(&model).0, "Save saved what session_status reported");
    assert!(!model.unsaved());
    let after = on_disk();
    assert_ne!(after, before, "the figures file changed on disk");
    assert!(after.is_some_and(|text| text.contains("zero_rate_band")), "and holds the change");
    let toasts = model.take_toasts();
    assert!(toasts.iter().all(|t| t.kind == ToastKind::Done), "no error is said: {toasts:?}");
    assert!(toasts.iter().any(|t| t.text == "Saved."), "the save is said: {toasts:?}");
}

#[test]
fn a_save_whose_figures_year_is_refused_names_it_and_keeps_it_unsaved() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    let listed =
        call(model.session(), figures::LIST_FIGURES, json!({"household": "first"})).and_then(read::<FiguresList>);
    let (pack, year) =
        listed.ok().and_then(|l| l.years.first().map(|y| (l.pack.clone(), y.tax_year))).expect("the pack has a year");
    rename(&mut model, "Changed");
    let set = model.command(
        figures::SET_FIGURES,
        json!({"household": "first", "tax_year": year, "figures": {"zero_rate_band": 0.0}}),
    );
    assert!(set.is_ok(), "{set:?}");
    // The year's file is written behind the session's back, so its save is refused (R8).
    let by_hand = json!({"years": {year.to_string(): {"revisions": {"zero_rate_band": 1}, "zero_rate_band": 7.0}}});
    Store::new(dir.path()).save_figures(&pack, year, Some(&by_hand)).expect("the figures file is written");
    model.take_toasts();

    model.apply(Intent::Save);
    let toasts = model.take_toasts();
    assert!(
        toasts.iter().any(|t| t.kind == ToastKind::Error && t.text.contains("changes to figures were not all saved")),
        "the refused year is named: {toasts:?}"
    );
    assert!(toasts.iter().all(|t| !t.text.contains("(figures_not_saved)")), "and not as its code: {toasts:?}");
    assert!(toasts.iter().all(|t| t.text != "Saved."), "the save is not said to have worked: {toasts:?}");
    let status = call(model.session(), history::SESSION_STATUS, Value::Null).and_then(read::<SessionStatus>);
    let unsaved = status.map(|s| s.dirty.figures.iter().any(|f| f.pack == pack && f.tax_year == year));
    assert!(matches!(unsaved, Ok(true)), "session_status still lists the year: {unsaved:?}");
    assert!(model.unsaved(), "the shell still says there are unsaved changes");
}

/// The error toast of a refused edit, and the error itself.
fn refused_toast(
    model: &mut ShellModel,
    scenario: &str,
) -> Result<(String, retirecraft_ops::OpError), Box<dyn std::error::Error>> {
    let household = model.household().unwrap_or_default().to_owned();
    model.take_toasts();
    let renamed =
        model.command(scenarios::RENAME_SCENARIO, json!({ "household": household, "id": scenario, "name": "Renamed" }));
    let error = renamed.err().ok_or("a scenario the household does not have is refused")?;
    let toasts: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert_eq!(toasts.len(), 1, "one error toast: {toasts:?}");
    Ok((toasts.concat(), error))
}

#[test]
fn an_error_toast_is_the_sentence_for_its_code_not_the_english_message() -> Result<(), Box<dyn std::error::Error>> {
    // docs/07 §9.1: the window says an error by its code, in the language in use, not by the English the operations
    // write for the CLI and MCP, which no catalogue can key on once it holds an id.
    let mut model = with_sample();
    let (first, first_error) = refused_toast(&mut model, "no-such-scenario")?;
    let (second, second_error) = refused_toast(&mut model, "another-missing-one")?;
    assert_eq!(first_error.code(), second_error.code());
    assert_ne!(first_error.to_string(), second_error.to_string(), "the two English messages differ");
    assert_eq!(first, second, "the same code is said in the same sentence, whatever the message");
    for (toast, error) in [(&first, &first_error), (&second, &second_error)] {
        assert!(!toast.contains(&error.to_string()), "the toast is not the English message: {toast}");
        assert!(toast.contains(error.code()), "the toast still gives the stable code: {toast}");
    }
    Ok(())
}

#[test]
fn a_save_with_only_housekeeping_notes_says_saved_and_shows_each_note_as_no_error() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    // As many snapshots as are kept, the oldest a folder: the save makes one more, and the oldest can't be removed.
    let history = dir.path().join(".history").join("first");
    std::fs::create_dir_all(history.join("0000000001-1.yaml")).expect("the folder is made");
    for n in 2..=retirecraft_store::HISTORY_KEPT {
        std::fs::write(history.join(format!("{n:010}-1.yaml")), "old").expect("a snapshot is written");
    }
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    model.take_toasts();

    model.apply(Intent::Save);
    let toasts = model.take_toasts();
    assert!(toasts.iter().any(|t| t.text == "Saved." && t.kind == ToastKind::Done), "the save worked: {toasts:?}");
    assert!(toasts.iter().all(|t| t.kind != ToastKind::Error), "a note is not an error: {toasts:?}");
    let note = toasts.iter().find(|t| t.text.contains("0000000001-1.yaml")).map(|t| t.text.clone()).unwrap_or_default();
    assert!(note.starts_with("An old snapshot could not be removed"), "the note in words of its own: {toasts:?}");
}

#[test]
fn a_save_that_saves_nothing_names_every_failure_in_its_toast() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    let listed =
        call(model.session(), figures::LIST_FIGURES, json!({"household": "first"})).and_then(read::<FiguresList>);
    let (pack, year) =
        listed.ok().and_then(|l| l.years.first().map(|y| (l.pack.clone(), y.tax_year))).expect("the pack has a year");
    rename(&mut model, "Changed");
    let set = model.command(
        figures::SET_FIGURES,
        json!({"household": "first", "tax_year": year, "figures": {"zero_rate_band": 0.0}}),
    );
    assert!(set.is_ok(), "{set:?}");
    // The household's file and the year's file are both written behind the session's back, so both saves are refused.
    let store = Store::new(dir.path());
    let mut elsewhere = sample::household().expect("the sample");
    elsewhere.id = "first".to_owned();
    elsewhere.name = "Changed in another program".to_owned();
    let hash = store.load("first").expect("the household reads").hash;
    store.save(&elsewhere, Some(&hash)).expect("the household is written");
    let by_hand = json!({"years": {year.to_string(): {"revisions": {"zero_rate_band": 1}, "zero_rate_band": 7.0}}});
    store.save_figures(&pack, year, Some(&by_hand)).expect("the figures file is written");
    model.take_toasts();

    model.apply(Intent::Save);
    let toasts = model.take_toasts();
    let error = toasts.iter().find(|t| t.kind == ToastKind::Error).map(|t| t.text.clone()).unwrap_or_default();
    assert!(error.contains("first"), "the household is named: {toasts:?}");
    assert!(error.contains(&pack) && error.contains(&year.to_string()), "the figures year is named: {toasts:?}");
    assert!(toasts.iter().all(|t| t.text != "Saved."), "the save is not said to have worked: {toasts:?}");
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
        message: None,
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
            let text = warning.text(&Context::default());
            assert!(!text.contains(&warning.code), "the code is not shown: {text}");
            assert!(!warning.issue || text.contains("Too old"), "an Issue shows its message: {text}");
            assert!(warning.issue || text.contains("1200"), "a warning shows its data: {text}");
        }
    }
    let bare = ShellWarning::issue("stopped", "", "").text(&Context::default());
    assert!(!bare.trim().is_empty() && !bare.contains("stopped") && !bare.trim_end().ends_with(':'), "{bare}");
    assert_eq!(store.put("one run", run), 0, "the same warnings again are none new");
    assert_eq!(store.count(), 6);
}

#[test]
fn a_finished_run_puts_its_warnings_in_the_store_and_says_how_many_are_new() {
    let mut model = with_sample();
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
        screen.wait();
    }
    model.poll();
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("finished")), "the finished run is announced: {said:?}");
    let new = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).count();
    assert_eq!(new > 0, model.warnings().count() > 0, "a new-warnings toast exactly when there are warnings");
}

/// Runs the current scenario's projection, with few paths, to its end and takes its warnings.
fn run_to_end(model: &mut ShellModel) {
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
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
    // The shell's own controls, with the panel open. Every view is built now (#162), so the one this test once used, a
    // placeholder, is gone; Settings is drawn under the shell instead.
    let (mut window, shell) = window(View::Settings);
    shell.borrow_mut().model.apply(Intent::SetPanel(true));
    window.idle(3);
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    // The names start with the visible labels, and the controls are buttons, not drawn shapes.
    for name in ["Households", "Results", "Undo", "Redo", "Warnings", "Close warnings"] {
        let found = window.by_label(name);
        assert!(found.is_some(), "a control named {name}");
    }
    assert!(!window.by_role(Role::Node(AccessRole::Button)).is_empty());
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
    // The content's first stop is the view tabs, where the focus lands on the tab shown, as in any tab list.
    let starts = ["Households", "Scenario", "Uncertainty", "Close warnings", "Figures", "Households"];
    for (name, start) in reached.iter().zip(starts) {
        assert!(name.starts_with(start), "F6 order {reached:?}");
    }
    window.key(Key::F6, Modifiers::SHIFT).idle(2);
    assert!(focused_name(&window).starts_with("Figures"), "Shift+F6 goes back round to the status bar");
}

/// The names of the controls the window shows, which a keyboard or a screen reader reaches by name.
fn control_names(fixture: &Fixture) -> Vec<String> {
    let tree = fixture.tree();
    [
        AccessRole::Button,
        AccessRole::Tab,
        AccessRole::ComboBox,
        AccessRole::SpinButton,
        AccessRole::TextInput,
        AccessRole::Slider,
        AccessRole::CheckBox,
    ]
    .into_iter()
    .flat_map(|role| tree.with_role(Role::Node(role)))
    .map(|k| tree.name_of(k).unwrap_or_default().to_owned())
    .collect()
}

/// The shell with the sample open on `view`, drawn once the runs the view shows have landed, so the controls of their
/// results are in the tree too. The simulated runs ask for few paths, so they are quick.
fn landed_window(view: View) -> (Fixture, Rc<RefCell<Shell>>) {
    let mut model = with_sample();
    model.set_spending_settings(SpendingSettings { paths: Some(QUICK_PATHS), ..SpendingSettings::default() });
    model.apply(Intent::Show(view));
    let (mut fixture, shell) = window_of(model);
    {
        let model = &mut shell.borrow_mut().model;
        match view {
            View::Overview | View::NetWorth => {
                if let Some(screen) = model.projection() {
                    screen.set_paths(QUICK_PATHS);
                    screen.wait();
                }
            }
            View::Uncertainty => {
                if let Some(screen) = model.uncertainty() {
                    screen.set_paths(QUICK_PATHS);
                    screen.wait();
                }
            }
            View::CashFlow | View::TaxYear | View::Withdrawals => {
                if let Some(run) = model.cash_flow() {
                    run.wait();
                }
            }
            View::Expenses | View::SpendingRule => {
                if let Some(run) = model.spending() {
                    run.wait();
                }
            }
            _ => {}
        }
    }
    fixture.idle(6);
    (fixture, shell)
}

#[test]
fn no_two_controls_share_a_name_on_any_view_rail_and_tabs_included() {
    for destination in Destination::ALL {
        for view in destination.views().iter().copied() {
            let (window, _shell) = landed_window(view);
            if matches!(view, View::Overview | View::Uncertainty | View::CashFlow) {
                let charts = window.tree().with_role(Role::Node(AccessRole::Image)).len();
                assert!(charts > 0, "{view:?} is read with its results drawn");
            }
            let mut names = control_names(&window);
            assert!(names.contains(&destination.title().to_owned()), "the rail names {destination:?}: {names:?}");
            // "Pick a date" is the name craft's date picker gives its calendar button whatever its field is; that is
            // held for the project lead as a craft-libs finding, not fixed here.
            names.retain(|name| name != "Pick a date");
            names.sort();
            let twice: Vec<&String> = names.windows(2).filter(|pair| pair[0] == pair[1]).map(|pair| &pair[0]).collect();
            assert!(twice.is_empty(), "{view:?} shares {twice:?}");
        }
    }
}

#[test]
fn a_destination_of_one_view_has_no_tab_and_f6_still_reaches_its_first_control() {
    for destination in Destination::ALL.into_iter().filter(|d| !d.tabbed()) {
        let (mut window, _shell) = window(destination.first());
        let names = control_names(&window);
        let entries = names.iter().filter(|name| *name == destination.title()).count();
        assert_eq!(entries, 1, "the rail's entry, and no tab beside it: {names:?}");
        let mut reached = Vec::new();
        for _ in 0..3 {
            window.key(Key::F6, Modifiers::NONE).idle(2);
            reached.push(focused_name(&window));
        }
        assert!(reached[0].starts_with("Households") && reached[1].starts_with("Scenario"), "F6 order {reached:?}");
        assert!(!reached[2].is_empty(), "F6 puts the focus on a named control of the content: {reached:?}");
        // Tab runs rail, then content, with the panel closed: the content's first stop comes straight after the
        // rail's last.
        window.key(Key::Tab, Modifiers::SHIFT).idle(2);
        let before = focused_name(&window);
        assert_eq!(before, Destination::Preferences.title(), "{destination:?}: F6 went to the first stop: {reached:?}");
    }
}

/// The view tabs the window shows, each with whether it says it is selected, in reading order.
fn view_tabs(fixture: &Fixture) -> Vec<(String, Option<bool>)> {
    let tree = fixture.tree();
    let mut tabs: Vec<_> = tree
        .with_role(Role::Node(AccessRole::Tab))
        .into_iter()
        .map(|k| {
            let left = tree.bounds_of(k).map_or(f32::NAN, |r| r.left());
            (left, tree.name_of(k).unwrap_or_default().to_owned(), tree.selected_of(k))
        })
        .collect();
    tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
    tabs.into_iter().map(|(_, name, selected)| (name, selected)).collect()
}

#[test]
fn paired_views_are_tabs_that_say_which_is_shown_and_the_keyboard_switches_them() {
    let (mut window, shell) = window(View::Uncertainty);
    // Tabs, not buttons: each says it is a tab, and the shown one, only it, says it is selected.
    let tabs = view_tabs(&window);
    let expected = [(tr("Overview").to_owned(), Some(false)), (tr("Uncertainty").to_owned(), Some(true))];
    assert_eq!(tabs, expected, "the Results tabs");
    // F6 to the content lands on the shown tab; Left moves along the strip and Enter shows the tab there.
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
    }
    assert_eq!(focused_name(&window), tr("Uncertainty"), "F6 reaches the strip on the shown tab");
    window.key(Key::ArrowLeft, Modifiers::NONE).idle(2);
    assert_eq!(shell.borrow().model.view(), View::Uncertainty, "an arrow moves along the strip, and shows nothing yet");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert_eq!(shell.borrow().model.view(), View::Overview, "Enter shows the tab the arrow went to");
    let expected = [(tr("Overview").to_owned(), Some(true)), (tr("Uncertainty").to_owned(), Some(false))];
    assert_eq!(view_tabs(&window), expected, "the selected state follows the view shown");
    // The keyboard stays in the strip, on the tab it showed, and Tab leaves it for the view.
    assert_eq!(focused_name(&window), tr("Overview"));
    window.key(Key::Tab, Modifiers::NONE).idle(2);
    let after = focused_name(&window);
    assert!(
        !after.is_empty() && after != tr("Overview") && after != tr("Uncertainty"),
        "Tab leaves the strip: {after}"
    );
}

#[test]
fn the_what_if_switch_is_a_toggle_that_says_whether_it_is_on() {
    let (mut window, shell) = window(View::Start);
    let toggled = |window: &Fixture| {
        let found = window.by_label(tr("What-if"));
        found.and_then(|switch| window.tree().toggled_of(switch.node))
    };
    assert_eq!(toggled(&window), Some(craft::behavior::Mixed::Same(false)), "a toggle, off");
    shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
    window.idle(3);
    assert_eq!(toggled(&window), Some(craft::behavior::Mixed::Same(true)), "the toggle says it is on");
    shell.borrow_mut().model.apply(Intent::DiscardWhatIf);
    window.idle(3);
    assert_eq!(toggled(&window), Some(craft::behavior::Mixed::Same(false)), "and off again");
}

/// The rail's headings and buttons in reading order, each with its node: what a screen reader reads down the rail.
fn rail_nodes(fixture: &Fixture) -> Vec<(String, craft::ui::testing::access::NodeKey)> {
    let tree = fixture.tree();
    let rail = tree.keys().into_iter().find(|k| tree.name_of(*k) == Some(Region::Rail.title()));
    let mut found = Vec::new();
    let mut pending: Vec<_> = rail.into_iter().collect();
    while let Some(key) = pending.pop() {
        let role = tree.role_of(key);
        if role == Some(Role::Node(AccessRole::Heading)) || role == Some(Role::Node(AccessRole::Button)) {
            found.push((tree.name_of(key).unwrap_or_default().to_owned(), key));
        }
        pending.extend(tree.children_of(key).into_iter().rev());
    }
    found
}

/// Hands the shell the commands that fired, as the window does with each frame's output.
fn run_fired(window: &mut Fixture, shell: &RefCell<Shell>) {
    let fired = take_output(window.ctx()).fired;
    shell.borrow_mut().run(&fired);
    window.idle(3);
}

#[test]
fn the_rail_reads_down_as_a_plan_is_built_with_headings_that_tab_passes_and_preferences_at_the_foot() {
    let (mut window, _shell) = window(View::Overview);
    let nodes = rail_nodes(&window);
    let tree = window.tree();
    let at = |name: &str| nodes.iter().position(|(n, _)| n == name);
    let top = |name: &str| {
        nodes.iter().find(|(n, _)| n == name).and_then(|(_, k)| tree.bounds_of(*k)).map(|r| r.top()).unwrap_or(f32::NAN)
    };
    // Each group's heading is a heading, and its entries follow it, before the next group's heading, down the screen.
    let mut groups = Vec::new();
    for group in RailGroup::ALL {
        let heading = nodes.iter().find(|(n, _)| n == group.title()).map(|(_, k)| *k);
        assert_eq!(
            heading.and_then(|k| tree.role_of(k)),
            Some(Role::Node(AccessRole::Heading)),
            "{group:?}: {nodes:?}"
        );
        groups.push((at(group.title()), group.destinations().iter().map(|d| at(d.title())).collect::<Vec<_>>()));
    }
    for (at, (heading, rows)) in groups.iter().enumerate() {
        let next = groups.get(at + 1).and_then(|(h, _)| *h).unwrap_or(usize::MAX);
        assert!(rows.iter().all(|row| row.is_some_and(|row| Some(row) > *heading && row < next)), "{nodes:?}");
    }
    // What the plan needs comes first, then what confirms the situation, then the plan and its results (#332).
    let rows = |destinations: &[Destination]| destinations.iter().map(|d| top(d.title())).collect::<Vec<f32>>();
    let details = rows(&[Destination::Income, Destination::Accounts, Destination::Spending, Destination::Events]);
    let check = rows(&[Destination::Timeline, Destination::NetWorth, Destination::CashFlow]);
    let plan = rows(&[Destination::Scenarios, Destination::Overview]);
    let below = |above: &[f32], under: &[f32]| above.iter().all(|a| under.iter().all(|u| a < u));
    assert!(below(&details, &check) && below(&check, &plan), "details {details:?}, check {check:?}, plan {plan:?}");
    // Households heads the rail; Preferences stands at its foot, apart from the groups: further below Results than
    // a row is high.
    assert_eq!(at(tr("Households")), Some(0), "{nodes:?}");
    assert_eq!(at(Destination::Preferences.title()), Some(nodes.len() - 1), "{nodes:?}");
    let results = nodes.iter().find(|(n, _)| n == Destination::Overview.title()).and_then(|(_, k)| tree.bounds_of(*k));
    let preferences =
        nodes.iter().find(|(n, _)| n == Destination::Preferences.title()).and_then(|(_, k)| tree.bounds_of(*k));
    let apart = results.zip(preferences).map(|(r, p)| p.top() - r.bottom() > r.height());
    assert_eq!(apart, Some(true), "Results {results:?}, Preferences {preferences:?}");
    // The open screen's entry says it is selected, and only it.
    let selected: Vec<&str> = nodes
        .iter()
        .filter(|(_, k)| {
            tree.selected_of(*k) == Some(true) || tree.toggled_of(*k) == Some(craft::behavior::Mixed::Same(true))
        })
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(selected, [Destination::Overview.title()]);
    // Tab goes from entry to entry, down the rail, and never stops on a heading.
    let entries: Vec<&str> = nodes
        .iter()
        .filter(|(_, k)| tree.role_of(*k) == Some(Role::Node(AccessRole::Button)))
        .map(|(n, _)| n.as_str())
        .collect();
    window.key(Key::F6, Modifiers::NONE).idle(2);
    let mut reached = vec![focused_name(&window)];
    while reached.len() < entries.len() {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        reached.push(focused_name(&window));
    }
    assert_eq!(reached, entries, "Tab down the rail");
}

#[test]
fn preferences_opens_on_settings_with_figures_its_second_tab_by_its_chord_and_by_its_row() {
    let (mut window, shell) = window(View::Overview);
    // Ctrl+, (Cmd+, on macOS) is the command's chord, which the row shows.
    window.key(Key::Comma, Modifiers::COMMAND).idle(2);
    run_fired(&mut window, &shell);
    assert_eq!(shell.borrow().model.view(), View::Settings, "the chord opens Preferences on Settings");
    let tabs = (window.by_label(View::Settings.title()), window.by_label(View::Figures.title()));
    let order = match tabs {
        (Some(settings), Some(figures)) => Some(settings.rect.left() < figures.rect.left()),
        _ => None,
    };
    assert_eq!(order, Some(true), "Settings is the first tab and Figures the second");
    let row = rail_nodes(&window).into_iter().find(|(n, _)| n == Destination::Preferences.title());
    assert!(row.is_some_and(|(_, k)| window.tree().shortcut_of(k).is_some()), "the row names its chord");
    // The row runs the same command.
    shell.borrow_mut().model.apply(Intent::Show(View::Overview));
    window.idle(3);
    let row = window.by_label(Destination::Preferences.title());
    assert!(row.is_some());
    if let Some(row) = row {
        window.click(&row).idle(2);
    }
    run_fired(&mut window, &shell);
    assert_eq!(shell.borrow().model.view(), View::Settings, "the row opens Preferences on Settings");
}

#[test]
fn preferences_opened_by_its_chord_from_the_content_says_the_view_it_opens() {
    let (mut window, shell) = window(View::Overview);
    // F6 from no region goes to the rail, the top bar, then the content, where it lands on the view tabs.
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
    }
    assert_eq!(focused_name(&window), tr("Overview"), "the focus is in the content");
    take_output(window.ctx());
    window.key(Key::Comma, Modifiers::COMMAND).idle(2);
    run_fired(&mut window, &shell);
    assert_eq!(shell.borrow().model.view(), View::Settings, "the view changed away from the focus");
    let said = take_output(window.ctx()).announcements;
    assert!(said.iter().any(|s| s.contains(View::Settings.title())), "the view it opened is said: {said:?}");
}

#[test]
fn preferences_with_no_household_open_says_one_is_needed_and_stays_on_start() {
    set_lang(craft::i18n::Lang::EN);
    let mut model = ShellModel::new(Session::without_store);
    model.apply(Intent::OpenPreferences);
    assert_eq!(model.view(), View::Start);
    let toasts = model.take_toasts();
    assert_eq!(toasts.len(), 1, "the chord, pressed with no household, says why nothing opened");
    assert!(toasts.iter().all(|t| t.kind == ToastKind::Error), "a refusal, which stays until it is dismissed");
}

#[test]
fn escape_closes_the_panel_and_gives_the_focus_back_to_the_warnings_button() {
    // Start starts no run, so the button does not change its label or move while the test clicks it.
    let (mut window, shell) = window(View::Start);
    // The warnings button, whatever its count says.
    let opener = window
        .by_role(Role::Node(AccessRole::Button))
        .into_iter()
        .find(|b| window.tree().name_of(b.node).is_some_and(|n| n.starts_with("Warnings")));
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
    // The longest run there is, so the what-if run cannot land before the count is read: with less load a run at the
    // default size sometimes did (#276).
    if let Some(screen) = shell.borrow_mut().model.uncertainty() {
        screen.set_paths(MAX_PATHS);
    }
    window.idle(2);
    take_output(window.ctx());
    // One click: the switch stays where it is when a run lands, so a click aimed at it lands on it (#301).
    let switch = window.by_label("What-if").expect("the top bar has the what-if switch");
    window.click(&switch);
    assert!(shell.borrow().model.what_if(), "the click turns the mode on");
    window.idle(2);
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
    // The scenario selector waits for the mode to end, and says why.
    let selector = window.by_label("Scenario");
    let why = selector.and_then(|s| window.tree().description_of(s.node).map(str::to_owned));
    assert!(why.as_deref().is_some_and(|d| d.contains("Finish or discard")), "{why:?}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    // The longest run is not left going after the test.
    shell.borrow_mut().model.apply(Intent::CancelRun);
}

#[test]
fn the_keyboard_reaches_keep_and_discard_and_discard_gives_the_focus_back_to_the_switch() {
    let mut model = with_sample();
    model.apply(Intent::Show(View::Uncertainty));
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.5).expect("the edit is taken");
    let (mut window, shell) = window_of(model);
    // F6 to the rail, then the top bar, whose first control the keyboard can reach is the switch while the scenario
    // selector is disabled; then Tab through it to the banner's actions.
    window.key(Key::F6, Modifiers::NONE).idle(2);
    window.key(Key::F6, Modifiers::NONE).idle(2);
    assert!(focused_name(&window).starts_with("What-if"), "{}", focused_name(&window));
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

/// The warnings count's words for what `shell`'s model knows now, in the language in use.
fn count_words(shell: &RefCell<Shell>) -> String {
    let model = &shell.borrow().model;
    match (model.warning_count(), model.what_if()) {
        (Some(n), false) => trf("Warnings: {n}", &[("n", &n.to_string())]),
        (Some(n), true) => trf("What-if warnings: {n}", &[("n", &n.to_string())]),
        (None, false) => tr("Warnings: not run yet").to_owned(),
        (None, true) => tr("What-if warnings: not run yet").to_owned(),
    }
}

/// Draws frames until the warnings count shows `done`'s state, for at most [`RUN_TIMEOUT`].
fn draw_until_counted(window: &mut Fixture, shell: &RefCell<Shell>, done: impl Fn(&ShellModel) -> bool) -> bool {
    wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        done(&shell.borrow().model) && window.by_label(&count_words(shell)).is_some()
    })
}

/// Draws frames until a control named `name` is shown, for at most [`RUN_TIMEOUT`].
fn draw_until_shown(window: &mut Fixture, name: &str) -> bool {
    wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        window.by_label(name).is_some()
    })
}

#[test]
fn the_what_if_switch_stays_still_as_runs_land_an_edit_is_made_and_the_mode_changes_in_english_and_longer_words() {
    // The count and Save, after the switch, change their words when a run lands, an edit is made and the mode turns
    // on; a pointer aimed at the switch just before must still find it there (#301). The pseudo locale's words are
    // longer than English, as many languages' are. A stored household, as the sample's Save never changes its words.
    for lang in [craft::i18n::Lang::EN, craft::i18n::Lang::PSEUDO] {
        let (_dir, mut model) = stored().expect("a stored household open");
        set_lang(lang);
        model.set_spending_settings(SpendingSettings { paths: Some(QUICK_PATHS), ..SpendingSettings::default() });
        // Start starts no run, so the count is surely "not run yet" when the switch is measured.
        model.apply(Intent::Show(View::Start));
        let (mut window, shell) = window_of(model);
        let not_run = tr("Warnings: not run yet");
        if lang == craft::i18n::Lang::PSEUDO {
            assert_ne!(not_run, "Warnings: not run yet", "the pseudo locale's words are its own");
        }
        assert!(window.by_label(not_run).is_some(), "{lang:?}: no run has landed yet, and the count says so");
        assert!(window.by_label(tr("Save")).is_some(), "{lang:?}: nothing is unsaved yet");
        let before = window.by_label(tr("What-if")).map(|switch| switch.rect);
        assert!(before.is_some(), "the top bar has the what-if switch");
        let switch = |window: &Fixture| window.by_label(tr("What-if")).map(|switch| switch.rect);

        // A run lands: the count changes from "not run yet" to a number.
        {
            let model = &mut shell.borrow_mut().model;
            model.apply(Intent::Show(View::Uncertainty));
            if let Some(screen) = model.uncertainty() {
                screen.set_paths(QUICK_PATHS);
            }
        }
        let landed = draw_until_counted(&mut window, &shell, |model| model.warning_count().is_some());
        assert!(landed, "{lang:?}: the run lands and the count says how many");
        assert_eq!(switch(&window), before, "{lang:?}: the switch is where it was before the run landed");

        // An edit: Save says there are changes.
        let edited = pack_edit(&mut shell.borrow_mut().model, 0.5);
        assert!(matches!(edited, Ok(Committed::Applied { .. })), "{edited:?}");
        assert!(draw_until_shown(&mut window, tr("Save changes")), "{lang:?}: Save says there are unsaved changes");
        assert_eq!(switch(&window), before, "{lang:?}: the switch is where it was before the edit");

        // The mode turns on with the edit unsaved: Save goes back to "Save", and the count is the what-if run's, read
        // while that run, the longest there is, has not landed.
        {
            let model = &mut shell.borrow_mut().model;
            if let Some(screen) = model.uncertainty() {
                screen.set_paths(MAX_PATHS);
            }
            model.apply(Intent::SetWhatIf(true));
        }
        let what_if_not_run = tr("What-if warnings: not run yet");
        assert!(draw_until_shown(&mut window, what_if_not_run), "{lang:?}: the count says it is the what-if run's");
        assert!(window.by_label(what_if_not_run).is_some() && window.by_label(tr("Save")).is_some(), "{lang:?}");
        assert_eq!(switch(&window), before, "{lang:?}: the switch is where it was before the mode changed");
        shell.borrow_mut().model.apply(Intent::CancelRun);
    }
    set_lang(craft::i18n::Lang::EN);
}

#[test]
fn before_a_run_the_warnings_say_not_run_yet_rather_than_none() {
    // Start shows the open household but starts no run, so no run can land before the checks, however fast it is.
    let (mut window, shell) = window(View::Start);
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
    let mut model = with_sample();
    model.apply(Intent::Show(View::Overview));
    // Few paths from the first: the run at the default size is cancelled at once.
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
    }
    let (mut window, shell) = window_of(model);
    // The projection runs on its own thread while the window keeps drawing: wait for it, then let the window take it.
    if let Some(screen) = shell.borrow_mut().model.projection() {
        screen.wait();
    }
    window.idle(3);
    let action = window.by_label("Show warnings");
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

#[test]
fn a_sample_of_the_registry_opens_as_a_sample_with_its_own_scenarios() {
    set_lang(craft::i18n::Lang::EN);
    for id in [sample::UK_ENGLAND_COUPLE, sample::UK_SCOTLAND_SINGLE] {
        let mut model = ShellModel::new(Session::without_store);
        model.apply(Intent::Open(Source::Registry(id.to_owned())));
        assert_eq!(model.household(), Some(id));
        assert!(model.is_sample(), "{id} is labelled as a sample");
        assert!(!model.scenarios().is_empty(), "{id} has scenarios");
        assert_ne!(model.view(), View::Start, "opening a household leaves Start");
    }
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
        screen.set_paths(QUICK_PATHS);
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
fn discard_from_another_view_leaves_no_what_if_run_in_the_status_bar() {
    let (_dir, mut model) = stored().expect("a stored household open");
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    run_quick(&mut model);
    assert!(model.status().run_mode.is_some_and(|m| m.contains("what-if")));
    // Away from Overview, so no screen runs again before the status bar is read.
    model.apply(Intent::Show(View::Uncertainty));
    model.apply(Intent::DiscardWhatIf);
    assert!(!model.status().run_mode.is_some_and(|m| m.contains("what-if")), "{:?}", model.status().run_mode);
}

#[test]
fn a_refused_what_if_edit_is_an_error_toast_that_names_it_and_keep_then_leaves_nothing() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let before = model.scenarios().to_vec();
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    let refused = model.command(
        scenarios::RENAME_SCENARIO,
        // No `name`: what_if refuses it with `bad_arguments`.
        json!({ "household": "first", "id": sample::SCENARIO }),
    );
    assert!(matches!(refused, Ok(Committed::Held(2))), "held like any edit, for what_if to judge: {refused:?}");
    model.take_toasts();
    run_quick(&mut model);
    let errors: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert!(
        errors.iter().any(|t| t.contains("What-if edit 2") && t.contains(scenarios::RENAME_SCENARIO)),
        "the toast names the edit by its number and operation: {errors:?}"
    );
    assert!(model.what_if(), "the mode stays on");

    // Another edit runs again, and the same edit refuses it again: that is said once, not on every run.
    pack_edit(&mut model, 0.46).expect("the edit is taken");
    run_quick(&mut model);
    let again = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).count();
    assert_eq!(again, 0, "the same refused edit is not toasted again");

    model.apply(Intent::KeepWhatIf);
    let errors: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert!(
        errors.iter().any(|t| t.contains("What-if edit 2") && t.contains(scenarios::RENAME_SCENARIO)),
        "{errors:?}"
    );
    assert!(model.what_if() && model.what_if_edits().len() == 3, "the mode and its edits stay");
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

/// The flat pack's tax rate `scenario` projects with.
fn rate_of(session: &Session, household: &str, scenario: &str) -> Option<Value> {
    let args = json!({ "household": household, "scenario": scenario, "method": "deterministic" });
    call(session, project::NAME, args).and_then(read::<Output>).ok().and_then(|o| o.scenario_pack.get("rate").cloned())
}

#[test]
fn in_the_what_if_mode_the_scenario_stays_and_keep_clones_the_one_the_mode_started_on() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let cloned = model.command(
        scenarios::CLONE_SCENARIO,
        json!({ "household": "first", "from": sample::SCENARIO, "id": "other", "name": "Other" }),
    );
    assert!(cloned.is_ok(), "{cloned:?}");
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    let expected = what_if_of(&model, sample::SCENARIO);
    let base_before = projected(model.session(), "first", sample::SCENARIO);
    model.take_toasts();

    model.apply(Intent::SelectScenario("other".to_owned()));
    assert_eq!(model.scenario(), Some(sample::SCENARIO), "the scenario does not change in the mode");
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "and the refusal is said");

    model.apply(Intent::KeepWhatIf);
    let kept = model.scenario().unwrap_or_default().to_owned();
    assert!(kept != sample::SCENARIO && kept != "other", "Keep switches to a new scenario: {kept}");
    assert_eq!(projected(model.session(), "first", &kept), expected, "which holds the edits");
    assert_eq!(projected(model.session(), "first", sample::SCENARIO), base_before, "the base is as it was");
}

#[test]
fn the_mode_does_not_hold_deleting_its_scenario_and_keep_leaves_it() {
    let (_dir, mut model) = stored().expect("a stored household open");
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    model.take_toasts();
    let deleted = model
        .command(scenarios::DELETE_SCENARIO, json!({ "household": "first", "id": sample::SCENARIO, "confirm": true }));
    assert!(deleted.is_err(), "{deleted:?}");
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "the refusal is said");
    assert!(model.what_if() && model.what_if_edits().len() == 1, "the mode and its edits stay");
    model.apply(Intent::KeepWhatIf);
    assert!(model.scenarios().iter().any(|s| s.id == sample::SCENARIO), "the scenario is still there");
}

#[test]
fn keep_retargets_a_rename_and_a_clone_of_the_base_and_its_result_is_what_the_mode_showed() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let base_name = scenario_name(&model, sample::SCENARIO);
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("the edit is taken");
    // A clone of the base whose id is the one Keep would pick first: Keep must pick another.
    let copy = format!("{}-what-if", sample::SCENARIO);
    for (op, args) in [
        (scenarios::RENAME_SCENARIO, json!({ "household": "first", "id": sample::SCENARIO, "name": "Renamed" })),
        (
            scenarios::CLONE_SCENARIO,
            json!({ "household": "first", "from": sample::SCENARIO, "id": copy, "name": "Copy" }),
        ),
    ] {
        assert!(matches!(model.command(op, args), Ok(Committed::Held(_))));
    }
    let expected = what_if_of(&model, sample::SCENARIO);
    let expected_copy = what_if_of(&model, &copy);
    assert!(expected.is_some() && expected_copy.is_some());

    model.apply(Intent::KeepWhatIf);
    assert!(!model.what_if(), "Keep went through: {:?}", model.take_toasts());
    let kept = model.scenario().unwrap_or_default().to_owned();
    assert!(kept != sample::SCENARIO && kept != copy, "a free id: {kept}");
    assert_eq!(projected(model.session(), "first", &kept), expected, "`scenario` is retargeted");
    assert_eq!(scenario_name(&model, &kept).as_deref(), Some("Renamed"), "`rename_scenario`'s `id` is retargeted");
    assert_eq!(scenario_name(&model, sample::SCENARIO), base_name, "the base keeps its name");
    assert_eq!(projected(model.session(), "first", &copy), expected_copy, "`clone_scenario`'s `from` is retargeted");
}

#[test]
fn save_in_the_open_question_saves_the_household_in_the_what_if_mode_and_the_mode_ends() {
    let (_dir, mut model) = stored().expect("a stored household open");
    pack_edit(&mut model, 0.40).expect("applied");
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.45).expect("held");
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    assert!(model.pending().is_some(), "asked about the unsaved change");
    model.apply(Intent::AnswerOpen(OpenAnswer::Save));
    assert_eq!(model.household(), Some("second"), "saved, then opened the other");
    assert!(!model.what_if());
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert_eq!(rate_of(model.session(), "first", sample::SCENARIO), Some(json!(0.40)), "the real change was saved");
}

#[test]
fn set_field_on_the_hosted_screen_goes_through_the_command_path() {
    let (_dir, mut model) = stored().expect("a stored household open");
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
        screen.wait();
        screen.set_field("rate", json!(0.33));
    }
    model.poll();
    assert!(model.unsaved(), "the edit reached the session as a command");
    assert_eq!(rate_of(model.session(), "first", sample::SCENARIO), Some(json!(0.33)));
}

#[test]
fn in_the_mode_command_holds_an_edit_exactly_when_what_if_takes_it_as_one() {
    // `command` keeps its own copy of what_if's check of a removal without `confirm`: they must agree.
    let (_dir, mut model) = stored().expect("a stored household open");
    model.apply(Intent::SetWhatIf(true));
    for op in what_if::EDITS {
        let held = matches!(model.command(op, json!({ "household": "first" })), Ok(Committed::Held(_)));
        let args = json!({
            "household": "first",
            "scenario": sample::SCENARIO,
            "edits": [{ "op": op, "args": {} }],
            "method": "deterministic",
        });
        let not_an_edit = call(model.session(), what_if::NAME, args).is_err_and(|e| e.code() == "not_an_edit");
        assert_eq!(held, !not_an_edit, "{op}");
    }
}

/// The stored household open on Overview in a window, with its projection shown.
/// A data folder, a window and the shell in it.
type Opened = (tempfile::TempDir, Fixture, Rc<RefCell<Shell>>);

fn overview_window() -> Result<Opened, Box<dyn std::error::Error>> {
    let (dir, mut model) = stored()?;
    model.apply(Intent::Show(View::Overview));
    // Few paths from the first: the run at the default size is cancelled at once.
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
    }
    let (mut window, shell) = window_of(model);
    if let Some(screen) = shell.borrow_mut().model.projection() {
        screen.wait();
    }
    window.idle(3);
    Ok((dir, window, shell))
}

#[test]
fn a_rate_typed_on_overview_is_a_journalled_command_outside_the_mode() {
    let (_dir, mut window, shell) = overview_window().expect("the stored household on Overview");
    let original = rate_of(shell.borrow().model.session(), "first", sample::SCENARIO);
    let type_rate = |window: &mut Fixture, text: &str| {
        let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the rate field") };
        window.click(&field);
        window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(3);
    };
    type_rate(&mut window, "35");
    let rate = || rate_of(shell.borrow().model.session(), "first", sample::SCENARIO);
    assert_eq!(rate(), Some(json!(0.35)), "the commit reached the session");
    assert!(shell.borrow().model.unsaved(), "the household is unsaved");
    shell.borrow_mut().model.apply(Intent::Undo);
    assert_eq!(rate(), original, "undo reverts it");
    shell.borrow_mut().model.apply(Intent::Redo);
    assert_eq!(rate(), Some(json!(0.35)), "redo makes it again");
    // The same value again changes nothing, so one undo goes back past it to the value before.
    window.idle(3);
    type_rate(&mut window, "35");
    shell.borrow_mut().model.apply(Intent::Undo);
    assert_eq!(rate(), original, "the repeated commit made no journal entry");
}

#[test]
fn a_drag_on_the_rate_commits_once_on_release() {
    let (_dir, mut window, shell) = overview_window().expect("the stored household on Overview");
    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the rate field") };
    let at = field.rect.center();
    window.drag_hold_at(at, vec2(30.0, 0.0)).idle(2);
    assert_eq!(shell.borrow().model.session().can_undo_redo(), (false, false), "nothing is committed mid-drag");
    window.release_at(at + vec2(30.0, 0.0)).idle(3);
    assert_eq!(shell.borrow().model.session().can_undo_redo(), (true, false), "the release commits it");
}

/// The flat tax rate the Overview's shown result ran with.
fn overview_rate(shell: &RefCell<Shell>) -> Option<Value> {
    shell.borrow_mut().model.projection().and_then(|s| s.output().and_then(|o| o.scenario_pack.get("rate").cloned()))
}

/// Draws frames until the Overview's run has landed with the rate `rate`, for at most [`RUN_TIMEOUT`], then a few more
/// so the field is drawn from it.
fn draw_until_run_with(window: &mut Fixture, shell: &RefCell<Shell>, rate: &Option<Value>) -> bool {
    let landed = wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        let running = shell.borrow_mut().model.projection().is_some_and(|s| s.running());
        !running && overview_rate(shell) == *rate
    });
    window.idle(3);
    landed
}

/// Whether the Overview's Flat tax rate field shows the rate `shown` and not `not`, with what it shows.
fn rate_field_shows(window: &Fixture, shown: &Option<Value>, not: &Option<Value>) -> (bool, Option<String>) {
    let whole = |rate: &Option<Value>| rate.as_ref().and_then(Value::as_f64).map(|r| (r * 100.0).round().to_string());
    let value = window.by_label("Flat tax rate").and_then(|f| window.tree().value_of(f.node).map(str::to_owned));
    let ok = match (whole(shown), whole(not), value.as_deref()) {
        (Some(shown), Some(not), Some(v)) => v.contains(&shown) && !v.contains(&not),
        _ => false,
    };
    (ok, value)
}

/// In the what-if mode, the shell's Undo and Redo take back and make again a rate typed on Overview, and the field
/// shows the rate in force after each, not the one shown before (#340, AGENTS 15).
#[test]
fn in_the_what_if_mode_undo_and_redo_leave_the_rate_field_showing_the_rate_in_force() {
    let (mut window, shell) = landed_window(View::Overview);
    shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
    let before = overview_rate(&shell);
    let typed = Some(json!(0.35));
    assert!(before.is_some() && before != typed, "the sample's rate is not the one typed: {before:?}");
    assert!(draw_until_run_with(&mut window, &shell, &before), "the what-if run lands");
    let (ok, value) = rate_field_shows(&window, &before, &typed);
    assert!(ok, "the field shows the rate in force: {value:?}");

    let Some(field) = window.by_label("Flat tax rate") else { panic!("the form has the rate field") };
    window.click(&field);
    window.key(Key::A, Modifiers::COMMAND).type_text("35").key(Key::Enter, Modifiers::NONE).idle(3);
    assert_eq!(shell.borrow().model.what_if_edits().len(), 1, "the edit is held");
    assert!(draw_until_run_with(&mut window, &shell, &typed), "the run with the typed rate lands");
    let (ok, value) = rate_field_shows(&window, &typed, &before);
    assert!(ok, "the field shows the typed rate: {value:?}");

    let Some(undo) = window.by_label("Undo") else { panic!("the top bar has Undo") };
    window.click(&undo).idle(2);
    assert!(shell.borrow().model.what_if_edits().is_empty(), "Undo takes back the held edit");
    assert!(draw_until_run_with(&mut window, &shell, &before), "the run after Undo has the rate before");
    let (ok, value) = rate_field_shows(&window, &before, &typed);
    assert!(ok, "the field shows the rate in force after Undo: {value:?}");

    let Some(redo) = window.by_label("Redo") else { panic!("the top bar has Redo") };
    window.click(&redo).idle(2);
    assert_eq!(shell.borrow().model.what_if_edits().len(), 1, "Redo makes the edit again");
    assert!(draw_until_run_with(&mut window, &shell, &typed), "the run after Redo has the typed rate");
    let (ok, value) = rate_field_shows(&window, &typed, &before);
    assert!(ok, "the field shows the rate in force after Redo: {value:?}");
}

#[test]
fn the_mode_does_not_hold_an_edit_of_another_scenario() {
    let (_dir, mut model) = stored().expect("a stored household open");
    let cloned = model.command(
        scenarios::CLONE_SCENARIO,
        json!({ "household": "first", "from": sample::SCENARIO, "id": "other", "name": "Other" }),
    );
    assert!(cloned.is_ok(), "{cloned:?}");
    model.apply(Intent::SetWhatIf(true));
    model.take_toasts();
    let other_pack = json!({ "household": "first", "scenario": "other", "pack": {} });
    for (op, args) in [
        (scenarios::SET_SCENARIO_PACK, other_pack),
        (scenarios::RENAME_SCENARIO, json!({ "household": "first", "id": "other", "name": "Renamed" })),
        (scenarios::CLONE_SCENARIO, json!({ "household": "first", "from": "other", "id": "third", "name": "Third" })),
        (scenarios::DELETE_SCENARIO, json!({ "household": "first", "id": "other", "confirm": true })),
    ] {
        assert!(model.command(op, args).is_err(), "{op} of another scenario is refused");
        let errors = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).count();
        assert_eq!(errors, 1, "{op}: the refusal is said");
    }
    assert!(model.what_if() && model.what_if_edits().is_empty(), "the mode stays on, holding none of them");
    // The base scenario and the household are still held.
    assert!(matches!(pack_edit(&mut model, 0.45), Ok(Committed::Held(1))));
}

#[test]
fn the_what_if_switch_with_no_scenario_says_why_it_does_nothing() {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir().expect("a data folder");
    let mut household = sample::household().expect("the sample");
    household.id = "empty".to_owned();
    household.scenarios.clear();
    Store::new(dir.path()).save(&household, None).expect("a household with no scenario is stored");
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    model.apply(Intent::Open(Source::Stored("empty".to_owned())));
    assert_eq!(model.scenario(), None);
    model.take_toasts();
    model.apply(Intent::SetWhatIf(true));
    assert!(!model.what_if());
    let errors: Vec<String> =
        model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text).collect();
    assert!(errors.iter().any(|t| t.contains("Add a scenario")), "{errors:?}");
}

// Edit warnings on every path an edit takes to the household (C8, #263).

/// The code an edit warns with when the pack's figures could not be used, so its checks did not run.
const SKIPPED: &str = "pack_check_skipped_figures";

/// Breaks the data folder's figures, where `figures` is to be a folder, so that each edit from now on is applied with a
/// warning that the pack's checks did not run.
fn break_figures(dir: &tempfile::TempDir) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::write(dir.path().join("figures"), "not a folder")?;
    Ok(())
}

/// How an announcement says that warning: by its sentence, the warning's own message, for a warning is announced
/// without its code (#306).
const SKIPPED_SAID: &str = "Warning: The pack's figures could not be used";

fn warned(said: &[String]) -> usize {
    said.iter().filter(|s| s.starts_with(SKIPPED_SAID)).count()
}

/// Renames the base scenario through the path every other screen's edits take, and gives what it would announce.
fn renamed_elsewhere(model: &mut ShellModel, name: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let household = model.household().unwrap_or_default().to_owned();
    let args = json!({ "household": household, "id": sample::SCENARIO, "name": name });
    let outcome = commit(model, None, scenarios::RENAME_SCENARIO, args, "Renamed.")?;
    assert!(outcome.warnings.iter().any(|w| w.code == SKIPPED), "the rename warns the same: {:?}", outcome.warnings);
    Ok(outcome.announcements())
}

#[test]
fn a_projection_form_edits_warning_is_announced_once_and_not_again_by_an_edit_elsewhere()
-> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut model) = stored()?;
    if let Some(screen) = model.projection() {
        screen.wait();
    }
    model.poll();
    model.take_announcements();
    break_figures(&dir)?;
    if let Some(screen) = model.projection() {
        screen.set_field("rate", json!(0.33));
    }
    model.poll();
    assert!(model.unsaved(), "the form's edit was applied");
    let said = model.take_announcements();
    assert_eq!(warned(&said), 1, "the form's edit announces its warning: {said:?}");

    let said = renamed_elsewhere(&mut model, "Renamed")?;
    assert!(!said.is_empty(), "the rename is announced");
    assert_eq!(warned(&said), 0, "but not the warning the form's edit said already: {said:?}");
    Ok(())
}

#[test]
fn after_keep_the_next_edit_compares_its_warnings_with_the_kept_edits() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut model) = stored()?;
    model.apply(Intent::SetWhatIf(true));
    assert!(matches!(pack_edit(&mut model, 0.45)?, Committed::Held(1)), "the edit is held");
    break_figures(&dir)?;
    model.take_announcements();
    model.apply(Intent::KeepWhatIf);
    assert!(!model.what_if(), "Keep ends the mode");
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("Kept")), "Keep is announced: {said:?}");
    assert_eq!(warned(&said), 1, "with the kept edits' warning, once: {said:?}");

    let said = renamed_elsewhere(&mut model, "Renamed")?;
    assert_eq!(warned(&said), 0, "the next edit does not say the kept edits' warning again: {said:?}");
    Ok(())
}

#[test]
fn a_fold_opened_on_one_results_screen_is_open_on_the_next_and_closed_ones_stay_closed() {
    // One remembered state for each section, not for each screen (#344): the figures opened on Overview are open on
    // Cash flow, which shows the same section.
    let (mut window, shell) = landed_window(View::Overview);
    assert_eq!(expanded(&window, "Figures used"), Some(false), "the figures start closed");
    open_fold(&mut window, "Figures used");
    shell.borrow_mut().model.apply(Intent::Show(View::CashFlow));
    window.idle(2);
    if let Some(run) = shell.borrow_mut().model.cash_flow() {
        run.wait();
    }
    window.idle(6);
    assert_eq!(expanded(&window, "Figures used"), Some(true), "and stay open on Cash flow");
    assert!(labels(&window).iter().any(|l| l.starts_with("Tax year ")), "with the sources shown");
    shell.borrow_mut().model.apply(Intent::Show(View::Overview));
    window.idle(6);
    assert_eq!(expanded(&window, "Assumptions used"), Some(false), "a section not opened stays closed");
}

// The selected rail row's tone (#375, craft-libs CL-16).

/// A seed for the window's accent: a purple, as the app's.
const SEED: Rgba = Rgba::rgb(0x74, 0x09, 0xB1);

/// `top` laid over `under` as the renderer blends them: egui's colours are premultiplied, in gamma space.
fn blend(top: Color32, under: Color32) -> Color32 {
    let keep = 1.0 - f32::from(top.a()) / 255.0;
    let channel = |t: u8, u: u8| (f32::from(t) + f32::from(u) * keep).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(
        channel(top.r(), under.r()),
        channel(top.g(), under.g()),
        channel(top.b(), under.b()),
        channel(top.a(), under.a()),
    )
}

fn rgba(colour: Color32) -> Rgba {
    Rgba::rgb(colour.r(), colour.g(), colour.b())
}

/// What a rail row stands on as painted: every fill painted in the row's rect, in paint order, over the rail's surface;
/// and where in the paint order the last of them is.
fn plate_of(shapes: &[Shape], row: Rect, rail: Rgba) -> (Rgba, Option<usize>) {
    let [r, g, b, _] = rail.0;
    let mut plate = Color32::from_rgb(r, g, b);
    let mut last = None;
    for (at, shape) in shapes.iter().enumerate() {
        if let Shape::Rect(rect) = shape
            && rect.fill.a() > 0
            && rect.rect.expand(0.5).contains_rect(row)
            && row.expand(1.0).contains_rect(rect.rect)
        {
            plate = blend(rect.fill, plate);
            last = Some(at);
        }
    }
    (rgba(plate), last)
}

/// The corners of every fill [`plate_of`] counts in `row`, in paint order.
fn corners_of(shapes: &[Shape], row: Rect) -> Vec<CornerRadius> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect)
                if rect.fill.a() > 0
                    && rect.rect.expand(0.5).contains_rect(row)
                    && row.expand(1.0).contains_rect(rect.rect) =>
            {
                Some(rect.corner_radius)
            }
            _ => None,
        })
        .collect()
}

/// What the rail paints under its rows.
struct RailPlates {
    /// The open row's plate, and where in the paint order its last fill is.
    open: (Rgba, Option<usize>),
    /// A closed row's plate.
    closed: Rgba,
    /// Where in the paint order the open row's label is.
    label: Option<usize>,
    /// The open row's rect, and the corners of each fill painted in it.
    row: Rect,
    corners: Vec<CornerRadius>,
    tokens: UiTokens,
}

/// The rail in `mode` and the `density` size set with Income open and the window's accent from [`SEED`], given to the
/// rail too when `seeded`.
fn rail_plates(mode: Mode, density: Size, seeded: bool) -> Option<RailPlates> {
    let mut model = with_sample();
    model.apply(Intent::Show(View::Income));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window
        .overrides(key_overrides())
        .window(vec2(1280.0, 720.0))
        .root(RootEnv::new().mode(mode).density(density).accent(Some(SEED)));
    if seeded {
        window.root_value(AccentSeed(Some(SEED)));
    }
    window.idle(4);
    let tree = window.tree();
    let bounds = |name: &str| {
        let nodes = rail_nodes(&window);
        nodes.iter().find(|(n, _)| n == name).and_then(|(_, key)| tree.bounds_of(*key))
    };
    let (open, closed) = (bounds(Destination::Income.title())?, bounds(Destination::Accounts.title())?);
    let tokens = (*Env::of_root(window.ctx()).tokens).clone();
    let rail = tokens.color.surface.chrome;
    let shapes = window.frame_shapes();
    let label = shapes.iter().rposition(|shape| match shape {
        Shape::Text(text) => {
            open.contains(text.visual_bounding_rect().center()) && text.galley.text().contains("Income")
        }
        _ => false,
    });
    Some(RailPlates {
        open: plate_of(&shapes, open, rail),
        closed: plate_of(&shapes, closed, rail).0,
        label,
        row: open,
        corners: corners_of(&shapes, open),
        tokens,
    })
}

#[test]
fn the_open_rail_row_stands_on_a_tone_of_the_accent_under_its_label_in_light_and_dark() {
    let hue = |colour: Rgba| colour.to_oklch().h;
    for mode in [Mode::Light, Mode::Dark] {
        let Some(RailPlates { open: (plate, plate_at), closed, label: label_at, tokens, .. }) =
            rail_plates(mode, Size::Compact, true)
        else {
            panic!("{mode:?}: the rail shows Income and Accounts");
        };
        let Some(RailPlates { open: (grey, _), .. }) = rail_plates(mode, Size::Compact, false) else {
            panic!("{mode:?}: the rail without a seed")
        };
        let colour = &tokens.color;
        // The open row stands apart from a closed one, and from craft-ui's grey band alone, by the accent's hue.
        assert_ne!(plate, closed, "{mode:?}: the open row has a plate");
        assert!(
            plate.to_oklch().c > grey.to_oklch().c,
            "{mode:?}: the plate {} is more coloured than the grey band {}",
            plate.to_hex(),
            grey.to_hex()
        );
        let apart = (hue(plate) - hue(SEED)).rem_euclid(360.0);
        assert!(apart.min(360.0 - apart) < 20.0, "{mode:?}: the plate {} has the seed's hue", plate.to_hex());
        // Painted behind the row: its label is painted after it, and reads on it; its focus ring shows on it.
        assert!(
            plate_at.zip(label_at).is_some_and(|(plate, label)| plate < label),
            "{mode:?}: the label is over the plate"
        );
        let text = contrast_ratio(colour.text.normal, plate);
        assert!(text >= 4.5, "{mode:?}: the label is {text:.2}:1 on the plate {}", plate.to_hex());
        let ring = contrast_ratio(colour.line.focus, plate);
        assert!(ring >= 3.0, "{mode:?}: the focus ring is {ring:.2}:1 on the plate {}", plate.to_hex());
    }
}

/// A control's role, name and bounds.
type Control = (AccessRole, String, Rect);

/// The top bar's bounds, and each control in it.
fn top_bar_controls(fixture: &Fixture) -> Option<(Rect, Vec<Control>)> {
    let tree = fixture.tree();
    let bar = tree.keys().into_iter().find(|k| tree.name_of(*k) == Some(Region::TopBar.title()))?;
    let controls = [AccessRole::Button, AccessRole::ComboBox, AccessRole::CheckBox, AccessRole::Switch];
    let mut found = Vec::new();
    let mut pending = tree.children_of(bar);
    while let Some(key) = pending.pop() {
        if let (Some(Role::Node(role)), Some(rect)) = (tree.role_of(key), tree.bounds_of(key))
            && controls.contains(&role)
        {
            found.push((role, tree.name_of(key).unwrap_or_default().to_owned(), rect));
        }
        pending.extend(tree.children_of(key));
    }
    Some((tree.bounds_of(bar)?, found))
}

#[test]
fn the_top_bar_is_as_tall_as_its_controls_and_grows_only_for_the_what_if_banner() {
    let (mut window, shell) = window(View::Income);
    let (bar, controls) = top_bar_controls(&window).expect("the top bar and its controls are in the tree");
    assert!(controls.len() >= 5, "the selector, What-if, Save, Undo, Redo and the warnings button: {controls:?}");
    let band = controls.iter().map(|(_, _, rect)| *rect).reduce(Rect::union).expect("some control");
    // The bar pads its controls by the same room on every edge, so its room past the last control at the end edge is
    // that padding: the bar is the controls' height and that padding above and below, and nothing more.
    let pad = bar.right() - band.right();
    assert!(pad >= 0.0, "the controls are inside the bar: {bar:?} {band:?}");
    assert!(
        bar.right() - band.right() <= band.left() - bar.left(),
        "the controls sit at the end edge: {bar:?} {band:?}"
    );
    assert!(
        bar.height() <= band.height() + 2.0 * pad + 0.5,
        "nothing but the controls sets its height: {bar:?} {band:?}"
    );
    shell.borrow_mut().model.apply(Intent::SetWhatIf(true));
    window.idle(3);
    let (on, _) = top_bar_controls(&window).expect("the top bar in what-if mode");
    assert!(on.height() > bar.height(), "the what-if banner shows in the bar: {on:?} {bar:?}");
}

#[test]
fn each_screen_is_named_by_a_level_one_heading_that_heads_its_content() {
    let views = Destination::ALL.into_iter().flat_map(|d| d.views().iter().copied());
    for view in views {
        let (window, _shell) = window(view);
        named_by_its_heading(&window, view);
    }
    // Start, with nothing open, is named too.
    set_lang(craft::i18n::Lang::EN);
    let (window, _shell) = window_of(ShellModel::new(Session::without_store));
    assert!(heads_the_content(&window, View::Start), "Start: the content region starts with its heading");
}

/// Checks that `view` in `window` is named by one level-1 heading, that every heading after it sits below it, and that
/// the heading heads the content region.
pub fn named_by_its_heading(window: &Fixture, view: View) {
    let headings = crate::outline::headings_in_order(window);
    let titled: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, (name, level))| name == view.heading() && *level == Some(1))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(titled.len(), 1, "{view:?}: one level-1 heading names it: {headings:?}");
    // Every heading after it sits below it. (Whether a folded section skips a level is #356.)
    let after = titled.first().and_then(|at| headings.get(*at..)).unwrap_or_default();
    assert!(after.iter().skip(1).all(|(_, level)| level.is_some_and(|l| l > 1)), "{view:?}: {headings:?}");
    assert!(heads_the_content(window, view), "{view:?}: the content region starts with its heading");
}

/// Whether the content region, the group named by `view`'s title, has as its first child the level-1 heading named so.
fn heads_the_content(window: &Fixture, view: View) -> bool {
    let tree = window.tree();
    let named = |key| tree.name_of(key) == Some(view.heading());
    let content = tree.with_role(Role::GROUP).into_iter().find(|key| named(*key));
    let first = content.and_then(|key| tree.seen_children_of(key).into_iter().next());
    first.is_some_and(|key| {
        named(key) && tree.role_of(key) == Some(Role::Node(AccessRole::Heading)) && tree.level_of(key) == Some(0)
    })
}

#[test]
fn the_open_rail_row_has_small_corners_that_its_tone_and_band_share_in_both_size_sets() {
    // FigCraft's selected row is a rounded rectangle, not a pill (#386); the tone and craft-ui's band lie one on the
    // other, so a corner of one that the other doesn't fill would show as a rim.
    for density in [Size::Compact, Size::Comfortable] {
        for mode in [Mode::Light, Mode::Dark] {
            let Some(RailPlates { row, corners, .. }) = rail_plates(mode, density, true) else {
                panic!("{density:?} {mode:?}: the rail shows Income and Accounts");
            };
            let [tone, band @ ..] = corners.as_slice() else {
                panic!("{density:?} {mode:?}: the open row has a plate")
            };
            assert!(!band.is_empty(), "{density:?} {mode:?}: craft-ui's band lies over the tone");
            assert!(
                band.iter().all(|band| band == tone),
                "{density:?} {mode:?}: the band {band:?} has the tone's corners {tone:?}"
            );
            let pill = row.height() / 2.0;
            let round = f32::from(tone.nw.max(tone.ne).max(tone.sw).max(tone.se));
            assert!(
                round > 0.0 && round < pill,
                "{density:?} {mode:?}: corners of {round} are rounded but well short of a pill's {pill}"
            );
        }
    }
}

// The rail's rows at 13 pt in rows about 32 px high, as FigCraft has them (#397, craft-libs CL-24).

/// Each rail row as painted in `mode` and the `density` size set, with Income open and the window's accent from
/// [`SEED`]: its name, its rect, and the text painted in it; with what the window painted, and its tokens.
type PaintedRow = (String, Rect, Vec<craft::egui::epaint::TextShape>);
fn painted_rail(mode: Mode, density: Size) -> (Vec<PaintedRow>, Vec<Shape>, UiTokens) {
    let mut model = with_sample();
    model.apply(Intent::Show(View::Income));
    let root = RootEnv::new().mode(mode).density(density).accent(Some(SEED));
    let (rows, shapes, tokens) = seen_rail(model, root, vec2(1280.0, 720.0));
    (rows.into_iter().map(|row| (row.name, row.rect, row.texts)).collect(), shapes, tokens)
}

/// A rail row as painted and as AccessKit reports it.
struct SeenRow {
    name: String,
    rect: Rect,
    /// The text painted in the row.
    texts: Vec<craft::egui::epaint::TextShape>,
    disabled: bool,
}

/// The rail's rows showing `model` under `root` in a window of `size`, with the window's accent from [`SEED`]; with
/// what the window painted, and its tokens.
fn seen_rail(model: ShellModel, root: RootEnv, size: craft::egui::Vec2) -> (Vec<SeenRow>, Vec<Shape>, UiTokens) {
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(size).root(root);
    window.root_value(AccentSeed(Some(SEED)));
    window.idle(4);
    let shapes = window.frame_shapes();
    let tree = window.tree();
    let rows = rail_nodes(&window)
        .into_iter()
        .filter(|(_, key)| tree.role_of(*key) == Some(Role::BUTTON))
        .filter_map(|(name, key)| {
            let rect = tree.bounds_of(key)?;
            let texts = shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text(text) if rect.contains(text.visual_bounding_rect().center()) => Some(text.clone()),
                    _ => None,
                })
                .collect();
            Some(SeenRow { name, rect, texts, disabled: tree.is_disabled_key(key) })
        })
        .collect();
    (rows, shapes, (*Env::of_root(window.ctx()).tokens).clone())
}

#[test]
fn rail_rows_name_their_screens_at_the_title_size_in_regular_weight_in_32_px_rows() {
    for density in [Size::Compact, Size::Comfortable] {
        for mode in [Mode::Light, Mode::Dark] {
            let (rows, shapes, tokens) = painted_rail(mode, density);
            let at = format!("{density:?} {mode:?}");
            let names: Vec<_> = rows.iter().map(|(name, ..)| name.as_str()).collect();
            for wanted in [tr("Households"), Destination::Income.title(), Destination::Preferences.title()] {
                assert!(names.contains(&wanted), "{at}: the rail shows {wanted}: {names:?}");
            }
            let type_size = &tokens.typography;
            for (name, rect, texts) in &rows {
                // A row stands 32 px high in the compact set (`size.bar.tab_large`), not the side menu's padded 40 px.
                assert!(
                    (rect.height() - tokens.size.bar.tab_large).abs() < 0.5,
                    "{at}: {name} is {} high, a large bar tab is {}",
                    rect.height(),
                    tokens.size.bar.tab_large
                );
                let Some(label) = texts.iter().find(|text| text.galley.text() == name.as_str()) else {
                    panic!("{at}: {name} is painted in its row: {texts:?}");
                };
                let font = label.galley.job.sections.first().map(|section| section.format.font_id.clone());
                let Some(font) = font else { panic!("{at}: {name} has a font") };
                // The title's size, a step above body text, in the regular face rather than the title's semibold.
                assert_eq!(font.size, type_size.title.size, "{at}: {name} is set at the title's size");
                assert!(font.size > type_size.body.size, "{at}: {name} is larger than body text");
                assert!(
                    font.size < type_size.body_large.size,
                    "{at}: {name} is smaller than the side menu's large body"
                );
                assert_eq!(font.family, craft::egui::FontFamily::Proportional, "{at}: {name} is in the regular face");
                // The name, and the chord after it, fit inside the row's padding: the rail is wide enough for them.
                let inner = rect.shrink2(vec2(tokens.space.pad.roomy, 0.0)).expand(0.5);
                for text in texts {
                    let painted = text.visual_bounding_rect();
                    assert!(
                        inner.min.x <= painted.min.x && painted.max.x <= inner.max.x,
                        "{at}: {:?} fits in {name}'s row",
                        text.galley.text()
                    );
                }
            }
            let preferences = rows.iter().find(|(name, ..)| name == Destination::Preferences.title());
            assert!(
                preferences.is_some_and(|(_, _, texts)| texts.len() >= 2),
                "{at}: Preferences shows its chord after its name"
            );
            // The open row's name reads on its plate: the tone of the accent under the band.
            let open = rows.iter().find(|(name, ..)| name == Destination::Income.title());
            let Some((_, rect, texts)) = open else { panic!("{at}: Income's row") };
            let (plate, _) = plate_of(&shapes, *rect, tokens.color.surface.chrome);
            let ink = texts
                .iter()
                .find(|text| text.galley.text() == Destination::Income.title())
                .and_then(|text| text.galley.job.sections.first().map(|section| rgba(section.format.color)));
            let Some(ink) = ink else { panic!("{at}: Income's name has a colour") };
            let ratio = contrast_ratio(ink, plate);
            assert!(ratio >= 4.5, "{at}: Income's name is {ratio:.2}:1 on its plate {}", plate.to_hex());
        }
    }
}

#[test]
fn the_rail_widens_for_names_and_a_chord_the_side_menu_width_cannot_hold() {
    // At the largest text size the names and Preferences' chord need more than the side menu's least width: the rail
    // widens to hold each whole, with the chord after Preferences.
    let mut root = RootEnv::new().density(Size::Compact).accent(Some(SEED));
    root.text_size = craft::theme::TextSize::Large;
    let mut model = with_sample();
    model.apply(Intent::Show(View::Income));
    let (rows, _, tokens) = seen_rail(model, root, vec2(1280.0, 720.0));
    let least = craft::ui::contract::LeastWidth::SideMenu.points(&tokens);
    assert!(rows.iter().any(|row| row.rect.width() > least), "the rail is wider than the side menu's least width");
    for row in &rows {
        let inner = row.rect.shrink2(vec2(tokens.space.pad.roomy, 0.0)).expand(0.5);
        assert!(
            row.texts.iter().any(|text| text.galley.text() == row.name && !text.galley.elided),
            "{}: its whole name is painted, not cut: {:?}",
            row.name,
            row.texts.iter().map(|text| text.galley.text().to_owned()).collect::<Vec<_>>()
        );
        for text in &row.texts {
            let painted = text.visual_bounding_rect();
            assert!(
                inner.min.x <= painted.min.x && painted.max.x <= inner.max.x,
                "{:?} fits in {}'s row",
                text.galley.text(),
                row.name
            );
        }
    }
    let preferences = rows.iter().find(|row| row.name == Destination::Preferences.title());
    assert!(preferences.is_some_and(|row| row.texts.len() >= 2), "Preferences keeps its chord");
}

#[test]
fn without_a_household_the_rail_dims_the_destinations_it_disables_but_not_households() {
    set_lang(craft::i18n::Lang::EN);
    for mode in [Mode::Light, Mode::Dark] {
        let model = ShellModel::new(Session::without_store);
        let (rows, _, tokens) = seen_rail(model, RootEnv::new().mode(mode).accent(Some(SEED)), vec2(1280.0, 720.0));
        let rail = tokens.color.surface.chrome;
        let [r, g, b, _] = rail.0;
        // How far a row's name stands out from the rail, as painted over it.
        let reads = |name: &str| {
            let row = rows.iter().find(|row| row.name == name)?;
            let text = row.texts.iter().find(|text| text.galley.text() == name)?;
            let colour = text.galley.job.sections.first()?.format.color;
            Some((contrast_ratio(rgba(blend(colour, Color32::from_rgb(r, g, b))), rail), row.disabled))
        };
        let households = reads(tr("Households"));
        let income = reads(Destination::Income.title());
        assert_eq!(households.map(|(_, disabled)| disabled), Some(false), "{mode:?}: Households works");
        assert_eq!(income.map(|(_, disabled)| disabled), Some(true), "{mode:?}: Income is disabled");
        assert!(
            households.zip(income).is_some_and(|((on, _), (off, _))| off < on),
            "{mode:?}: Income's name {income:?} is fainter than Households' {households:?}"
        );
    }
}

// One surface for the rail and the content, with filled buttons on it (#387).

/// The colour painted at `point`: every rectangle filled over it, in paint order.
fn paint_at(shapes: &[Shape], point: craft::egui::Pos2) -> Rgba {
    let plate = shapes.iter().fold(Color32::TRANSPARENT, |plate, shape| match shape {
        Shape::Rect(rect) if rect.fill.a() > 0 && rect.rect.contains(point) => blend(rect.fill, plate),
        _ => plate,
    });
    rgba(plate)
}

/// The bounds of the largest node named `name` with `role`.
fn largest(fixture: &Fixture, name: &str, role: AccessRole) -> Option<Rect> {
    let tree = fixture.tree();
    tree.keys()
        .into_iter()
        .filter(|k| tree.name_of(*k) == Some(name) && tree.role_of(*k) == Some(Role::Node(role)))
        .filter_map(|k| tree.bounds_of(k))
        .max_by(|a, b| a.area().total_cmp(&b.area()))
}

#[test]
fn the_rail_and_the_content_share_one_surface_and_content_buttons_are_small_cornered_tiles_in_light_and_flat_in_dark() {
    for (mode, density) in [(Mode::Light, Size::Compact), (Mode::Light, Size::Comfortable), (Mode::Dark, Size::Compact)]
    {
        let mut model = with_sample();
        model.apply(Intent::Show(View::Start));
        let shell = Rc::new(RefCell::new(Shell::new(model)));
        let shown = shell.clone();
        let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
        window
            .overrides(key_overrides())
            .window(vec2(1280.0, 720.0))
            .root(RootEnv::new().mode(mode).density(density))
            .idle(4);
        let inset = vec2(4.0, 4.0);
        let rail = largest(&window, Region::Rail.title(), AccessRole::Group).map(|r| r.min + inset);
        let content = largest(&window, View::Start.title(), AccessRole::Group).map(|r| r.min + inset);
        let button = largest(&window, "Go", AccessRole::Button)
            .filter(|b| Rect::from_min_size(craft::egui::Pos2::ZERO, vec2(1280.0, 720.0)).contains_rect(*b));
        let (Some(rail), Some(content), Some(button)) = (rail, content, button) else {
            panic!("{mode:?}: the window shows the rail, the content and its Go button, in sight");
        };
        let shapes = window.frame_shapes();
        let (rail, content) = (paint_at(&shapes, rail), paint_at(&shapes, content));
        // Everything painted at the button's middle, in paint order: its fill shows over the surface, not under it.
        let bounds = button;
        let button = paint_at(&shapes, bounds.center());
        assert_eq!(
            rail,
            content,
            "{mode:?}: the rail {} and the content {} are one surface",
            rail.to_hex(),
            content.to_hex()
        );
        if mode == Mode::Dark {
            // Flat in dark (the lead, #387): the focus ring lies on the surface, where it reads, not on a grey tile.
            assert_eq!(button, content, "{mode:?}: the button {} is flat on the surface", button.to_hex());
            let focus = Env::of_root(window.ctx()).tokens.color.line.focus;
            let ring = contrast_ratio(focus, content);
            assert!(ring >= 3.0, "{mode:?}: the focus ring is {ring:.2}:1 on the surface {}", content.to_hex());
            continue;
        }
        // A rounded rectangle, as the rail's rows are, not a pill (#346, #386): the fill in the button's rect.
        let round = shapes.iter().find_map(|shape| match shape {
            Shape::Rect(rect)
                if rect.fill.a() > 0
                    && rect.rect.expand(0.5).contains_rect(bounds)
                    && bounds.expand(1.0).contains_rect(rect.rect) =>
            {
                let c = rect.corner_radius;
                Some(f32::from(c.nw.max(c.ne).max(c.sw).max(c.se)))
            }
            _ => None,
        });
        assert!(
            round.is_some_and(|round| round > 0.0 && round < bounds.height() / 2.0),
            "{mode:?} {density:?}: the button's corners {round:?} are well short of a pill's"
        );
        let apart = contrast_ratio(button, content);
        assert!(
            apart > 1.05,
            "{mode:?}: the button {} stands apart from the surface {} ({apart:.2}:1)",
            button.to_hex(),
            content.to_hex()
        );
    }
}

#[test]
fn closing_the_window_with_nothing_unsaved_does_not_ask() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    assert!(model.ask_close(), "no household open and nothing unsaved: the window closes at once");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert!(model.ask_close(), "an open household with no change closes at once too");
    assert!(model.closing().is_none() && !model.take_close_cleared());
}

#[test]
fn closing_the_window_with_unsaved_changes_asks_and_each_answer_decides() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");

    assert!(!model.ask_close(), "the window waits for an answer");
    assert!(model.closing().is_some_and(|names| !names.is_empty()), "the question names the household");
    assert!(!model.take_close_cleared(), "and does not close meanwhile");

    model.apply(Intent::AnswerClose(OpenAnswer::Cancel));
    assert_eq!((model.closing().is_none(), model.unsaved()), (true, true), "Cancel keeps the window and the changes");
    assert!(!model.take_close_cleared());

    assert!(!model.ask_close(), "closing again asks again");
    model.apply(Intent::AnswerClose(OpenAnswer::DontSave));
    assert!(model.take_close_cleared(), "Don't Save lets it close");
    assert!(!model.take_close_cleared(), "once");
    let kept = Store::new(dir.path()).load("first").expect("the household reads").household;
    assert_ne!(kept.scenarios[0].name, "Changed", "and wrote nothing");

    assert!(!model.ask_close());
    model.apply(Intent::AnswerClose(OpenAnswer::Save));
    assert!(model.take_close_cleared(), "Save lets it close once everything is written");
    assert!(!model.unsaved(), "the change is on disk");
}

#[test]
fn closing_the_window_names_every_household_with_unsaved_changes_including_one_renamed_on_start() {
    use retirecraft_ui::shell::model::{Manage, ManageAnswer};
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    model.apply(Intent::Manage(Manage::Rename, "second".to_owned()));
    model.apply(Intent::AnswerManage(ManageAnswer::Rename("Renamed on Start".to_owned())));

    assert!(!model.ask_close());
    let names = model.closing().unwrap_or_default().to_owned();
    assert!(names.contains("Renamed on Start"), "the household renamed while not open is named: {names}");
    assert!(names.contains(model.household_name().unwrap_or("?")), "and so is the open one: {names}");

    model.apply(Intent::AnswerClose(OpenAnswer::Save));
    assert!(model.take_close_cleared());
    let second = Store::new(dir.path()).load("second").expect("the household reads").household;
    assert_eq!(second.name, "Renamed on Start", "Save wrote the household that was not open");
}

#[test]
fn a_save_at_close_that_fails_keeps_the_window_open_and_asks_again() {
    let (dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    // Another program writes the file, so this session's save is refused.
    let store = Store::new(dir.path());
    let mut elsewhere = sample::household().expect("the sample");
    elsewhere.id = "first".to_owned();
    elsewhere.name = "Changed in another program".to_owned();
    let hash = store.load("first").expect("reads").hash;
    store.save(&elsewhere, Some(&hash)).expect("written");
    model.take_toasts();
    assert!(!model.ask_close());
    model.apply(Intent::AnswerClose(OpenAnswer::Save));
    assert!(!model.take_close_cleared(), "a failed save keeps the window open");
    assert!(model.closing().is_none());
    assert!(model.take_toasts().iter().any(|t| t.kind == ToastKind::Error), "and the error is shown");
    assert!(model.unsaved());
    assert!(!model.ask_close(), "closing again asks again");
    model.apply(Intent::AnswerClose(OpenAnswer::DontSave));
    assert!(model.take_close_cleared());
}

#[test]
fn closing_and_opening_say_what_they_drop_that_save_does_not_write() {
    let (_dir, mut model) = two_households().expect("two households in a data folder");
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    assert!(model.dropped().is_empty());

    // Only what-if edits: nothing is unsaved, yet closing asks, and says so.
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.5).expect("the edit is taken");
    assert!(!model.unsaved(), "the what-if mode's edits are not in the session");
    assert!(!model.ask_close(), "the window asks");
    assert_eq!(model.dropped(), vec![tr("What-if edits are not saved.").to_owned()]);
    model.apply(Intent::AnswerClose(OpenAnswer::Cancel));
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    assert!(model.pending().is_some(), "opening another household asks too, and drops the same work");
    model.apply(Intent::AnswerOpen(OpenAnswer::Cancel));
    model.apply(Intent::DiscardWhatIf);

    // Only typing that was not confirmed.
    model.set_typed(true);
    assert!(!model.unsaved());
    assert!(!model.ask_close(), "the window asks");
    assert_eq!(model.dropped(), vec![tr("What was typed and not yet confirmed is not saved.").to_owned()]);
    model.apply(Intent::AnswerClose(OpenAnswer::Save));
    assert!(model.take_close_cleared(), "Save writes the real changes, of which there are none, and lets it close");
    model.apply(Intent::Open(Source::Stored("second".to_owned())));
    assert!(model.pending().is_some(), "opening another household asks too");
    model.apply(Intent::AnswerOpen(OpenAnswer::Cancel));

    model.set_typed(false);
    assert!(model.ask_close(), "with nothing typed or held it closes at once");
}

/// Whether a node of the window's tree is named `name`.
fn named(window: &Fixture, name: &str) -> bool {
    window.tree().update().nodes.iter().any(|(_, node)| node.label() == Some(name))
}

/// Whether a node of the window's tree has `text` in its name: a question's message, whose lines may share a node.
fn mentions(window: &Fixture, text: &str) -> bool {
    window.tree().update().nodes.iter().any(|(_, node)| node.label().is_some_and(|label| label.contains(text)))
}

/// Whether the question offers to save: its Save and Don't Save, which Windows words as Yes and No.
fn offers_save(window: &Fixture) -> bool {
    (named(window, "Save") && named(window, "Don't Save")) || (named(window, "Yes") && named(window, "No"))
}

type Held = (tempfile::TempDir, Fixture, Rc<RefCell<Shell>>);

/// A household of a data folder with a what-if edit held, in a window, and a real change unsaved when `unsaved`.
fn held(unsaved: bool) -> Result<Held, Box<dyn std::error::Error>> {
    let (dir, mut model) = two_households()?;
    model.apply(Intent::Open(Source::Stored("first".to_owned())));
    rename(&mut model, "Changed");
    if !unsaved {
        model.apply(Intent::Save);
    }
    model.apply(Intent::SetWhatIf(true));
    pack_edit(&mut model, 0.5)?;
    let (window, shell) = window_of(model);
    Ok((dir, window, shell))
}

#[test]
fn the_close_question_offers_save_only_when_something_is_unsaved() -> Result<(), Box<dyn std::error::Error>> {
    let (_dir, mut window, shell) = held(true)?;
    // A real unsaved change as well: Save, Don't Save and Cancel, and the line.
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    assert!(!mentions(&window, "Closing the window drops work that is not saved:"));
    assert!(offers_save(&window) && named(&window, "Cancel"));
    assert!(mentions(&window, "What-if edits are not saved."), "the line is there as well");
    shell.borrow_mut().model.apply(Intent::AnswerClose(OpenAnswer::Cancel));

    // Only the what-if edit is held: nothing to save.
    let (_dir, mut window, shell) = held(false)?;
    assert!(!shell.borrow().model.unsaved());
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    assert!(mentions(&window, "Closing the window drops work that is not saved:"), "it says what is dropped");
    assert!(mentions(&window, "What-if edits are not saved."));
    assert!(named(&window, "Close") && named(&window, "Cancel"), "Close and Cancel");
    assert!(!offers_save(&window), "there is nothing to save");
    shell.borrow_mut().model.apply(Intent::AnswerClose(OpenAnswer::DontSave));
    assert!(shell.borrow_mut().model.take_close_cleared(), "Close goes on");
    Ok(())
}

#[test]
fn the_open_question_offers_open_only_when_nothing_is_unsaved() -> Result<(), Box<dyn std::error::Error>> {
    let (_dir, mut window, shell) = held(true)?;
    shell.borrow_mut().model.apply(Intent::Open(Source::Stored("second".to_owned())));
    window.idle(4);
    assert!(offers_save(&window), "unsaved as well: the three answers");
    assert!(mentions(&window, "What-if edits are not saved."));
    shell.borrow_mut().model.apply(Intent::AnswerOpen(OpenAnswer::Cancel));

    let (_dir, mut window, shell) = held(false)?;
    shell.borrow_mut().model.apply(Intent::Open(Source::Stored("second".to_owned())));
    window.idle(4);
    assert!(mentions(&window, "Opening another household drops work that is not saved:"));
    assert!(mentions(&window, "What-if edits are not saved."));
    assert!(named(&window, "Open") && named(&window, "Cancel") && !offers_save(&window));
    shell.borrow_mut().model.apply(Intent::AnswerOpen(OpenAnswer::DontSave));
    assert_eq!(shell.borrow().model.household(), Some("second"), "Open goes on");
    Ok(())
}

#[test]
fn a_form_for_a_new_household_and_the_plans_and_withdrawals_forms_count_once_typed_in() {
    use retirecraft_ui::screens::scenarios::{ScenariosIntent, ScenariosModel};
    use retirecraft_ui::screens::withdrawals::{WithdrawalsIntent, WithdrawalsModel};
    use retirecraft_ui::shell::model::create::{CreateForm, CreateIntent};
    let mut model = with_sample();

    let mut plans = ScenariosModel::default();
    plans.refresh(&model);
    plans.apply(&mut model, ScenariosIntent::OpenClone(sample::SCENARIO.to_owned()));
    assert!(!plans.typed_at(&model), "a form opened with nothing typed counts for nothing");
    plans.apply(&mut model, ScenariosIntent::EditClone("A copy".to_owned()));
    assert!(plans.typed_at(&model), "the copy's name typed");

    let mut withdrawals = WithdrawalsModel::default();
    withdrawals.refresh(&model);
    withdrawals.apply(&mut model, WithdrawalsIntent::OpenConversion);
    assert!(!withdrawals.typed_at(&model));
    withdrawals.apply(&mut model, WithdrawalsIntent::OpenPhase);
    assert!(!withdrawals.typed_at(&model), "a phase opened with no name");
    withdrawals.apply(
        &mut model,
        WithdrawalsIntent::EditPhase(retirecraft_ui::screens::withdrawals::PhaseDraft {
            name: "Early".to_owned(),
            start: None,
        }),
    );
    assert!(withdrawals.typed_at(&model), "a phase named");
    // Any field of a draft counts, compared with the draft as it opened: a move to a region, a phase start.
    withdrawals.apply(&mut model, WithdrawalsIntent::ClosePhase);
    assert!(!withdrawals.typed_at(&model));
    plans.apply(&mut model, ScenariosIntent::CloseClone);
    plans.apply(&mut model, ScenariosIntent::OpenMove);
    assert!(!plans.typed_at(&model), "a move opened and left as it is");
    plans.apply(
        &mut model,
        ScenariosIntent::EditMove(retirecraft_ui::screens::scenarios::MoveDraft {
            region: "eng".to_owned(),
            ..Default::default()
        }),
    );
    assert!(plans.typed_at(&model), "a move whose region was changed");

    let mut form = CreateForm::open(model.session());
    assert!(!form.typed());
    form.apply(model.session(), CreateIntent::SetName("New household".to_owned()));
    assert!(form.typed(), "the new household's name typed");

    // Another household is open now: the forms of the one before count for nothing.
    model.apply(Intent::Open(Source::Registry("uk-england-couple".to_owned())));
    assert!(!plans.typed_at(&model) && !withdrawals.typed_at(&model));

    // The model says each in a line of its own, the new household's apart.
    model.set_creating(true);
    assert!(!model.ask_close());
    assert_eq!(model.dropped_on_close(), vec![tr("The new household being filled in is not created.").to_owned()]);
    assert!(model.dropped().is_empty(), "opening a household leaves the form for a new one alone");
}

#[test]
fn the_drop_only_question_answered_by_keyboard_keeps_the_work_and_opens_again() -> Result<(), Box<dyn std::error::Error>>
{
    let (_dir, mut window, shell) = held(false)?;
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    assert!(focused_name(&window).starts_with("Cancel"), "Cancel takes the focus");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(
        shell.borrow().model.closing().is_none() && !shell.borrow_mut().model.take_close_cleared(),
        "Enter keeps the work"
    );
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    assert!(named(&window, "Close") && named(&window, "Cancel"));
    let again = focused_name(&window);
    assert!(again.starts_with("Cancel"), "Cancel takes the focus again: {again:?}");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(
        shell.borrow().model.closing().is_none() && !shell.borrow_mut().model.take_close_cleared(),
        "Escape keeps the work"
    );
    Ok(())
}

#[test]
fn the_save_question_answered_cancel_opens_again_with_the_focus() -> Result<(), Box<dyn std::error::Error>> {
    let (_dir, mut window, shell) = held(true)?;
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.closing().is_none());
    assert!(!shell.borrow_mut().model.ask_close());
    window.idle(4);
    assert!(offers_save(&window));
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(shell.borrow().model.closing().is_none(), "Escape answers the second showing too");
    Ok(())
}

#[test]
fn the_open_question_asked_twice_takes_the_focus_and_answers_to_escape_each_time()
-> Result<(), Box<dyn std::error::Error>> {
    let (_dir, mut window, shell) = held(false)?;
    for showing in 1..=2 {
        shell.borrow_mut().model.apply(Intent::Open(Source::Stored("second".to_owned())));
        window.idle(4);
        assert!(focused_name(&window).starts_with("Cancel"), "showing {showing}: {}", focused_name(&window));
        window.key(Key::Escape, Modifiers::NONE).idle(4);
        assert!(shell.borrow().model.pending().is_none(), "showing {showing}: Escape answers it");
        assert_eq!(shell.borrow().model.household(), Some("first"), "and keeps the household open");
    }
    Ok(())
}
