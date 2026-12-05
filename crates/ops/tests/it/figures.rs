//! The figures group, import, the app group and the exports, through the registry (docs/07 §9.2). Each check is a
//! relation (changed, restored, refused with a code), not a value we chose (rule 28).

use std::collections::BTreeMap;

use retirecraft_core::{FigureUnit, FigureValue};
use retirecraft_ops::packs::{pack, packs};
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

fn session() -> Session {
    let session = Session::without_store();
    session.hold(sample::household().unwrap()).unwrap();
    session
}

fn figures(session: &Session) -> Value {
    call(session, "get_figures", json!({"household": sample::ID})).unwrap()
}

fn first_year(figures: &Value) -> i64 {
    figures["years"][0]["tax_year"].as_i64().unwrap()
}

fn project(session: &Session) -> Value {
    call(session, "project", json!({"household": sample::ID, "scenario": sample::SCENARIO})).unwrap()["periods"].clone()
}

fn set_band(session: &Session, value: Value) -> Result<Value, OpError> {
    let year = first_year(&figures(session));
    call(
        session,
        "set_figures",
        json!({"household": sample::ID, "tax_year": year, "figures": {"zero_rate_band": value}}),
    )
}

#[test]
fn with_no_changes_the_effective_figures_are_the_packs_built_in_ones() {
    let got = figures(&session());
    assert_eq!(got["edited"], false);
    let source = pack("flat").unwrap().figures();
    let years = got["years"].as_array().unwrap();
    assert_eq!(years.len(), source.built_in_years().len());
    for year in years {
        let built = source.built_in(year["tax_year"].as_i64().unwrap() as i32).unwrap();
        assert_eq!(year["built_in"], serde_json::to_value(&built.data).unwrap());
        assert_eq!(year["effective"], year["built_in"]);
        assert_eq!(year["changes"], Value::Null);
        assert_eq!(year["edited"], false);
        assert!(!year["sources"].as_array().unwrap().is_empty(), "R18: every year has its sources");
    }
    assert!(got["later_years"] == "indexed" || got["later_years"] == "held", "{}", got["later_years"]);
}

#[test]
fn setting_a_figure_changes_the_projection_and_undo_and_redo_replay_it() {
    let session = session();
    let before = project(&session);
    let set = set_band(&session, json!(0.0)).unwrap();
    assert_eq!(set["changes"]["zero_rate_band"], 0.0);
    let after = project(&session);
    assert_ne!(after, before, "the figure is used by the run");
    let shown = figures(&session);
    assert_eq!(shown["edited"], true);
    assert_ne!(shown["years"][0]["effective"], shown["years"][0]["built_in"]);
    assert_eq!(shown["years"][0]["changes"]["zero_rate_band"], 0.0);

    let undone = call(&session, "undo", json!({})).unwrap();
    assert_eq!(undone["operation"], "set_figures");
    assert_eq!(project(&session), before);
    assert_eq!(figures(&session)["edited"], false);
    call(&session, "redo", json!({})).unwrap();
    assert_eq!(project(&session), after);
}

#[test]
fn clearing_the_last_change_goes_back_to_the_built_in_figures() {
    let session = session();
    let before = project(&session);
    set_band(&session, json!(0.0)).unwrap();
    set_band(&session, Value::Null).unwrap();
    assert_eq!(project(&session), before);
    assert_eq!(figures(&session)["edited"], false);
    // Two writes, so two undos; the third has nothing to undo.
    call(&session, "undo", json!({})).unwrap();
    call(&session, "undo", json!({})).unwrap();
    assert!(matches!(call(&session, "undo", json!({})), Err(OpError::NothingToUndo)));
}

#[test]
fn a_figure_the_pack_refuses_is_an_error_with_its_codes_and_changes_nothing() {
    let session = session();
    let year = first_year(&figures(&session));
    // Out of range, and a figure the pack does not have.
    for bad in [json!({"zero_rate_band": -1.0}), json!({"no_such_figure": 1.0})] {
        let error =
            call(&session, "set_figures", json!({"pack": "flat", "tax_year": year, "figures": bad})).unwrap_err();
        assert_eq!(error.code(), "invalid_plan", "{error}");
        assert!(!error.issues().is_empty());
    }
    let error =
        call(&session, "set_figures", json!({"pack": "flat", "tax_year": 1900, "figures": {"zero_rate_band": 1.0}}))
            .unwrap_err();
    assert!(error.issues().iter().any(|i| i.code == "figures_year_unknown"), "{error}");
    assert!(matches!(call(&session, "undo", json!({})), Err(OpError::NothingToUndo)), "nothing was journalled");
}

