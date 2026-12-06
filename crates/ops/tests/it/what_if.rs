//! `what_if` through the registry (docs/07 §9.2, #114): edits applied to a copy, projected, and nothing kept. Each
//! check is a relation with `project`'s result or with the session before the call (rule 28).

use retirecraft_ops::project::RunControl;
use retirecraft_ops::{Session, call, call_with, sample};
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

// ---- the parts `include` asks for (#189) ----

/// The envelope `explain_year` has and `what_if` already carries, and the warnings it gives once, at the top.
const YEAR_ENVELOPE: &[&str] =
    &["household", "scenario", "currency", "real", "method", "figures", "disclaimer", "warnings"];

/// The England couple, held, with its first scenario's id.
fn couple() -> (Session, String) {
    let session = Session::without_store();
    let household = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let scenario = household.scenarios[0].id.clone();
    session.hold(household).unwrap();
    (session, scenario)
}

/// Edits that move every part: an older person (their milestones and dates) and higher inflation (the assumptions,
/// and with them the run).
fn couple_edits(session: &Session, scenario: &str) -> Vec<Value> {
    let household = session.household(sample::UK_ENGLAND_COUPLE).unwrap();
    let mut person = serde_json::to_value(&household.people[0]).unwrap();
    person["birth"]["year"] = json!(person["birth"]["year"].as_i64().unwrap() - 2);
    let mut assumptions =
        serde_json::to_value(&household.scenarios.iter().find(|s| s.id == scenario).unwrap().assumptions).unwrap();
    assumptions["inflation"] = json!(assumptions["inflation"].as_f64().unwrap() + 0.01);
    vec![
        json!({"op": "update_person", "args": {"person": person}}),
        json!({"op": "set_assumptions", "args": {"scenario": scenario, "assumptions": assumptions}}),
    ]
}

/// Each part as the plain operations give it on `session`'s household as it stands.
fn plain_parts(session: &Session, scenario: &str) -> Value {
    let of = json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": scenario});
    let mut mc = of.clone();
    mc["paths"] = json!(40);
    mc["seed"] = json!(11);
    let diagnostics = call(session, "monte_carlo", mc).unwrap()["result"]["diagnostics"].clone();
    let timeline = without(call(session, "list_timeline", of.clone()).unwrap(), &["warnings"]);
    let milestones = call(session, "list_milestones", of.clone()).unwrap()["milestones"].clone();
    let household = call(session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
    let assumptions = household["household"]["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(scenario))
        .unwrap()["assumptions"]
        .clone();
    let mut project = of.clone();
    project["method"] = json!("deterministic");
    let periods = call(session, "project", project).unwrap()["periods"].clone();
    let years: Vec<Value> = periods
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let mut args = of.clone();
            args["tax_year"] = p["tax_year"].clone();
            without(call(session, "explain_year", args).unwrap(), YEAR_ENVELOPE)
        })
        .collect();
    json!({"diagnostics": diagnostics, "timeline": timeline, "milestones": milestones, "assumptions": assumptions, "years": years})
}

#[test]
fn each_part_is_the_plain_operation_on_a_household_with_the_edits_made_for_real() {
    let (session, scenario) = couple();
    let edits = couple_edits(&session, &scenario);
    let saved = plain_parts(&session, &scenario);
    let out = call(
        &session,
        "what_if",
        json!({
            "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "edits": edits, "paths": 40, "seed": 11,
            "include": ["diagnostics", "timeline", "milestones", "assumptions", "years"],
        }),
    )
    .unwrap();

    let (real, _) = couple();
    for edit in &edits {
        let mut args = edit["args"].clone();
        args["household"] = json!(sample::UK_ENGLAND_COUPLE);
        call(&real, edit["op"].as_str().unwrap(), args).unwrap();
    }
    let edited = plain_parts(&real, &scenario);
    for part in ["diagnostics", "timeline", "milestones", "assumptions", "years"] {
        assert_ne!(saved[part], edited[part], "the edits move {part}, so the check below means something");
        assert_eq!(out[part], edited[part], "{part} is the plain operation's on the edited household");
    }
    // Warnings are given once, at the top: no part carries its own.
    assert!(out["timeline"].get("warnings").is_none());
    assert!(out["years"].as_array().unwrap().iter().all(|y| y.get("warnings").is_none()));
}

