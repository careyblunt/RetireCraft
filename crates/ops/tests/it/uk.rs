//! The UK pack through the registry (docs/07 §12.7, #74): a UK household can be chosen, prepared
//! and projected, and the result says UK tax is not computed yet (AGENTS.md rule 15).

use retirecraft_core::PackData;
use retirecraft_core::model::account::Role;
use retirecraft_core::model::household::{Entitlement, EntitlementPolicy, Household, JurisRef};
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call, packs, sample};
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
fn the_uk_pack_can_be_chosen() {
    assert!(packs::pack("uk").is_some_and(|p| p.regions().iter().any(|r| r.id == "sct")));
}

#[test]
fn a_uk_household_projects_through_ops_and_says_tax_is_not_computed() {
    let mut session = Session::without_store();
    session.hold(uk_household());
    let args = json!({ "household": "uk-test", "scenario": sample::SCENARIO, "method": "deterministic" });
    let out: Output = serde_json::from_value(call(&mut session, "project", args).unwrap()).unwrap();
    assert_eq!(out.pack, "uk");
    assert!(!out.periods.is_empty());
    assert!(out.periods.iter().all(|p| p.taxes == 0.0));
    assert!(out.warnings.iter().any(|w| w.code == "uk.tax_not_computed"), "{:?}", out.warnings);
    assert!(out.periods.iter().all(|p| p.label.contains('/')), "UK tax years read 2026/27");
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty()));
}