#[test]
fn the_uk_packs_derived_figure_is_shown_as_not_editable_and_refused_with_its_code() {
    let session = Session::without_store();
    let shown = call(&session, "get_figures", json!({"pack": "uk"})).unwrap();
    let year = first_year(&shown);
    let info = &shown["info"]["higher_rate_limit"];
    assert_eq!(info["editable"], false, "{info}");
    assert_eq!(info["indexing"]["kind"], "derived", "{info}");
    let error = call(
        &session,
        "set_figures",
        json!({"pack": "uk", "tax_year": year, "figures": {"higher_rate_limit": 100000}}),
    )
    .unwrap_err();
    assert_eq!(error.code(), "figure_not_editable");
    assert!(error.to_string().contains("higher_rate_limit"), "the refusal names the figure: {error}");
    assert_eq!(call(&session, "get_figures", json!({"pack": "uk"})).unwrap()["edited"], false);
    assert!(matches!(call(&session, "undo", json!({})), Err(OpError::NothingToUndo)), "nothing was journalled");
    // A figure it does take is accepted.
    call(&session, "set_figures", json!({"pack": "uk", "tax_year": year, "figures": {"personal_allowance": 13000}}))
        .unwrap();
    assert_eq!(call(&session, "get_figures", json!({"pack": "uk"})).unwrap()["edited"], true);
}

/// The value a run of pack `pack` uses for figure `id` in tax year `year`, with the changes `get_figures` shows for that
/// year applied by the pack as a run applies them. A pack with derived figures must say here how a run reads them.
fn run_value(pack: &str, year: i32, changes: &Value, id: &str) -> Option<f64> {
    let jurisdiction = retirecraft_ops::packs::pack(pack)?;
    let source = jurisdiction.figures();
    let revision = source.built_in(year)?.revision;
    let mut changed = changes.as_object()?.clone();
    let revisions: serde_json::Map<String, Value> = changed.keys().map(|k| (k.clone(), json!(revision))).collect();
    changed.insert("revisions".to_owned(), Value::Object(revisions));
    let text = json!({"years": {year.to_string(): changed}}).to_string();
    let (timeline, _) = retirecraft_core::figures_timeline(source, &source.parse_overrides(&text).ok()?).ok()?;
    match pack {
        "uk" => retirecraft_juris_uk::book::Book::new(&timeline, |_| 1.0, false, year).ok()?.get(year, id),
        _ => None,
    }
}

