//! Assumptions that are not entered, and where each came from, through the registry (docs/07 §11.8, #401).

use retirecraft_core::model::account::AllocationRef;
use retirecraft_core::model::assumptions::{AssumptionSource, Assumptions, DeterministicRate};
use retirecraft_core::model::household::Household;
use retirecraft_core::model::stream::SpendingClass;
use retirecraft_core::spending::{GuardrailMeasure, Restore, SpendingRule};
use retirecraft_ops::{Session, call, sample};
use serde_json::{Value, json};

/// The sample, at the arithmetic rate (so its single path needs no spread), with `edit` made to its assumptions and a
/// second scenario like it; each source as its value says.
fn held_with(edit: impl FnOnce(&mut Assumptions)) -> Session {
    held_from(sample::household().unwrap(), edit)
}

/// [`held_with`] from `h`.
fn held_from(mut h: Household, edit: impl FnOnce(&mut Assumptions)) -> Session {
    let a = &mut h.scenarios[0].assumptions;
    a.deterministic_rate = DeterministicRate::Arithmetic;
    edit(a);
    a.sources = a.sources_from_values();
    let mut other = h.scenarios[0].clone();
    other.id = "other".to_owned();
    other.name = "Other".to_owned();
    h.scenarios.push(other);
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

fn args(extra: Value) -> Value {
    let mut base = json!({"household": sample::ID, "scenario": sample::SCENARIO});
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        base.extend(extra.clone());
    }
    base
}

/// Every run, with the kind of run it is.
fn runs() -> Vec<(&'static str, Value, &'static str)> {
    let year = sample::household().unwrap().as_of.year;
    let share = 0.6;
    let shares = json!({
        "very_aggressive": share, "aggressive": share, "moderate": share, "conservative": share, "very_conservative": share
    });
    let years: Vec<Value> =
        (0..5).map(|i| json!({"year": 1990 + i, "stocks": 0.05, "bonds": 0.02, "inflation": 0.02})).collect();
    let history = json!({"source": "a test series", "years": years});
    let both = json!({"household": sample::ID, "scenarios": ["base", "other"]});
    let mut compare_deterministic = both.clone();
    compare_deterministic["method"] = json!("deterministic");
    let mut compare = both;
    compare["paths"] = json!(20);
    vec![
        ("project", args(json!({"method": "deterministic"})), "projection"),
        ("project", args(json!({"paths": 20})), "monte_carlo"),
        ("what_if", args(json!({"edits": [], "method": "deterministic"})), "projection"),
        ("what_if", args(json!({"edits": [], "paths": 20})), "monte_carlo"),
        ("explain_year", args(json!({"tax_year": year})), "projection"),
        ("explain_purchases", args(json!({})), "projection"),
        ("compare", compare_deterministic, "projection"),
        ("compare", compare, "monte_carlo"),
        ("monte_carlo", args(json!({"paths": 20})), "monte_carlo"),
        ("sustainable_spending", args(json!({"paths": 20})), "monte_carlo"),
        ("backtest", args(json!({"history": history, "stock_share": shares})), "backtest"),
    ]
}

/// What each run gives: `None` when it runs, or the assumption and run its refusal names.
fn outcomes(session: &Session) -> Vec<(String, Option<(String, String)>)> {
    runs()
        .into_iter()
        .map(|(op, args, kind)| {
            let outcome = match call(session, op, args) {
                Ok(_) => None,
                Err(error) => {
                    assert_eq!(error.code(), "assumption_not_entered", "{op} ({kind}): {error}");
                    let data = error.data().unwrap_or_default();
                    Some((data["assumption"].as_str().unwrap().to_owned(), data["run"].as_str().unwrap().to_owned()))
                }
            };
            (format!("{op} ({kind})"), outcome)
        })
        .collect()
}

/// Every run refuses or runs as its kind needs: `refused` gives the assumption a kind refuses for.
fn expect(session: &Session, refused: impl Fn(&str) -> Option<&'static str>) {
    let kinds: Vec<&str> = runs().into_iter().map(|(_, _, kind)| kind).collect();
    for ((name, outcome), kind) in outcomes(session).into_iter().zip(kinds) {
        let expected = refused(kind).map(|assumption| (assumption.to_owned(), kind.to_owned()));
        assert_eq!(outcome, expected, "{name}");
    }
}

/// The sample with its living costs discretionary and a spending rule that can cut them.
fn with_rule() -> Household {
    let mut h = sample::household().unwrap();
    for stream in h.scenarios[0].streams.iter_mut().filter(|s| s.id == "living") {
        stream.class = SpendingClass::Discretionary;
    }
    h.scenarios[0].spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::PlannedPath,
        trigger: 0.9,
        release: 1.0,
        cut: 0.2,
        restore: Restore::AtOnce,
    };
    h
}

fn codes(result: &Value) -> Vec<String> {
    let warnings = result["warnings"].as_array().cloned().unwrap_or_default();
    warnings.iter().filter_map(|w| w["code"].as_str().map(str::to_owned)).collect()
}

