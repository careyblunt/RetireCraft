//! A UK household through the core's run (docs/07 §7.1): it projects, and says in every run what
//! UK tax is not computed yet, so no result passes for a real one (AGENTS.md rule 15).

use retirecraft_core::PackData;
use retirecraft_core::model::account::{OneTimeContribution, Role};
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{GrowthRule, StreamBoundary};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_juris_uk::UkPack;
use serde_json::json;

use crate::fixture::{account, date, figures, person, plan, state_pension, workplace_pension};

#[test]
fn a_uk_household_projects_and_says_what_is_not_computed() {
    let pack = UkPack::new();
    let mut p = plan(Some("sct"), vec![person("a", date(1966, 5, 15))]);
    p.accounts.push(workplace_pension("dc", "a"));
    p.accounts.push(account("isa", "a", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({})));
    p.entitlements.push(state_pension("a"));
    let run = prepare_run(&p, &pack, &figures(&pack), &PriceLevel::Constant(0.02)).unwrap();
    let projection = simulate(&run, &FixedReturns::new(StrategyRates::default()), 0);

    assert!(!projection.periods.is_empty());
    let codes: Vec<&str> = projection.warnings.iter().map(|w| w.code).collect();
    assert!(codes.contains(&"uk.tax_not_computed"), "{codes:?}");
    // Income tax is computed (#75); capital gains tax is not yet.
    let not_computed = projection.warnings.iter().find(|w| w.code == "uk.tax_not_computed").map(|w| &w.data);
    assert_eq!(not_computed, Some(&json!({ "not_computed": ["capital_gains_tax"] })));
    assert!(codes.contains(&"uk.scottish_bands_not_published"), "{codes:?}");
    assert!(codes.contains(&"uk.entitlement_not_modelled"), "{codes:?}");
    // The pension rules are applied (#76); only an annuity purchase would be named.
    assert!(!codes.contains(&"uk.pension_rules_not_applied"), "{codes:?}");
    assert!(!codes.contains(&"uk.thresholds_held_after_freeze"), "{codes:?}");
}

/// Each assumption the skeleton makes for the user is named in the run (R18; AGENTS.md rule 15):
/// contributions credited with no ISA or Lifetime ISA rules, and thresholds held after the freeze.
#[test]
fn a_contribution_and_a_held_freeze_are_each_named_in_the_run() {
    let pack = UkPack::new();
    let mut p = plan(Some("eng"), vec![person("a", date(1980, 5, 15))]);
    let mut lisa = account("lisa", "a", "uk.lifetime_isa", Role::TaxFreeWrapper, json!({}), json!({}));
    lisa.policy.one_time.push(OneTimeContribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        amount: 4000.0,
        growth: GrowthRule::None,
        date: StreamBoundary::PlanStart,
    });
    p.accounts.push(lisa);
    let codes = |p: &retirecraft_core::model::plan::Plan| {
        let run = prepare_run(p, &pack, &figures(&pack), &PriceLevel::Constant(0.02)).unwrap();
        simulate(&run, &FixedReturns::new(StrategyRates::default()), 0)
            .warnings
            .iter()
            .map(|w| w.code)
            .collect::<Vec<_>>()
    };
    let before = codes(&p);
    assert!(before.contains(&"uk.contribution_rules_not_applied"), "{before:?}");
    assert!(!before.contains(&"uk.thresholds_held_after_freeze"), "{before:?}");
    p.pack = PackData(json!({ "after_freeze": "held" }));
    let after = codes(&p);
    assert!(after.contains(&"uk.thresholds_held_after_freeze"), "{after:?}");
}