/// #255: `effective` is what a run uses (§9.2), so a derived figure follows a change to any figure it is worked out
/// from, in every pack, as the run works it out.
#[test]
fn a_derived_figure_in_effective_is_the_value_a_run_uses_once_an_input_changes() {
    let mut checked = 0;
    for jurisdiction in packs() {
        let pack = jurisdiction.id();
        let shown = call(&Session::without_store(), "get_figures", json!({"pack": pack})).unwrap();
        for (id, info) in shown["info"].as_object().unwrap() {
            if info["indexing"]["kind"] != "derived" {
                continue;
            }
            for input in info["indexing"]["from"].as_array().unwrap().iter().filter_map(Value::as_str) {
                let session = Session::without_store();
                let year = first_year(&shown);
                let built = shown["years"][0]["built_in"][input].as_f64().unwrap();
                let raised = if shown["info"][input]["unit"] == "rate" { built / 2.0 } else { built + 1_000.0 };
                call(&session, "set_figures", json!({"pack": pack, "tax_year": year, "figures": {input: raised}}))
                    .unwrap();
                let after = call(&session, "get_figures", json!({"pack": pack, "tax_year": year})).unwrap();
                let shown_year = &after["years"][0];
                let effective = shown_year["effective"][id].as_f64();
                let run = run_value(pack, i32::try_from(year).unwrap(), &shown_year["changes"], id);
                assert!(run.is_some(), "{pack}.{id}: the test reads no run value for this pack");
                assert_eq!(effective, run, "{pack}.{id} after a change to {input}");
                assert_ne!(effective, shown["years"][0]["built_in"][id].as_f64(), "{pack}.{id} follows {input}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "some pack has a derived figure");
}

#[test]
fn every_figure_of_every_pack_has_info_and_a_pack_that_holds_later_years_indexes_none() {
    let session = Session::without_store();
    for jurisdiction in packs() {
        let id = jurisdiction.id();
        let shown = call(&session, "get_figures", json!({"pack": id})).unwrap();
        for year in shown["years"].as_array().unwrap() {
            for figure in year["built_in"].as_object().unwrap().keys() {
                let info = &shown["info"][figure];
                assert!(info["editable"].is_boolean(), "{id}.{figure}: {info}");
                if shown["later_years"] == "held" {
                    assert_ne!(info["indexing"]["kind"], "indexed", "{id}.{figure}");
                }
            }
        }
    }
}

/// The figure a scheduled change of pack `pack` sets, by its name in a year's data: a pack may prefix it with its id.
fn scheduled_figure<'a>(pack: &str, figure: &'a str) -> &'a str {
    figure.strip_prefix(pack).and_then(|rest| rest.strip_prefix('.')).unwrap_or(figure)
}

#[test]
fn every_figure_of_every_pack_and_every_figure_a_scheduled_change_sets_has_a_label_no_other_figure_of_its_pack_has() {
    let session = Session::without_store();
    for jurisdiction in packs() {
        let id = jurisdiction.id();
        let source = jurisdiction.figures();
        let shown = call(&session, "get_figures", json!({"pack": id})).unwrap();
        let mut figures = BTreeMap::new();
        for year in shown["years"].as_array().unwrap() {
            for figure in year["built_in"].as_object().unwrap().keys() {
                let info = &shown["info"][figure];
                assert!(info["unit"].as_str().is_some_and(|u| !u.is_empty()), "{id}.{figure}: {info}");
                figures.insert(figure.clone(), info["label"].as_str().unwrap_or_default().to_owned());
            }
        }
        // get_figures gives info for every figure a scheduled change names, by the name the change gives (#224). The US
        // pack prefixes those names with `us.`, which its figure_info does not know: #226 decides which form is right.
        for change in shown["scheduled"].as_array().unwrap() {
            let figure = change["figure"].as_str().unwrap();
            let info = &shown["info"][figure];
            if id == "us" && figure.starts_with("us.") {
                assert!(shown["info"].as_object().unwrap().contains_key(figure), "{figure} has no info entry");
                continue;
            }
            assert!(
                info["label"].as_str().is_some_and(|l| !l.is_empty() && l != figure),
                "{id}: scheduled {figure} has {info}"
            );
        }
        for change in source.scheduled() {
            let figure = scheduled_figure(id, &change.figure);
            let Some(info) = source.figure_info(figure) else { panic!("{id}.{figure} is scheduled and has no info") };
            figures.insert(figure.to_owned(), info.label);
        }
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for (figure, label) in &figures {
            // A pack shows a figure it has no label for by its id, so the id is no label.
            assert!(!label.trim().is_empty() && label != figure, "{id}.{figure} has no label");
            assert_eq!(label.trim(), label, "{id}.{figure}");
            if let Some(other) = seen.insert(label, figure) {
                panic!("{id}.{figure} and {id}.{other} are both labelled {label:?}");
            }
        }
    }
}

#[test]
fn a_figures_unit_agrees_with_how_its_pack_reads_it_and_schedules_it() {
    let (mut rates, mut amounts) = (0, 0);
    for jurisdiction in packs() {
        let id = jurisdiction.id();
        let source = jurisdiction.figures();
        let shown = call(&Session::without_store(), "get_figures", json!({"pack": id})).unwrap();
        for year in shown["years"].as_array().unwrap() {
            let tax_year = &year["tax_year"];
            for (figure, value) in year["built_in"].as_object().unwrap() {
                let info = &shown["info"][figure];
                // A value a rate can't be and an amount of money can: the pack must refuse it for a rate and take it for
                // money.
                let set = |v: f64| {
                    call(
                        &Session::without_store(),
                        "set_figures",
                        json!({"pack": id, "tax_year": tax_year, "figures": {figure: v}}),
                    )
                };
                let editable = info["editable"] == true;
                match info["unit"].as_str().unwrap() {
                    "rate" => {
                        rates += 1;
                        assert!(value.as_f64().is_some_and(|r| (0.0..=1.0).contains(&r)), "{id}.{figure}: {value}");
                        assert!(!editable || set(1.5).is_err(), "{id}.{figure} is a rate and took 1.5");
                    }
                    "money" => {
                        amounts += 1;
                        assert!(value.as_f64().is_some_and(|a| a >= 0.0), "{id}.{figure}: {value}");
                        if editable {
                            assert!(set(value.as_f64().unwrap() + 1.5).is_ok(), "{id}.{figure} is money and refused");
                        }
                    }
                    "rate_schedule" => assert!(value.is_array(), "{id}.{figure}: {value}"),
                    unit => assert!(value.is_number(), "{id}.{figure} is {unit}: {value}"),
                }
            }
        }
        for change in source.scheduled() {
            let figure = scheduled_figure(id, &change.figure);
            let unit = source.figure_info(figure).map(|i| i.unit);
            let expected = match change.value {
                FigureValue::Amount(_) => FigureUnit::Money,
                FigureValue::Rate(_) => FigureUnit::Rate,
                FigureValue::Age { .. } => FigureUnit::Age,
                FigureValue::Date(_) => panic!("{id}.{figure}: no pack schedules a month yet"),
            };
            assert_eq!(unit, Some(expected), "{id}.{figure} is scheduled as {:?}", change.value);
        }
    }
    assert!(rates > 0 && amounts > 0, "the packs have rates ({rates}) and amounts ({amounts})");
}

#[test]
fn a_us_figure_set_as_a_multiple_of_another_names_the_figure_it_follows() {
    let shown = call(&Session::without_store(), "get_figures", json!({"pack": "us"})).unwrap();
    let info = shown["info"].as_object().unwrap();
    let scaled: Vec<_> = info.iter().filter(|(_, i)| i["indexing"]["kind"] == "scaled").collect();
    assert!(!scaled.is_empty(), "the US pack has scaled figures (us.md §3.4, §3.5)");
    for (id, i) in scaled {
        let of = i["indexing"]["of"].as_str().unwrap();
        assert!(of != id && info.contains_key(of), "{id} follows {of}, one of the pack's figures");
        assert!(i["indexing"]["factor"].as_f64().is_some_and(|f| f > 0.0), "{id}: {i}");
        assert_eq!(i["editable"], true, "{id}");
    }
}

#[test]
fn a_changed_figure_is_written_by_save_and_read_by_the_next_session_and_undo_makes_it_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    assert!(!session.is_dirty());
    set_band(&session, json!(0.0)).unwrap();
    assert!(session.is_dirty());
    assert!(store.figures_files("flat").unwrap().is_empty(), "nothing is on disk until the save");

    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["figures"][0]["pack"], "flat");
    assert!(!session.is_dirty());
    assert_eq!(store.figures_files("flat").unwrap().len(), 1);
    assert_eq!(figures(&Session::new(store.clone()))["edited"], true);

    call(&session, "undo", json!({})).unwrap();
    assert!(session.is_dirty(), "the file still holds the change");
    call(&session, "save", json!({})).unwrap();
    assert!(store.figures_files("flat").unwrap().is_empty(), "no change left, no file");

    // Undoing back to what is on disk leaves the session clean.
    call(&session, "redo", json!({})).unwrap();
    call(&session, "undo", json!({})).unwrap();
    assert!(!session.is_dirty());
}

