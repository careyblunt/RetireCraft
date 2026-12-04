//! The UK pack through the registry (docs/07 §12.7, #74): a UK household can be chosen, prepared
//! and projected, and the result names what the pack does not compute (AGENTS.md rule 15).

use retirecraft_core::PackData;
use retirecraft_core::model::account::Role;
use retirecraft_core::model::household::{Entitlement, EntitlementPolicy, Household, JurisRef};
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call, sample};
use serde_json::json;

/// The flat sample, moved to Scotland under the UK pack: a workplace pension, an ISA, cash
/// savings and a State Pension forecast. Every figure is the sample's, invented.
fn uk_household() -> Household {
    let mut h = sample::household().unwrap();
    h.id = "uk-test".to_owned();
    h.jurisdiction = JurisRef { pack: "uk".to_owned(), region: Some("sct".to_owned()) };
    h.currency = "GBP".to_owned();
    for account in &mut h.accounts {
        let (kind, pack) = match account.role {
            Role::PreTaxPension => ("uk.dc_workplace", json!({ "relief": "relief_at_source" })),
            Role::TaxFreeWrapper => ("uk.isa", json!({})),
            _ => ("uk.cash", json!({})),
        };
        account.kind = kind.to_owned();
        account.pack = PackData(pack);
    }
    let owner = h.people[0].id.clone();
    h.entitlements = vec![Entitlement {
        id: "sp".to_owned(),
        owner,
        name: "State Pension".to_owned(),
        kind: "uk.state_pension".to_owned(),
        pack: PackData(json!({ "basis": "forecast", "weekly_forecast": 200.0 })),
    }];
    let pension: Vec<String> =
        h.accounts.iter().filter(|a| a.role == Role::PreTaxPension).map(|a| a.id.clone()).collect();
    for scenario in &mut h.scenarios {
        scenario.pack = PackData::default();
        scenario.entitlements =
            [("sp".to_owned(), EntitlementPolicy { pack: PackData(json!({ "uprating": "prices" })) })]
                .into_iter()
                .collect();
        for (id, policy) in &mut scenario.accounts {
            if pension.contains(id) {
                policy.pack = PackData(json!({ "access_method": "drawdown" }));
            }
        }
    }
    h
}

#[test]
fn a_uk_household_projects_through_ops_and_names_what_is_not_computed() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let args = json!({ "household": "uk-test", "scenario": sample::SCENARIO, "method": "deterministic" });
    let out: Output = serde_json::from_value(call(&session, "project", args).unwrap()).unwrap();
    assert_eq!(out.pack, "uk");
    assert!(!out.periods.is_empty());
    // Income tax and capital gains tax are computed; this household has no general investment
    // account, whose income is the one thing left to name.
    assert!(!out.warnings.iter().any(|w| w.code == "uk.tax_not_computed"), "{:?}", out.warnings);
    assert!(out.periods.iter().all(|p| p.label.contains('/')), "UK tax years read 2026/27");
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty()));
}

#[test]
fn explain_year_for_the_uk_starts_a_tax_year_in_april_and_its_lines_add_up_to_its_tax() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let table: Output = serde_json::from_value(
        call(
            &session,
            "project",
            json!({ "household": "uk-test", "scenario": sample::SCENARIO, "method": "deterministic", "real": false }),
        )
        .unwrap(),
    )
    .unwrap();
    // The first period may be a stub from the plan's start; a later one is a whole tax year.
    // The sample earns pay above the personal allowance, so some whole tax years owe tax and have lines to add up.
    let taxed: Vec<_> = table.periods.iter().skip(1).filter(|p| p.taxes > 0.0).collect();
    assert!(!taxed.is_empty(), "a tax year with tax to explain");
    for period in taxed.into_iter().take(4) {
        let args =
            json!({ "household": "uk-test", "scenario": sample::SCENARIO, "tax_year": period.tax_year, "real": false });
        let out = call(&session, "explain_year", args).unwrap();
        assert_eq!(out["tax_year"]["tax_year"], json!(period.tax_year));
        assert_eq!(out["tax_year"]["label"], json!(period.label));
        assert!(period.label.contains('/'), "{}", period.label);
        let start = out["start"].as_str().unwrap();
        assert_eq!(start, format!("{}-04", period.tax_year), "a UK tax year starts in April");
        let lines = out["tax"]["lines"].as_array().unwrap();
        assert!(!lines.is_empty(), "tax of {} is explained by lines", period.tax_year);
        let sum: f64 = lines.iter().map(|l| l["amount"].as_f64().unwrap()).sum();
        let total = out["tax"]["total"].as_f64().unwrap();
        assert!((sum - total).abs() <= 0.005 * (lines.len() as f64 + 1.0), "{sum} vs {total}");
    }
}

