//! A US household prepared and projected through the registry (#79). Federal tax is worked out (#80); what the
//! run can't work out, such as a state's tax with no rate entered, it must say so and never show as real (rule 15).

use retirecraft_core::model::household::Household;
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call};
use serde_json::json;

/// An invented household: one person in Ohio, whose state tax is at the user's rate and none is entered
/// (us.md §17.9), with a traditional IRA, filing single.
fn household() -> Household {
    let assumptions = json!({
        "inflation": 0.025,
        "returns": { "very_aggressive": 0.08, "aggressive": 0.07, "moderate": 0.055, "conservative": 0.04,
                     "very_conservative": 0.03 },
        "volatility": { "very_aggressive": 0.2, "aggressive": 0.16, "moderate": 0.11, "conservative": 0.07,
                        "very_conservative": 0.04 },
        "shape": "LogNormal", "deterministic_rate": "Median", "correlation": { "Uniform": 1.0 },
        "sweep_surplus_from": null, "reinvest_into": null, "survivor_expense_factor": 0.7,
    });
    let living = json!({
        "id": "living", "name": "Living costs", "owner": null, "direction": "Expense", "annual_amount": 20000.0,
        "start": "PlanStart", "end": "PlanEnd", "growth": { "Inflation": { "floor": null, "cap": null } },
        "survivor_percentage": null, "kind": "General", "character": "Earnings", "class": "Essential",
    });
    let ira = json!({
        "id": "ira", "owner": "ann", "name": "IRA", "kind": "us.trad_ira", "role": "PreTaxPension", "fee": 0.0,
        "allocation": "Moderate", "pack": {},
        "observations": [{ "as_of": { "year": 2026, "month": 1 }, "balance": 400000.0, "cost_basis": null,
                           "source": "Manual" }],
    });
    let scenario = json!({
        "id": "base", "name": "Base",
        "people": { "ann": { "retirement": { "year": 2026, "month": 1 }, "life_expectancy_age": 90 } },
        "accounts": { "ira": { "contributions": [], "one_time": [], "employer": null, "pack": {} } },
        "entitlements": {}, "streams": [living], "events": [], "event_overrides": {}, "assumptions": assumptions,
        "drawdown": "Proportional", "moves": [], "annuities": [], "conversions": [], "spending_rule": "None",
        "stress": [], "pack": { "filing_status": "single" }, "display": { "real": false },
    });
    serde_json::from_value(json!({
        "schema_version": 1, "id": "us-test", "name": "Test household", "sample": false,
        "jurisdiction": { "pack": "us", "region": "oh" }, "currency": "USD", "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
        "dependants": [], "accounts": [ira], "liabilities": [], "properties": [], "events": [], "entitlements": [],
        "sources": [], "scenarios": [scenario],
    }))
    .unwrap()
}

#[test]
fn a_us_household_projects_with_federal_tax_and_says_when_its_states_rate_is_not_entered() {
    let session = Session::without_store();
    session.hold(household()).unwrap();
    let args = json!({ "household": "us-test", "scenario": "base", "method": "deterministic" });
    let out: Output = serde_json::from_value(call(&session, "project", args).unwrap()).unwrap();
    assert_eq!(out.pack, "us");
    assert!(out.periods.len() > 1);
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty()), "R18");
    // Withdrawals from a pre-tax IRA are taxed federally (#80); with no state rate entered the state's tax is
    // nil, and the run says so (rule 15).
    assert!(out.periods.iter().any(|p| p.taxes > 0.0));
    assert!(out.warnings.iter().any(|w| w.code == "us.state_rate_not_entered"), "{:?}", out.warnings);
}

#[test]
fn explain_year_carries_the_warnings_that_are_about_the_whole_run() {
    // `us.state_rate_not_entered` belongs to no one period, so it must reach every year's explanation (rule 15).
    let session = Session::without_store();
    session.hold(household()).unwrap();
    let table: Output = serde_json::from_value(
        call(&session, "project", json!({"household": "us-test", "scenario": "base", "method": "deterministic"}))
            .unwrap(),
    )
    .unwrap();
    for period in table.periods.iter().step_by(9) {
        let args = json!({"household": "us-test", "scenario": "base", "tax_year": period.tax_year});
        let out = call(&session, "explain_year", args).unwrap();
        let codes: Vec<&str> = out["warnings"].as_array().unwrap().iter().filter_map(|w| w["code"].as_str()).collect();
        assert!(codes.contains(&"us.state_rate_not_entered"), "{}: {codes:?}", period.tax_year);
        assert_eq!(out["pack_state_real"], json!(false));
    }
}

/// The scopes of the targets `list_targets` gives (#106): the pack's per-person default with no plan, a single filer's
/// plan the same, and a household's own under joint filing (us.md §15.1).
#[test]
fn listed_targets_are_the_default_without_a_plan_and_the_household_s_under_joint_filing() {
    let session = Session::without_store();
    let single = household();
    let mut couple = household();
    couple.id = "us-couple".to_owned();
    couple.people.push(
        serde_json::from_value(json!({
            "id": "bob", "name": "Bob", "birth": { "year": 1962, "month": 3, "day": 2 }, "pack": {}
        }))
        .unwrap(),
    );
    let ann = couple.scenarios[0].people["ann"].clone();
    couple.scenarios[0].people.insert("bob".to_owned(), ann);
    couple.scenarios[0].pack = retirecraft_core::PackData(json!({ "filing_status": "married_filing_jointly" }));
    session.hold(single).unwrap();
    session.hold(couple).unwrap();

    let scopes = |args: serde_json::Value| -> Vec<String> {
        let listed = call(&session, "list_targets", args).unwrap();
        let targets = listed["targets"].as_array().unwrap().clone();
        assert!(!targets.is_empty(), "{listed}");
        targets.iter().map(|t| t["scope"].as_str().unwrap().to_owned()).collect()
    };
    let default = scopes(json!({ "pack": "us" }));
    assert!(default.iter().all(|s| s == "Person"), "{default:?}");
    let alone = scopes(json!({ "household": "us-test", "scenario": "base" }));
    assert_eq!(alone, default, "a single filer's plan keeps the default");
    let joint = scopes(json!({ "household": "us-couple", "scenario": "base" }));
    assert!(joint.iter().all(|s| s == "Household") && joint.len() == default.len(), "{joint:?}");

    // A scenario's list comes from its whole plan, so it names no tax year.
    let planned = call(&session, "list_targets", json!({ "household": "us-couple", "scenario": "base" })).unwrap();
    assert!(planned.get("tax_year").is_none(), "{planned}");
    // A plan that can't be prepared gives the code the other operations give.
    let missing = call(&session, "list_targets", json!({ "household": "us-couple", "scenario": "nope" })).unwrap_err();
    assert_eq!(missing.code(), "scenario_not_found");
    let pairs =
        call(&session, "list_conversion_pairs", json!({ "household": "us-couple", "scenario": "base" })).unwrap();
    assert_eq!(
        pairs["conversion_pairs"],
        call(&session, "list_conversion_pairs", json!({ "pack": "us" })).unwrap()["conversion_pairs"]
    );
}