#[test]
fn session_status_names_the_figures_year_a_change_left_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store);
    let year = first_year(&figures(&session));
    set_band(&session, json!(0.0)).unwrap();
    let status = call(&session, "session_status", json!({})).unwrap();
    let changed = json!({"pack": "flat", "tax_year": year});
    assert_eq!(status["dirty"], json!({"households": [], "figures": [changed]}), "figures belong to a pack");
    assert_eq!(status["undo_label"], json!({"operation": "set_figures", "figures": changed}));

    call(&session, "save", json!({})).unwrap();
    assert_eq!(call(&session, "session_status", json!({})).unwrap()["dirty"]["figures"], json!([]));
}

/// A store holding the sample household, and a session over it.
fn on_disk() -> (tempfile::TempDir, Store, Session) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    (dir, store, session)
}

/// Writes the year's figures file by hand, as another program would, with `zero_rate_band` set to `value`.
fn write_band_by_hand(store: &Store, year: i64, value: &Value) {
    let revision = pack("flat").unwrap().figures().built_in(year as i32).unwrap().revision;
    let changes =
        json!({"years": {year.to_string(): {"revisions": {"zero_rate_band": revision}, "zero_rate_band": value}}});
    store.save_figures("flat", year as i32, Some(&changes)).unwrap();
}

#[test]
fn once_saved_a_year_is_its_file_again_and_a_change_made_by_hand_is_seen() {
    let (_dir, store, session) = on_disk();
    let shown = figures(&session);
    let year = first_year(&shown);
    let built_in = shown["years"][0]["built_in"]["zero_rate_band"].clone();
    set_band(&session, json!(0.0)).unwrap();
    let with_zero = project(&session);
    call(&session, "save", json!({})).unwrap();

    write_band_by_hand(&store, year, &built_in);
    let shown = figures(&session);
    assert_eq!(shown["years"][0]["changes"]["zero_rate_band"], built_in, "the file, not the session's copy");
    let run = project(&session);
    assert_ne!(run, with_zero);
    assert_eq!(run, project(&Session::new(store.clone())), "as a new session sees it");

    // The journal was made against the file as saved, so it is dropped rather than replayed over the new one.
    assert!(matches!(call(&session, "undo", json!({})), Err(OpError::NothingToUndo)));
    // An edit starts from the new file, and its save is not refused as changed on disk.
    set_band(&session, json!(0.0)).unwrap();
    call(&session, "save", json!({})).unwrap();
    assert_eq!(project(&Session::new(store)), with_zero);
}

#[test]
fn a_year_undone_back_to_no_file_reads_a_file_made_afterwards() {
    let (_dir, store, session) = on_disk();
    let year = first_year(&figures(&session));
    set_band(&session, json!(0.0)).unwrap();
    let with_zero = project(&session);
    call(&session, "undo", json!({})).unwrap();
    assert!(!session.is_dirty());

    write_band_by_hand(&store, year, &json!(0.0));
    assert_eq!(figures(&session)["years"][0]["changes"]["zero_rate_band"], 0.0);
    assert_eq!(project(&session), with_zero, "the run reads the new file");
    assert!(matches!(call(&session, "redo", json!({})), Err(OpError::NothingToRedo)), "the journal is stale");
}

#[test]
fn a_save_that_fails_on_figures_after_saving_a_household_says_what_was_saved() {
    let (_dir, store, session) = on_disk();
    let year = first_year(&figures(&session));
    let before = sample::household().unwrap();
    let mut account = serde_json::to_value(&before.accounts[0]).unwrap();
    account["id"] = json!("another");
    call(&session, "add_account", json!({"household": sample::ID, "account": account})).unwrap();
    set_band(&session, json!(0.0)).unwrap();
    write_band_by_hand(&store, year, &json!(1.0));

    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["saved"][0]["household"], sample::ID, "the household that was written is listed");
    let warning = saved["warnings"].as_array().unwrap().iter().find(|w| w["code"] == "figures_not_saved").unwrap();
    assert_eq!(warning["data"]["code"], "changed_on_disk");
    assert!(session.is_dirty(), "the figures change is still unsaved");
    assert!(Session::new(store).household(sample::ID).unwrap().accounts.len() > before.accounts.len());
    // With nothing saved, the failure is the error.
    assert_eq!(call(&session, "save", json!({})).unwrap_err().code(), "changed_on_disk");
}

