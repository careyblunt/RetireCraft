//! The amounts the statute fixes are figures like any other (docs/07 R4): a user's change to one
//! moves the result the way the law it stands for would (us.md §12.7, §13.1, §13.2).

use std::collections::BTreeMap;

use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{
    Character, IncomeBreakdown, Jurisdiction, PackData, PropertySale, PropertyUse, Rules, figures_timeline,
};
use retirecraft_juris_us::figures::{
    CAPITAL_LOSS_LIMIT, HOME_EXCLUSION_SINGLE, REVISION_2026, SS_ADJUSTED_BASE_SINGLE, SS_BASE_SINGLE,
};
use retirecraft_juris_us::{UsPack, UsRules};
use serde_json::json;

use crate::support::{ctx, household, person, plan, single};

/// The rules for one single filer in a state with no income tax, with the built-in 2026 figures
/// changed to `changes`: (figure, value).
fn rules_with(changes: &[(&str, f64)]) -> UsRules {
    let pack = UsPack::new();
    let figures: BTreeMap<&str, f64> = changes.iter().copied().collect();
    let flat = figures.iter().fold(json!({ "revisions": {} }), |mut year, (name, value)| {
        year[*name] = json!(value);
        year["revisions"][*name] = json!(REVISION_2026);
        year
    });
    let overrides = pack.figures().parse_overrides(&json!({ "years": { "2026": flat } }).to_string()).unwrap();
    let timeline = figures_timeline(pack.figures(), &overrides).unwrap().0;
    let plan = plan(&household(&[person("ann", (1960, 6, 15))], Some("tx"), Vec::new(), single()));
    pack.rules(&plan, &timeline, &PriceLevel::Constant(0.025)).unwrap()
}

fn income(parts: &[(Character, f64)]) -> IncomeBreakdown {
    let mut by_character = BTreeMap::new();
    for (character, amount) in parts {
        *by_character.entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person: BTreeMap::from([("ann".to_owned(), by_character)]) }
}

fn tax(rules: &UsRules, parts: &[(Character, f64)]) -> f64 {
    let alive = ["ann".to_owned()];
    let state = rules.initial_state();
    rules.tax(&ctx(2026, &alive, &state), &income(parts)).total
}

#[test]
fn a_higher_capital_loss_limit_lowers_the_tax_of_someone_with_a_large_loss() {
    let year = [(Character::PensionTaxable, 80_000.0), (Character::RealisedGain, -20_000.0)];
    let built_in = tax(&rules_with(&[]), &year);
    let raised = tax(&rules_with(&[(CAPITAL_LOSS_LIMIT, 10_000.0)]), &year);
    assert!(raised < built_in, "{raised} {built_in}");
}

#[test]
fn a_lower_base_amount_taxes_more_of_the_benefits() {
    let year = [(Character::StatePension, 20_000.0), (Character::PensionTaxable, 20_000.0)];
    let built_in = tax(&rules_with(&[]), &year);
    let lowered = tax(&rules_with(&[(SS_BASE_SINGLE, 10_000.0), (SS_ADJUSTED_BASE_SINGLE, 20_000.0)]), &year);
    assert!(lowered > built_in, "{lowered} {built_in}");
}

#[test]
fn a_higher_home_exclusion_leaves_less_of_the_gain_taxed() {
    let sale = PropertySale {
        property: "home".to_owned(),
        usage: PropertyUse::MainHome,
        owners: vec![("ann".to_owned(), 1.0)],
        share: 1.0,
        proceeds: 620_000.0,
        costs: 20_000.0,
        cost_basis: Some(100_000.0),
        pack: PackData(json!({})),
    };
    let taxed = |rules: &UsRules| {
        let alive = ["ann".to_owned()];
        let state = rules.initial_state();
        let parts = rules.property_sale(&ctx(2026, &alive, &state), &sale);
        parts.parts.iter().map(|(_, _, amount)| amount).sum::<f64>()
    };
    assert!(taxed(&rules_with(&[(HOME_EXCLUSION_SINGLE, 400_000.0)])) < taxed(&rules_with(&[])));
}
