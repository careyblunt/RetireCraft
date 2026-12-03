//! A UK household through the core's run (docs/07 §7.1): the skeleton projects, and says in every
//! run that UK tax is not computed yet, so no result passes for a real one (AGENTS.md rule 15).

use retirecraft_core::model::account::Role;
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::rules::TAX_NOT_COMPUTED;
use serde_json::json;

use crate::fixture::{account, date, figures, person, plan, state_pension, workplace_pension};

#[test]
fn a_uk_household_projects_with_no_tax_and_says_tax_is_not_computed() {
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
    assert!(codes.contains(&"uk.entitlement_not_modelled"), "{codes:?}");
    assert!(codes.contains(&"uk.pension_rules_not_applied"), "{codes:?}");
    for period in &projection.periods {
        assert_eq!(period.taxes, 0.0, "{}", period.tax_year);
        assert!(
            period.tax_lines.iter().all(|l| l.label_key == TAX_NOT_COMPUTED && l.amount == 0.0),
            "every tax line is the not-computed line: {:?}",
            period.tax_lines
        );
    }
}