#[test]
fn a_save_that_saves_nothing_names_every_household_and_figures_failure() {
    let (_dir, store, session) = on_disk();
    let year = first_year(&figures(&session));
    let original = sample::household().unwrap();
    let mut account = serde_json::to_value(&original.accounts[0]).unwrap();
    account["id"] = json!("another");
    call(&session, "add_account", json!({"household": sample::ID, "account": account})).unwrap();
    set_band(&session, json!(0.0)).unwrap();
    // Both files are written behind the session's back, so both saves are refused.
    let mut elsewhere = original;
    elsewhere.name = "Changed in another program".to_owned();
    store.save(&elsewhere, Some(&store.load(sample::ID).unwrap().hash)).unwrap();
    write_band_by_hand(&store, year, &json!(1.0));

    let error = call(&session, "save", json!({})).unwrap_err();
    assert_eq!(error.code(), "changed_on_disk", "the error keeps the first failure's code");
    let data = error.data().unwrap_or_default();
    let failures = data["failures"].as_array().cloned().unwrap_or_default();
    assert!(
        failures.iter().any(|f| f["household"] == sample::ID && f["code"] == "changed_on_disk"),
        "the household is named: {data}"
    );
    assert!(
        failures.iter().any(|f| f["pack"] == "flat" && f["tax_year"] == year && f["code"] == "changed_on_disk"),
        "the figures year is named: {data}"
    );
    let text = error.to_string();
    assert!(text.contains(sample::ID) && text.contains(&year.to_string()), "the text names both: {text}");
}

#[test]
fn a_figures_file_that_changed_on_disk_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    set_band(&session, json!(0.0)).unwrap();
    let year = i32::try_from(first_year(&figures(&session))).unwrap();
    let by_hand = json!({"years": {year.to_string(): {"revisions": {"zero_rate_band": 1}, "zero_rate_band": 7.0}}});
    store.save_figures("flat", year, Some(&by_hand)).unwrap();
    let error = call(&session, "save", json!({})).unwrap_err();
    assert_eq!(error.code(), "changed_on_disk");
}

#[test]
fn the_export_entries_and_the_update_check_say_not_yet_and_do_nothing() {
    let session = session();
    for op in ["export_csv", "export_report", "export_household", "updates"] {
        let error = call(&session, op, json!({})).unwrap_err();
        assert_eq!(error.code(), "not_yet", "{op}");
        assert!(error.to_string().contains(op));
    }
}

#[test]
fn about_names_the_version_and_every_pack_with_its_figure_years() {
    let about = call(&Session::without_store(), "about", json!({})).unwrap();
    assert!(!about["version"].as_str().unwrap().is_empty() && !about["engine_version"].as_str().unwrap().is_empty());
    let ids: Vec<&str> = about["packs"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"uk") && ids.contains(&"us"), "{ids:?}");
    assert!(about["packs"].as_array().unwrap().iter().all(|p| !p["figure_years"].as_array().unwrap().is_empty()));
}

const CSV: &str = "year,stocks,bonds,inflation\n1990,0.12,0.08,0.04\n1991,-0.05,0.10,0.03\n";

#[test]
fn a_history_imports_from_text_or_a_file_as_what_backtest_takes() {
    let session = Session::without_store();
    let text = call(&session, "import_history", json!({"csv": CSV})).unwrap();
    assert_eq!(text["count"], 2);
    assert_eq!(text["first_year"], 1990);
    assert_eq!(text["last_year"], 1991);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("returns.csv");
    std::fs::write(&file, CSV).unwrap();
    let from_file = call(&session, "import_history", json!({"path": file, "source": "my returns"})).unwrap();
    assert_eq!(from_file["history"]["years"], text["history"]["years"]);
    assert_eq!(from_file["history"]["source"], "my returns");
}

#[test]
fn an_imported_history_goes_to_backtest_as_it_is() {
    let session = session();
    let imported = call(&session, "import_history", json!({"csv": CSV, "source": "my returns"})).unwrap();
    let share = 0.6;
    let shares = json!({
        "very_aggressive": share, "aggressive": share, "moderate": share, "conservative": share, "very_conservative": share
    });
    let tested = call(
        &session,
        "backtest",
        json!({"household": sample::ID, "scenario": sample::SCENARIO, "history": imported["history"], "stock_share": shares}),
    )
    .unwrap();
    assert_eq!(tested["result"]["source"], "my returns");
    assert_eq!(tested["result"]["cohorts"].as_array().unwrap().len() as u64, imported["count"].as_u64().unwrap());
}

#[test]
fn a_malformed_history_is_refused_with_a_code_and_never_panics() {
    let session = Session::without_store();
    for bad in [
        "",
        "year,stocks\n1990,1\n",
        "year,stocks,bonds,inflation\n1990,x,0,0\n",
        "\u{0}\u{1}\u{2}",
        "year,stocks,bonds,inflation\n1990,0,0,0\n1992,0,0,0\n",
        "year,stocks,bonds,inflation\n1990,-1,0,0\n",
    ] {
        let error = call(&session, "import_history", json!({"csv": bad})).unwrap_err();
        assert!(["import_invalid", "invalid_plan"].contains(&error.code()), "{bad:?}: {error}");
    }
    // Neither or both sources; a file that is not there.
    assert_eq!(call(&session, "import_history", json!({})).unwrap_err().code(), "bad_arguments");
    assert_eq!(
        call(&session, "import_history", json!({"csv": CSV, "path": "x.csv"})).unwrap_err().code(),
        "bad_arguments"
    );
    assert_eq!(call(&session, "import_history", json!({"path": "no-such-file.csv"})).unwrap_err().code(), "store");
    // A file over the cap, and one that is not text.
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("b.csv");
    std::fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).unwrap();
    assert_eq!(call(&session, "import_history", json!({"path": binary})).unwrap_err().code(), "import_invalid");
    let big = dir.path().join("big.csv");
    std::fs::write(&big, vec![b'a'; 8 * 1024 * 1024 + 1]).unwrap();
    assert_eq!(call(&session, "import_history", json!({"path": big})).unwrap_err().code(), "import_invalid");
}