#[test]
fn explain_year_is_its_envelope_the_year_s_body_and_the_year_s_warnings() {
    let (session, scenario) = couple();
    let out = call(
        &session,
        "what_if",
        json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "edits": [], "method": "deterministic", "include": ["years"]}),
    )
    .unwrap();
    let all = out["warnings"].as_array().unwrap();
    for (index, year) in out["years"].as_array().unwrap().iter().enumerate() {
        let args = json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "tax_year": year["tax_year"]["tax_year"]});
        let explained = call(&session, "explain_year", args).unwrap();
        assert_eq!(&without(explained.clone(), YEAR_ENVELOPE), year);
        let this_year: Vec<&Value> =
            all.iter().filter(|w| w.get("period").is_none_or(|p| *p == json!(index))).collect();
        assert_eq!(explained["warnings"].as_array().unwrap().iter().collect::<Vec<_>>(), this_year);
        for key in YEAR_ENVELOPE.iter().filter(|k| **k != "warnings") {
            assert!(explained.get(*key).is_some(), "explain_year keeps its {key}");
        }
    }
}

#[test]
fn tax_years_limits_the_explained_years_to_those_asked_for() {
    let session = held();
    let run = |extra: Value| {
        let mut args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "edits": [tax_rate(0.3)], "method": "deterministic", "include": ["years"]});
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        call(&session, "what_if", args)
    };
    let every = run(json!({})).unwrap()["years"].as_array().unwrap().clone();
    assert!(every.len() > 2);
    let (first, last) =
        (every[0]["tax_year"]["tax_year"].clone(), every[every.len() - 1]["tax_year"]["tax_year"].clone());
    let some = run(json!({"tax_years": [last, first]})).unwrap();
    assert_eq!(some["years"], json!([every[every.len() - 1], every[0]]));
}

#[test]
fn a_part_that_cannot_be_given_is_refused() {
    let session = held();
    let args = |extra: Value| {
        let mut args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "edits": [], "paths": 10});
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        args
    };
    let refused = |extra: Value| call(&session, "what_if", args(extra)).unwrap_err();
    for extra in [
        json!({"include": ["histogram"]}),
        json!({"include": ["diagnostics"], "method": "deterministic"}),
        json!({"include": ["timeline"], "tax_years": [2030]}),
        json!({"include": ["years"], "tax_years": [1900]}),
    ] {
        let error = refused(extra.clone());
        assert_eq!(error.code(), "bad_arguments", "{extra}: {error}");
    }
    // An unknown year is worded as `explain_year` words it.
    let explained = call(
        &session,
        "explain_year",
        json!({"household": sample::ID, "scenario": sample::SCENARIO, "tax_year": 1900}),
    )
    .unwrap_err();
    assert_eq!(refused(json!({"include": ["years"], "tax_years": [1900]})).to_string(), explained.to_string());
    // Each one's own refusal: with that one thing put right, the call runs.
    for extra in [
        json!({"include": ["diagnostics"]}),
        json!({"include": ["diagnostics"], "method": "monte_carlo"}),
        json!({"include": ["years", "timeline"], "tax_years": []}),
    ] {
        call(&session, "what_if", args(extra.clone())).unwrap_or_else(|e| panic!("{extra}: {e}"));
    }
}

#[test]
fn a_cancelled_call_gives_cancelled_and_no_part() {
    let session = held();
    let control = RunControl::default();
    control.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let args = json!({
        "household": sample::ID, "scenario": sample::SCENARIO, "edits": [tax_rate(0.3)], "method": "deterministic",
        "include": ["timeline", "milestones", "assumptions", "years"],
    });
    let error = call_with(&session, "what_if", args.clone(), Some(&control)).unwrap_err();
    assert_eq!(error.code(), "cancelled", "{error}");
    assert!(call_with(&session, "what_if", args, None).is_ok(), "uncancelled, the same call runs");
}
