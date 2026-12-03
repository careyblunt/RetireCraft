//! What `validate` refuses (docs/07 R2, §5.6): every problem with its path, never ignored.

use retirecraft_core::Jurisdiction;
use retirecraft_juris_us::UsPack;
use serde_json::json;

use crate::support::{account, figures, household, person, plan, single};

fn issues(region: Option<&str>, accounts: Vec<serde_json::Value>) -> Vec<retirecraft_core::Issue> {
    let household = household(&[person("ann", (1965, 2, 14))], region, accounts, single());
    UsPack::new().validate(&plan(&household), &figures())
}

fn has(found: &[retirecraft_core::Issue], code: &str, path: &str) -> bool {
    found.iter().any(|i| i.code == code && i.path == path)
}

#[test]
fn a_household_names_a_state_the_pack_lists() {
    // us.md §17.2: the verified set plus `other`.
    assert!(has(&issues(None, Vec::new()), "us.region_missing", "jurisdiction.region"));
    assert!(has(&issues(Some("zz"), Vec::new()), "us.unknown_region", "jurisdiction.region"));
    assert!(issues(Some("other"), Vec::new()).is_empty());
    assert!(UsPack::new().regions().iter().all(|r| !r.label_key.is_empty()));
}

#[test]
fn account_facts_are_checked_against_the_kind_s_schema() {
    let found = issues(
        Some("ny"),
        vec![
            account("a", "ann", "us.trad_ira", "PreTaxPension", 1.0, json!({ "prior_year_end_balanse": 5 })),
            account("b", "ann", "us.roth_ira", "TaxFreeWrapper", 1.0, json!({ "contribution_basis": -1 })),
            account("c", "ann", "us.hsa", "HealthWrapper", 1.0, json!({ "coverage": "everyone" })),
            account("d", "ann", "us.taxable", "Cash", 1.0, json!({})),
            account("e", "ann", "us.crypto", "Taxable", 1.0, json!({})),
        ],
    );
    assert!(has(&found, "us.unknown_field", "accounts[0].account.pack.prior_year_end_balanse"), "{found:?}");
    assert!(has(&found, "us.out_of_range", "accounts[1].account.pack.contribution_basis"), "{found:?}");
    assert!(has(&found, "us.unknown_choice", "accounts[2].account.pack.coverage"), "{found:?}");
    assert!(has(&found, "us.wrong_role", "accounts[3].account.role"), "{found:?}");
    assert!(has(&found, "us.unknown_kind", "accounts[4].account.kind"), "{found:?}");

    let fine = issues(
        Some("ny"),
        vec![
            account("a", "ann", "us.trad_ira", "PreTaxPension", 1.0, json!({ "prior_year_end_balance": 5 })),
            account("b", "ann", "us.roth_ira", "TaxFreeWrapper", 1.0, json!({ "contribution_basis": 1 })),
            account("c", "ann", "us.hsa", "HealthWrapper", 1.0, json!({ "coverage": "family" })),
        ],
    );
    assert!(fine.is_empty(), "{fine:?}");
}

#[test]
fn every_schema_field_has_english_help() {
    // R14, docs/07 §11.3 (#56): every field carries help the forms show.
    let pack = UsPack::new();
    let sets = pack
        .kinds()
        .iter()
        .flat_map(|k| [&k.fields, &k.policy_fields])
        .chain(pack.entitlement_kinds().iter().flat_map(|e| [&e.fields, &e.policy_fields]))
        .chain([pack.person_fields(), pack.scenario_fields()]);
    for set in sets {
        assert!(set.fields.iter().all(|f| f.help_key.is_some_and(|h| !h.is_empty())), "{set:?}");
    }
}

/// The targets and conversion pairs the pack gives without a plan are the ones a prepared run's rules give (#106).
#[test]
fn the_targets_and_conversion_pairs_without_a_plan_are_the_prepared_rules_own() {
    use retirecraft_core::Rules;
    let household = household(&[person("ann", (1965, 2, 14))], Some("other"), Vec::new(), single());
    let p = plan(&household);
    let rules = crate::support::rules(&p);
    let pack = UsPack::new();
    let year = pack.fiscal_year().tax_year_of(p.start);
    assert_eq!(pack.targets(year), rules.targets());
    assert_eq!(pack.conversion_pairs(year), rules.conversions());
    assert!(!rules.targets().is_empty(), "the comparison is of something");
}