#[test]
fn every_run_but_the_back_test_refuses_for_inflation_not_entered_and_the_dates_still_read() {
    let session = held_with(|a| a.inflation = None);
    // The back-test runs on its history's inflation.
    expect(&session, |kind| (kind != "backtest").then_some("inflation"));
    let backtest = runs().into_iter().find(|(op, _, _)| *op == "backtest").unwrap();
    let out = call(&session, "backtest", backtest.1).unwrap();
    assert!(codes(&out).contains(&"inflation_not_entered".to_owned()), "{:?}", codes(&out));
    // Dates are read, and a warning says any amount in the warnings assumes no inflation.
    for op in ["list_timeline", "list_milestones"] {
        let out = call(&session, op, args(json!({}))).unwrap_or_else(|e| panic!("{op}: {e}"));
        assert!(codes(&out).contains(&"inflation_not_entered".to_owned()), "{op}: {:?}", codes(&out));
    }
    let entered = held_with(|_| {});
    let out = call(&entered, "list_timeline", args(json!({}))).unwrap();
    assert!(!codes(&out).contains(&"inflation_not_entered".to_owned()), "{:?}", codes(&out));
}

#[test]
fn every_run_refuses_for_the_return_of_a_tier_an_account_uses() {
    let session = held_with(|a| a.returns.moderate = None);
    // Without a spending rule, the back-test uses none of the scenario's returns.
    expect(&session, |kind| (kind != "backtest").then_some("returns.moderate"));
    // With one, its reference path does.
    let session = held_from(with_rule(), |a| a.returns.moderate = None);
    expect(&session, |_| Some("returns.moderate"));
}

#[test]
fn a_spending_rule_set_aside_for_an_assumption_not_entered_is_described() {
    let session = held_from(with_rule(), |a| a.returns.moderate = None);
    let out = call(&session, "list_timeline", args(json!({}))).unwrap();
    let warnings = out["warnings"].as_array().cloned().unwrap_or_default();
    let set_aside = warnings
        .iter()
        .find(|w| w["code"] == "spending_rule_invalid")
        .unwrap_or_else(|| panic!("no spending_rule_invalid warning: {warnings:?}"));
    let message = set_aside["message"].as_str().unwrap();
    assert!(!message.starts_with("There is no description"), "{message}");
}

#[test]
fn a_fixed_rate_account_beside_a_tiered_one_needs_only_that_tier() {
    let mut h = sample::household().unwrap();
    h.accounts[0].allocation = AllocationRef::FixedRate(0.03);
    assert!(h.accounts.iter().any(|a| a.allocation == AllocationRef::Moderate), "a tiered account stays");
    let session = held_from(h, |a| {
        a.returns.very_aggressive = None;
        a.returns.aggressive = None;
        a.returns.conservative = None;
        a.returns.very_conservative = None;
    });
    expect(&session, |_| None);
}

#[test]
fn only_the_simulated_paths_need_the_spread_and_the_correlation() {
    let session = held_with(|a| a.volatility.moderate = None);
    expect(&session, |kind| (kind == "monte_carlo").then_some("volatility.moderate"));
    let session = held_with(|a| a.correlation = None);
    expect(&session, |kind| (kind == "monte_carlo").then_some("correlation"));
}

#[test]
fn a_tier_no_account_uses_needs_nothing() {
    let session = held_with(|a| {
        a.returns.aggressive = None;
        a.volatility.aggressive = None;
    });
    expect(&session, |_| None);
}

#[test]
fn set_assumptions_marks_a_changed_value_entered_and_keeps_an_unchanged_one_s_source() {
    let cited =
        |source: &str| AssumptionSource::Cited { pack: "flat".into(), source: source.into(), figures_year: 2026 };
    let mut h = sample::household().unwrap();
    let a = &mut h.scenarios[0].assumptions;
    a.sources.inflation = cited("S1");
    a.sources.returns.moderate = cited("S2");
    let session = Session::without_store();
    session.hold(h).unwrap();
    let read = |session: &Session| {
        let got = call(session, "get_household", json!({"household": sample::ID})).unwrap();
        got["household"]["scenarios"][0]["assumptions"].clone()
    };
    let mut assumptions = read(&session);
    assert_eq!(
        assumptions["sources"]["inflation"],
        json!({"Cited": {"pack": "flat", "source": "S1", "figures_year": 2026}})
    );
    let moderate = assumptions["returns"]["moderate"].as_f64().unwrap();
    assumptions["returns"]["moderate"] = json!(moderate + 0.01);
    assumptions["volatility"]["moderate"] = Value::Null;
    // What the caller says the sources are is not used.
    assumptions["sources"]["returns"]["moderate"] =
        json!({"Cited": {"pack": "flat", "source": "S9", "figures_year": 2026}});
    call(&session, "set_assumptions", args(json!({"assumptions": assumptions}))).unwrap();

    let after = read(&session);
    let sources = &after["sources"];
    assert_eq!(sources["inflation"], assumptions["sources"]["inflation"], "an unchanged value keeps its citation");
    assert_eq!(sources["returns"]["moderate"], json!("Entered"), "a changed value is the user's own");
    assert_eq!(sources["volatility"]["moderate"], json!("NotEntered"));
    assert_eq!(sources["returns"]["aggressive"], json!("Entered"));

    // `what_if`'s part is the scenario's assumptions as `get_household` gives them, sources and all.
    let edits = json!([]);
    let part =
        call(&session, "what_if", args(json!({"edits": edits, "method": "deterministic", "include": ["assumptions"]})));
    // The sample's single path is at the median rate, which needs the moderate spread now taken away.
    let error = part.unwrap_err();
    assert_eq!(error.code(), "assumption_not_entered");
    let mut back = after.clone();
    back["deterministic_rate"] = json!("Arithmetic");
    let set = json!({"op": "set_assumptions", "args": {"scenario": sample::SCENARIO, "assumptions": back}});
    let out =
        call(&session, "what_if", args(json!({"edits": [set], "method": "deterministic", "include": ["assumptions"]})))
            .unwrap();
    assert_eq!(out["assumptions"]["sources"], after["sources"], "the shape changed, not a figure");
}