/// The first figure of the pack's first year that is a plain number, with its built-in value.
fn a_number(session: &Session, pack: &str) -> (i64, String, Value) {
    let shown = call(session, "get_figures", json!({"pack": pack})).unwrap();
    let year = &shown["years"][0];
    let (id, value) = year["built_in"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, v)| v.is_number())
        .map(|(k, v)| (k.clone(), v.clone()))
        .unwrap();
    (year["tax_year"].as_i64().unwrap(), id, value)
}

#[test]
fn every_pack_accepts_the_documented_file_shape_and_a_set_figure_survives_save_and_reload() {
    for pack in ["uk", "us", "flat"] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let session = Session::new(store.clone());
        let (year, id, built_in) = a_number(&session, pack);
        call(&session, "set_figures", json!({"pack": pack, "tax_year": year, "figures": {id.clone(): built_in}}))
            .unwrap();
        call(&session, "save", json!({})).unwrap();
        // The file on disk has the documented shape: years, then the year, the figure and its revision.
        let files = store.figures_files(pack).unwrap();
        let text: Value = serde_json::from_str(&files[0].text).unwrap();
        assert!(text["years"][year.to_string()]["revisions"][&id].is_u64(), "{pack}: {text}");
        assert_eq!(text["years"][year.to_string()][&id], built_in, "{pack}");
        let reopened = Session::new(store);
        let got = call(&reopened, "get_figures", json!({"pack": pack, "tax_year": year})).unwrap();
        assert_eq!(got["years"][0]["changes"][&id], built_in, "{pack}");
        // `changes` holds only the values (#118).
        assert!(got["years"][0]["changes"].get("revisions").is_none(), "{pack}: {got}");
        // Setting a figure to its built-in value changes nothing a run uses.
        assert_eq!(got["years"][0]["effective"], got["years"][0]["built_in"], "{pack}");
    }
}

#[test]
fn list_reset_and_check_follow_the_changes() {
    let session = Session::without_store();
    let list = |s: &Session| call(s, "list_figures", json!({"pack": "flat"})).unwrap();
    assert!(list(&session)["years"].as_array().unwrap().iter().all(|y| y["edited"] == false));
    let (year, id, _) = a_number(&session, "flat");
    call(&session, "set_figures", json!({"pack": "flat", "tax_year": year, "figures": {id.clone(): 1.0}})).unwrap();
    let listed = list(&session);
    let row = listed["years"].as_array().unwrap().iter().find(|y| y["tax_year"] == year).unwrap().clone();
    assert_eq!(row["edited"], true);
    assert_eq!(row["changes_revision"], row["revision"], "an edit is made against the current revision");
    let checked = call(&session, "check_figures", json!({"pack": "flat"})).unwrap();
    assert_eq!(checked["years"][0]["older"], false);

    let reset =
        call(&session, "reset_figures", json!({"pack": "flat", "tax_year": year, "figures": [id], "confirm": true}))
            .unwrap();
    assert_eq!(reset["cleared"], 1);
    assert!(list(&session)["years"].as_array().unwrap().iter().all(|y| y["edited"] == false));
    // It is journalled: undo brings the change back, and a reset of all of a year goes the same way.
    assert_eq!(call(&session, "undo", json!({})).unwrap()["operation"], "reset_figures");
    assert_eq!(list(&session)["years"][0]["edited"], true);
    call(&session, "reset_figures", json!({"pack": "flat", "tax_year": year, "confirm": true})).unwrap();
    assert_eq!(list(&session)["years"][0]["edited"], false);
}

