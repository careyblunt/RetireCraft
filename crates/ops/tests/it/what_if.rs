//! `what_if` through the registry (docs/07 §9.2, #114): edits applied to a copy, projected, and nothing kept. Each
//! check is a relation with `project`'s result or with the session before the call (rule 28).

use retirecraft_ops::{Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

fn held() -> Session {
    let session = Session::without_store();
    session.hold(sample::household().unwrap()).unwrap();
    session
}

fn what_if(session: &Session, edits: Value) -> Result<Value, retirecraft_ops::OpError> {
    call(
        session,
        "what_if",
        json!({"household": sample::ID, "scenario": sample::SCENARIO, "edits": edits, "method": "deterministic"}),
    )
}

/// An edit of the sample's scenario: the flat pack's tax rate, its one decision.
fn tax_rate(rate: f64) -> Value {
    json!({"op": "set_scenario_pack", "args": {"scenario": sample::SCENARIO, "pack": {"rate": rate}}})
}

fn rate_now(session: &Session) -> f64 {
    let household = session.household(sample::ID).unwrap();
    household.scenarios[0].pack.0["rate"].as_f64().unwrap()
}

fn without(mut value: Value, keys: &[&str]) -> Value {
    for key in keys {
        value.as_object_mut().unwrap().remove(*key);
    }
    value
}

fn codes(warnings: &Value) -> Vec<String> {
    warnings.as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn an_empty_edit_list_gives_project_s_result() {
    let session = held();
    let plain = call(
        &session,
        "project",
        json!({"household": sample::ID, "scenario": sample::SCENARIO, "method": "deterministic"}),
    )
    .unwrap();
    let out = what_if(&session, json!([])).unwrap();
    assert_eq!(without(out.clone(), &["warnings", "changed"]), without(plain.clone(), &["warnings"]));
    assert_eq!(codes(&out["warnings"]), codes(&plain["warnings"]), "the run's warnings, in the ops shape");
    assert_eq!(out["changed"], json!([]));
}

#[test]
fn an_edit_moves_the_result_its_way_and_names_what_it_changed() {
    let session = held();
    let rate = rate_now(&session);
    let base = what_if(&session, json!([])).unwrap();
    let higher = what_if(&session, json!([tax_rate(rate + 0.1)])).unwrap();
    let tax = |out: &Value| out["summary"]["total_tax"].as_f64().unwrap();
    let worth = |out: &Value| -> Vec<f64> {
        out["periods"].as_array().unwrap().iter().map(|p| p["net_worth"].as_f64().unwrap()).collect()
    };
    assert!(tax(&higher) > tax(&base), "a higher tax rate takes more tax");
    let (more, less) = (worth(&base), worth(&higher));
    assert!(more.iter().zip(&less).all(|(m, l)| l <= m), "and leaves no year richer");
    assert!(more.iter().zip(&less).any(|(m, l)| l < m), "and some year poorer");
    let changed: Vec<&str> = higher["changed"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(!changed.is_empty() && changed.iter().all(|p| p.starts_with("scenarios[0].pack")), "{changed:?}");
    // Edits apply in order: a later edit of the same thing wins.
    let back = what_if(&session, json!([tax_rate(rate + 0.1), tax_rate(rate)])).unwrap();
    assert_eq!(tax(&back), tax(&base));
    assert_eq!(back["changed"], json!([]));
}

#[test]
fn nothing_is_saved_journalled_or_kept() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    let on_disk = store.load(sample::ID).unwrap().hash;

    // A clean session stays clean, with nothing to undo or save.
    what_if(&session, json!([tax_rate(0.4)])).unwrap();
    assert!(!session.is_dirty());
    assert_eq!(session.can_undo_redo(), (false, false));
    assert_eq!(call(&session, "save", json!({})).unwrap()["saved"], json!([]));
    assert_eq!(store.load(sample::ID).unwrap().hash, on_disk, "the file is as it was");

    // With a real edit before it, the journal is as long afterwards: one undo, then nothing.
    call(&session, "rename_scenario", json!({"household": sample::ID, "id": sample::SCENARIO, "name": "Renamed"}))
        .unwrap();
    let before = session.household(sample::ID).unwrap();
    what_if(&session, json!([tax_rate(0.4)])).unwrap();
    assert_eq!(session.household(sample::ID).unwrap(), before, "the session's copy is untouched");
    assert_eq!(session.dirty_households(), vec![sample::ID.to_owned()]);
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(call(&session, "undo", json!({})).unwrap_err().code(), "nothing_to_undo");
}

#[test]
fn a_refused_edit_refuses_the_whole_call_and_names_its_index() {
    let session = held();
    let rate = rate_now(&session);
    let missing = json!({"op": "set_policy", "args": {
        "scenario": sample::SCENARIO, "kind": "person", "id": "nobody",
        "policy": {"retirement": {"year": 2030, "month": 1}, "life_expectancy_age": 90}
    }});
    let error = what_if(&session, json!([tax_rate(rate + 0.1), missing.clone()])).unwrap_err();
    let alone = call(&session, missing["op"].as_str().unwrap(), {
        let mut args = missing["args"].clone();
        args["household"] = json!(sample::ID);
        args
    })
    .unwrap_err();
    assert_eq!(error.code(), alone.code(), "the edit's own code: {error}");
    assert_eq!(error.edit_index(), Some(1));
    assert!(error.to_string().contains("edits[1]"), "{error}");
    assert_eq!(rate_now(&session), rate, "the edit before it is not kept either");

    // An edit of another household is refused too, before anything runs.
    let elsewhere = json!({"op": "set_scenario_pack", "args": {"household": "other", "scenario": "base", "pack": {}}});
    let error = what_if(&session, json!([elsewhere])).unwrap_err();
    assert_eq!((error.code(), error.edit_index()), ("bad_arguments", Some(0)), "{error}");
}

#[test]
fn an_entry_that_is_not_an_edit_is_refused() {
    let session = held();
    for (op, args) in [
        ("save", json!({})),
        ("undo", json!({})),
        ("project", json!({"scenario": sample::SCENARIO})),
        ("what_if", json!({"scenario": sample::SCENARIO, "edits": []})),
        ("set_figures", json!({"pack": "flat", "tax_year": 2026, "figures": {}})),
        // A removal without `confirm` would only preview, and change nothing.
        ("remove_stream", json!({"scenario": sample::SCENARIO, "id": "living"})),
    ] {
        let error = what_if(&session, json!([tax_rate(0.3), {"op": op, "args": args}])).unwrap_err();
        assert_eq!((error.code(), error.edit_index()), ("not_an_edit", Some(1)), "{op}: {error}");
    }
    // With `confirm`, a removal is an edit of the copy like any other.
    let removed =
        json!({"op": "remove_stream", "args": {"scenario": sample::SCENARIO, "id": "living", "confirm": true}});
    let out = what_if(&session, json!([removed])).unwrap();
    assert!(out["changed"].as_array().is_some_and(|c| !c.is_empty()));
    assert!(session.household(sample::ID).unwrap().scenarios[0].streams.iter().any(|s| s.id == "living"));
}

#[test]
fn with_the_same_seed_and_no_edits_monte_carlo_is_project_s() {
    let session = held();
    let run = json!({"household": sample::ID, "scenario": sample::SCENARIO, "paths": 50, "seed": 7});
    let plain = call(&session, "project", run.clone()).unwrap();
    let mut args = run;
    args["edits"] = json!([]);
    let out = call(&session, "what_if", args).unwrap();
    assert!(plain["monte_carlo"].is_object());
    assert_eq!(out["monte_carlo"], plain["monte_carlo"]);
}

#[test]
fn a_draft_pack_is_an_edit_not_an_argument() {
    let session = held();
    let mut args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "edits": []});
    args["scenario_pack"] = json!({"rate": 0.3});
    let error = call(&session, "what_if", args).unwrap_err();
    assert_eq!(error.code(), "bad_arguments", "{error}");
    assert!(error.to_string().contains("set_scenario_pack"), "{error}");
}