/// A milestone's label comes as its key, its arguments and the English text (#102): the date is an argument and in
/// the text as ISO, and never in the key.
#[test]
fn a_milestone_label_is_listed_as_key_arguments_and_english_text() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let args = json!({ "household": "uk-test", "scenario": sample::SCENARIO });
    let listed = call(&session, "list_milestones", args).unwrap();
    let spa = listed["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["code"] == "uk.state_pension_age")
        .unwrap_or_else(|| panic!("{listed}"))
        .clone();
    let label = &spa["label"];
    let date = &label["args"]["date"]["Date"];
    let part = |name: &str| date[name].as_u64().unwrap();
    let iso = format!("{:04}-{:02}-{:02}", part("year"), part("month"), part("day"));
    assert!(label["key"].as_str().unwrap().contains("{date}"), "{label}");
    assert!(!label["key"].as_str().unwrap().contains(&iso), "{label}");
    assert!(label["text"].as_str().unwrap().contains(&iso), "{label}");
    assert!(!label["text"].as_str().unwrap().contains('{'), "{label}");
}

fn england() -> Session {
    let session = Session::without_store();
    session.hold(sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap()).unwrap();
    session
}

fn new_entitlements() -> [serde_json::Value; 2] {
    [
        json!({"id": "sp-extra", "owner": "ellis", "name": "Extra State Pension", "kind": "uk.state_pension",
               "pack": {"basis": "forecast", "weekly_forecast": 100.0}}),
        json!({"id": "db-extra", "owner": "ellis", "name": "Scheme pension", "kind": "uk.defined_benefit",
               "pack": {"annual_pension": 6000.0, "normal_pension_age": 65, "revaluation": "prices",
                        "indexation": "prices"}}),
    ]
}

#[test]
fn adding_uk_entitlements_with_a_policy_gives_every_scenario_that_policy() {
    let session = england();
    let id = sample::UK_ENGLAND_COUPLE;
    let [sp, db] = new_entitlements();
    let policies = [json!({"pack": {"uprating": "prices"}}), json!({"pack": {"lump_sum": "none"}})];
    for (entitlement, policy) in [sp, db].into_iter().zip(policies.clone()) {
        let args = json!({"household": id, "entitlement": entitlement, "policy": policy});
        call(&session, "add_entitlement", args).unwrap_or_else(|e| panic!("{e}"));
    }
    let held = session.household(id).unwrap();
    assert!(!held.scenarios.is_empty());
    for scenario in &held.scenarios {
        for (entitlement, policy) in ["sp-extra", "db-extra"].into_iter().zip(&policies) {
            let given = scenario.entitlements.get(entitlement).unwrap();
            assert_eq!(given.pack.0, policy["pack"], "{} {entitlement}", scenario.id);
        }
    }
}

#[test]
fn adding_a_uk_entitlement_without_a_policy_is_refused_naming_the_missing_field() {
    let session = england();
    let [sp, db] = new_entitlements();
    for (entitlement, field) in [(sp, "uprating"), (db, "lump_sum")] {
        let args = json!({"household": sample::UK_ENGLAND_COUPLE, "entitlement": entitlement});
        let error = call(&session, "add_entitlement", args).unwrap_err().to_string();
        assert!(error.contains(field), "{error}");
    }
}

#[test]
fn an_entitlement_policy_with_an_unknown_field_is_refused() {
    let session = england();
    let [sp, _] = new_entitlements();
    let policy = json!({"pack": {"uprating": "prices"}, "claim_age": 67});
    let args = json!({"household": sample::UK_ENGLAND_COUPLE, "entitlement": sp, "policy": policy});
    let error = call(&session, "add_entitlement", args).unwrap_err().to_string();
    assert!(error.contains("claim_age"), "{error}");
}