/// Two of the UK pack's editable amounts, each with its built-in value, and the built-in year.
fn two_uk_amounts() -> (i32, [(&'static str, f64); 2]) {
    let shown = call(&Session::without_store(), "get_figures", json!({"pack": "uk"})).unwrap();
    let year = &shown["years"][0];
    let value = |id: &str| year["built_in"][id].as_f64().unwrap();
    let ids = ["personal_allowance", "isa_subscription_limit"];
    assert!(ids.iter().all(|id| shown["info"][id]["editable"] == true), "{shown}");
    (year["tax_year"].as_i64().unwrap() as i32, ids.map(|id| (id, value(id))))
}

/// The figures named in the pack's revised warnings of a `check_figures` result.
fn revised(checked: &Value) -> Vec<String> {
    let warnings = checked["warnings"].as_array().cloned().unwrap_or_default();
    warnings
        .iter()
        .filter(|w| w["code"].as_str().is_some_and(|c| c.ends_with(".figures_revised")))
        .filter_map(|w| w["data"]["figure"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn an_edit_to_one_figure_keeps_the_revised_warning_on_another_changed_against_an_older_revision() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let (year, [(a, a_built_in), (b, b_built_in)]) = two_uk_amounts();
    let built = pack("uk").unwrap().figures().built_in(year).unwrap().revision;
    // Figure A was changed against a revision before the built-in one.
    let before = built.checked_sub(1).expect("the built-in year has a revision before it");
    let older = json!({"years": {year.to_string(): {"revisions": {a: before}, a: a_built_in + 1.0}}});
    store.save_figures("uk", year, Some(&older)).unwrap();
    let session = Session::new(store);
    let check = |s: &Session| call(s, "check_figures", json!({"pack": "uk"})).unwrap();
    assert_eq!(revised(&check(&session)), [a]);

    // Changing figure B leaves A as it was made: still against the older revision, and still warned about (#118).
    call(&session, "set_figures", json!({"pack": "uk", "tax_year": year, "figures": {b: b_built_in + 1.0}})).unwrap();
    let after = check(&session);
    assert_eq!(revised(&after), [a], "{after}");
    assert_eq!(after["years"][0]["older"], true, "{after}");
    let oldest = after["years"][0]["changes_revision"].as_u64();
    assert!(oldest.is_some_and(|r| r < u64::from(built)), "the oldest of the year's: {after}");
    // Changing A itself takes it to the current revision.
    call(&session, "set_figures", json!({"pack": "uk", "tax_year": year, "figures": {a: a_built_in + 2.0}})).unwrap();
    let rebased = check(&session);
    assert!(revised(&rebased).is_empty(), "{rebased}");
    assert_eq!(rebased["years"][0]["older"], false, "{rebased}");
}

#[test]
fn a_cleared_figure_loses_its_revision_and_the_others_keep_theirs() {
    let (year, [(a, a_built_in), (b, b_built_in)]) = two_uk_amounts();
    let revisions_on_disk = |store: &Store| -> Vec<String> {
        let files = store.figures_files("uk").unwrap();
        let text: Value = serde_json::from_str(&files[0].text).unwrap();
        text["years"][year.to_string()]["revisions"].as_object().unwrap().keys().cloned().collect()
    };
    let both = json!({a: a_built_in + 1.0, b: b_built_in + 1.0});
    // Cleared with `null` through set_figures, and through reset_figures.
    for clear in [
        json!({"op": "set_figures", "args": {"figures": {a: null}}}),
        json!({"op": "reset_figures", "args": {"figures": [a], "confirm": true}}),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let session = Session::new(store.clone());
        call(&session, "set_figures", json!({"pack": "uk", "tax_year": year, "figures": both})).unwrap();
        let mut args = clear["args"].clone();
        args["pack"] = json!("uk");
        args["tax_year"] = json!(year);
        call(&session, clear["op"].as_str().unwrap(), args).unwrap();
        call(&session, "save", json!({})).unwrap();
        assert_eq!(revisions_on_disk(&store), [b], "{clear}");
    }
}

#[test]
fn a_reset_without_confirm_previews_and_changes_nothing_and_journals_nothing() {
    let session = Session::without_store();
    let (year, id, _) = a_number(&session, "flat");
    call(&session, "set_figures", json!({"pack": "flat", "tax_year": year, "figures": {id.clone(): 1.0}})).unwrap();
    let before = call(&session, "get_figures", json!({"pack": "flat"})).unwrap();
    let preview = call(&session, "reset_figures", json!({"pack": "flat", "tax_year": year})).unwrap();
    assert_eq!(preview["preview"], true);
    assert_eq!(preview["clear"], json!([id]));
    assert_eq!(call(&session, "get_figures", json!({"pack": "flat"})).unwrap(), before);
    // The one journal entry is the set: undo takes it back, and a second undo has nothing.
    assert_eq!(call(&session, "undo", json!({})).unwrap()["operation"], "set_figures");
    assert!(matches!(call(&session, "undo", json!({})), Err(OpError::NothingToUndo)));
}

#[test]
fn a_save_that_fails_on_one_figures_year_tries_the_others_and_names_each_failure() {
    let (_dir, store, session) = on_disk();
    // One changed year in each of two packs; "flat" sorts before "uk", so the failing year comes first.
    let flat_year = first_year(&figures(&session));
    set_band(&session, json!(0.0)).unwrap();
    let (uk_year, id, value) = a_number(&session, "uk");
    let changed = value.as_f64().unwrap() * 0.5;
    call(&session, "set_figures", json!({"pack": "uk", "tax_year": uk_year, "figures": {id: changed}})).unwrap();
    // The flat year's file is changed by hand, so its save is refused.
    write_band_by_hand(&store, flat_year, &json!(1.0));

    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["figures"].as_array().unwrap().len(), 1, "the year after the failure is written");
    assert_eq!(saved["figures"][0]["pack"], "uk");
    let warning = saved["warnings"].as_array().unwrap().iter().find(|w| w["code"] == "figures_not_saved").unwrap();
    assert_eq!(warning["data"]["failed"][0]["pack"], "flat");
    assert_eq!(warning["data"]["failed"][0]["tax_year"], flat_year);
    assert_eq!(warning["data"]["failed"][0]["code"], "changed_on_disk");
    assert!(session.is_dirty(), "the refused year is still unsaved");
}

#[test]
fn a_figures_file_that_cannot_be_read_is_an_error_on_undo_and_keeps_the_journal() {
    let (dir, _store, session) = on_disk();
    let year = first_year(&figures(&session));
    set_band(&session, json!(0.0)).unwrap();
    call(&session, "save", json!({})).unwrap();
    // A malformed file for another year of the same pack.
    std::fs::write(dir.path().join("figures").join(format!("flat-{}.yaml", year + 7)), "not: [a figures file").unwrap();

    let error = call(&session, "undo", json!({})).unwrap_err();
    assert_ne!(error.code(), "nothing_to_undo", "{error}");
    assert!(session.can_undo_redo().0, "the journal is kept");
}

/// The issues `check_figures` refuses with, or none when it accepts.
fn check_issues(session: &Session, args: Value) -> (String, Vec<retirecraft_core::Issue>) {
    match call(session, "check_figures", args) {
        Ok(_) => ("ok".to_owned(), Vec::new()),
        Err(error) => (error.code().to_owned(), error.issues().to_vec()),
    }
}

#[test]
fn a_figures_file_gives_the_issues_it_gives_stored_as_the_users_change() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let (year, id, _) = a_number(&Session::without_store(), "flat");
    // A change the pack refuses twice over: a value out of range and a figure it does not have.
    let bad = json!({"years": {year.to_string(): {"revisions": {id.clone(): 1}, id: -5.0, "not_a_figure": 1.0}}});
    store.save_figures("flat", year as i32, Some(&bad)).unwrap();
    let name = format!("flat-{year}.yaml");
    let text = std::fs::read_to_string(dir.path().join("figures").join(&name)).unwrap();
    let stored = check_issues(&Session::new(store), json!({"pack": "flat"}));
    assert_eq!(stored.0, "invalid_plan");
    assert!(stored.1.len() > 1, "{stored:?}");

    // The same text as a file to check, from a session with no changes of its own, with and without `pack`.
    let session = Session::without_store();
    for args in
        [json!({"file": {"name": name, "text": text}}), json!({"pack": "flat", "file": {"name": name, "text": text}})]
    {
        assert_eq!(check_issues(&session, args), stored);
    }
    // Under another name the issues are named by that name.
    let (code, issues) = check_issues(&session, json!({"pack": "flat", "file": {"name": "mine.yaml", "text": text}}));
    assert_eq!(code, "invalid_plan");
    assert_eq!(issues.len(), stored.1.len());
    assert!(issues.iter().all(|i| i.path.contains("mine.yaml")), "{issues:?}");
}

#[test]
fn a_figures_file_that_does_not_read_is_reported_as_an_issue_naming_it() {
    let session = Session::without_store();
    for text in ["not: [a figures file", "years: {}\n", "schema_version: 999\nyears: {}\n"] {
        let (code, issues) =
            check_issues(&session, json!({"pack": "flat", "file": {"name": "broken.yaml", "text": text}}));
        assert_eq!(code, "invalid_plan", "{text}");
        assert!(!issues.is_empty(), "{text}");
        assert!(issues.iter().all(|i| i.path.contains("broken.yaml")), "{text}: {issues:?}");
    }
}

#[test]
fn a_figures_file_is_checked_in_place_of_the_users_changes() {
    let (year, id, _) = a_number(&Session::without_store(), "flat");
    let built = pack("flat").unwrap().figures().built_in(year as i32).unwrap().revision;
    let before = built - 1;
    // The same change in a version 1 file (one revision for the year, read through the migration) and in a version 2
    // file (a revision for each figure, #118).
    let version_1 = format!("schema_version: 1\nyears:\n  '{year}':\n    revision: {before}\n    {id}: 1.0\n");
    let version_2 =
        format!("schema_version: 2\nyears:\n  '{year}':\n    revisions:\n      {id}: {before}\n    {id}: 1.0\n");
    let session = Session::without_store();
    let mut results = Vec::new();
    for older in [version_1, version_2] {
        let checked =
            call(&session, "check_figures", json!({"pack": "flat", "file": {"name": "older.yaml", "text": older}}))
                .unwrap();
        assert_eq!(checked["years"][0]["tax_year"], year);
        assert_eq!(checked["years"][0]["older"], true);
        assert!(checked["warnings"].as_array().is_some_and(|w| !w.is_empty()), "the pack's revised warning: {checked}");
        results.push(checked);
    }
    assert_eq!(results[0], results[1], "both versions say the same");
    // The session has no changes: checking them finds none.
    let own = call(&session, "check_figures", json!({"pack": "flat"})).unwrap();
    assert_eq!(own["years"], json!([]));
}

#[test]
fn a_figures_file_named_for_another_pack_or_with_no_pack_is_refused() {
    let session = Session::without_store();
    let file = json!({"name": "flat-2026.yaml", "text": "schema_version: 1\nyears: {}\n"});
    let mismatch = call(&session, "check_figures", json!({"pack": "uk", "file": file})).unwrap_err();
    assert_eq!(mismatch.code(), "figures_pack_mismatch");
    let unnamed = json!({"name": "mine.yaml", "text": "schema_version: 1\nyears: {}\n"});
    let no_pack = call(&session, "check_figures", json!({"file": unnamed})).unwrap_err();
    assert_eq!(no_pack.code(), "bad_arguments");
    let both = call(&session, "check_figures", json!({"household": sample::ID, "file": file})).unwrap_err();
    assert_eq!(both.code(), "bad_arguments");
}
