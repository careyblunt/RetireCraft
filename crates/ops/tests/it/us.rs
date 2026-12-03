//! A US household prepared and projected through the registry (#79). Federal tax is worked out (#80); what is
//! still stubbed, such as state tax, the run must say so and never show as real (rule 15).

use retirecraft_core::model::household::Household;
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call};
use serde_json::json;

/// An invented household: one person in California with a traditional IRA, filing single.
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
        "jurisdiction": { "pack": "us", "region": "ca" }, "currency": "USD", "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
        "dependants": [], "accounts": [ira], "liabilities": [], "properties": [], "events": [], "entitlements": [],
        "sources": [], "scenarios": [scenario],
    }))
    .unwrap()
}

#[test]
fn a_us_household_projects_with_federal_tax_and_says_state_tax_is_not_computed_yet() {
    let session = Session::without_store();
    session.hold(household()).unwrap();
    let args = json!({ "household": "us-test", "scenario": "base", "method": "deterministic" });
    let out: Output = serde_json::from_value(call(&session, "project", args).unwrap()).unwrap();
    assert_eq!(out.pack, "us");
    assert!(out.periods.len() > 1);
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty()), "R18");
    // Withdrawals from a pre-tax IRA are taxed federally (#80); state tax is still a stub, and says so (rule 15).
    assert!(out.periods.iter().any(|p| p.taxes > 0.0));
    assert!(out.warnings.iter().any(|w| w.code == "us.state_tax_not_computed"), "{:?}", out.warnings);
}

#[test]
fn explain_year_carries_the_warnings_that_are_about_the_whole_run() {
    // `us.state_tax_not_computed` belongs to no one period, so it must reach every year's explanation (rule 15).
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
        assert!(codes.contains(&"us.state_tax_not_computed"), "{}: {codes:?}", period.tax_year);
        assert_eq!(out["pack_state_real"], json!(false));
    }
}
