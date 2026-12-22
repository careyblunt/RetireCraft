//! State income tax (us.md §17, #83): the framework (§17.2), the states with no tax on wages
//! (§17.3), Washington's capital gains tax (§17.3.1), the user-entered rate (§17.9), California
//! (§17.4), New York (§17.5), Pennsylvania (§17.6), Illinois (§17.7), Georgia (§17.10), North
//! Carolina (§17.11), New Jersey (§17.13) and Virginia (§17.14). Every expected amount is worked in
//! the test from the 2026 figures us.md gives, or is one of the worked examples in §17.5 (R21). The
//! tax a state adds is the difference between the tax in that state and in Texas, which has none
//! (§17.3).

use std::collections::BTreeMap;

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    AccountView, Character, ContributionRequest, IncomeBreakdown, Jurisdiction, PackData, PackState, PeriodCtx, Rules,
    TaxResult, YearMonth,
};
use retirecraft_juris_us::UsRules;
use retirecraft_juris_us::kinds::{ROTH_IRA, TRAD_401K, TRAD_IRA};
use retirecraft_juris_us::rules::{
    GA_2027_STEP_UNDETERMINED, Ledger, NC_RATE_AFTER_2026_UNSETTLED, NJ_BASIS_NOT_TRACKED, NJ_CONVERSION_EXCLUDED,
    NJ_EXCLUSION_STATUTE_UNREAD, PAY_TAX_NOT_MODELLED, STATE_RATE_NOT_ENTERED, STATE_RATE_SHARED,
    STATE_RATE_USER_ENTERED, STATE_TAX_NOT_COMPUTED, STUB_YEAR_PRORATED, UsState,
};
use retirecraft_juris_us::state_figures::CA_PHASEOUT_SINGLE;
use serde_json::json;

use crate::support::{Who, ctx, household, person, plan, rules, single};

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn rules_with(people: &[Who], pack: serde_json::Value, flags: &[(usize, serde_json::Value)]) -> UsRules {
    rules_living_in("ca", people, pack, flags)
}

/// [`rules_with`] for a household that lives in `region`: a field that applies only in some regions is read only for a
/// household in one of them (#626).
fn rules_living_in(
    region: &str,
    people: &[Who],
    pack: serde_json::Value,
    flags: &[(usize, serde_json::Value)],
) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    let mut h = household(&people, Some(region), Vec::new(), pack);
    for (i, facts) in flags {
        h.people[*i].pack = PackData(facts.clone());
    }
    rules(&plan(&h))
}

fn tax_in(rules: &UsRules, region: &str, year: i32, fraction: f64, income: &IncomeBreakdown) -> TaxResult {
    let alive: Vec<String> = income.by_person.keys().cloned().collect();
    let state = rules.initial_state();
    let ctx = PeriodCtx { region: Some(region), fraction, ..ctx(year, &alive, &state) };
    rules.tax(&ctx, income)
}

/// What the state adds to the federal tax for the same income.
fn state_tax(rules: &UsRules, region: &str, income: &IncomeBreakdown) -> f64 {
    tax_in(rules, region, 2026, 1.0, income).total - tax_in(rules, "tx", 2026, 1.0, income).total
}

fn single_ann() -> UsRules {
    rules_with(&[person("ann", (1980, 6, 15))], single(), &[])
}

fn line<'a>(result: &'a TaxResult, label: &str) -> Option<&'a retirecraft_core::TaxLine> {
    result.lines.iter().find(|l| l.label_key == label)
}

#[test]
fn the_states_with_no_tax_on_wages_or_retirement_income_add_nothing() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::Earnings, 60_000.0), ("ann", Character::PensionTaxable, 40_000.0)]);
    for region in ["ak", "fl", "nv", "sd", "tn", "tx", "wy"] {
        let result = tax_in(&rules, region, 2026, 1.0, &inc);
        assert!(state_tax(&rules, region, &inc).abs() < 1e-9, "{region}");
        assert!(result.lines.iter().any(|l| l.label_key.starts_with("No state income tax")), "{region}");
    }
}

#[test]
fn california_works_the_schedule_on_agi_less_the_standard_deduction_and_takes_the_exemption_credit() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::PensionTaxable, 100_000.0)]);
    // §17.4: T = 100,000 − 5,900 = 94,100. Schedule X: 1% × 11,456 = 114.56; 2% × 15,701 = 314.02;
    // 4% × 15,704 = 628.16; 6% × 16,637 = 998.22; 8% × 15,699 = 1,255.92; 9.3% × 18,903 = 1,757.979.
    // Sum 5,068.859, less the $158 personal credit = 4,910.859.
    assert!(near(state_tax(&rules, "ca", &inc), 4_910.859));
}

#[test]
fn a_california_joint_return_uses_schedule_y_the_joint_deduction_and_two_credits() {
    let two = [person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))];
    let rules = rules_with(&two, json!({ "filing_status": "married_filing_jointly" }), &[]);
    let inc = income(&[("ann", Character::PensionTaxable, 100_000.0), ("ben", Character::PensionTaxable, 100_000.0)]);
    // §17.4: T = 200,000 − 11,800 = 188,200. Schedule Y: 229.12 + 628.04 + 1,256.32 + 1,996.44 +
    // 2,511.84 + 9.3% × (188,200 − 150,394 = 37,806) = 3,515.958; sum 10,137.718; less 2 × 158.
    assert!(near(state_tax(&rules, "ca", &inc), 9_821.718));
}

#[test]
fn california_leaves_social_security_out_and_taxes_gains_as_ordinary_income() {
    let rules = single_ann();
    let pension = income(&[("ann", Character::PensionTaxable, 40_000.0)]);
    let with_benefits =
        income(&[("ann", Character::PensionTaxable, 40_000.0), ("ann", Character::StatePension, 30_000.0)]);
    // §17.4 [S67 Schedule CA line 6]: the benefits change federal tax, not California's.
    assert!(near(state_tax(&rules, "ca", &pension), state_tax(&rules, "ca", &with_benefits)));
    // §17.4 [S67 line 7a]: a gain is taxed as the same dollar of pension income would be.
    let gain = income(&[("ann", Character::RealisedGain, 40_000.0)]);
    assert!(near(state_tax(&rules, "ca", &pension), state_tax(&rules, "ca", &gain)));
}

#[test]
fn california_adds_one_percent_over_a_million_and_loses_the_credit_at_high_income() {
    let rules = single_ann();
    let result = tax_in(&rules, "ca", 2026, 1.0, &income(&[("ann", Character::Earnings, 1_200_000.0)]));
    // §17.4: T = 1,200,000 − 5,900 = 1,194,100; 1% × (1,194,100 − 1,000,000) = 1,941.
    let bhst = line(&result, "California Behavioral Health Services Tax").map(|l| l.amount);
    assert!(bhst.is_some_and(|b| near(b, 1_941.0)), "{bhst:?}");
    // AGI is far over the phase-out (it ends about $66,000 past the start): no credit is left.
    assert!(line(&result, "California exemption credits").is_none());
}

#[test]
fn california_reduces_each_credit_by_six_dollars_for_each_2500_over_the_start() {
    let rules = single_ann();
    // §17.4, §9 Q29: the 2026 start is the 2025 one ($252,203) indexed by the pack's rule, so it is
    // not below it.
    let start = rules.figures_for(2026).map_or(0.0, |y| y.get(CA_PHASEOUT_SINGLE));
    assert!(start > 252_203.0, "{start}");
    let result = tax_in(&rules, "ca", 2026, 1.0, &income(&[("ann", Character::Earnings, 270_000.0)]));
    // [S67 AGI Limitation Worksheet]: each credit loses 6 for each 2,500 of AGI over the start.
    let expected = -(158.0 - 6.0 * (270_000.0 - start) / 2_500.0);
    let credit = line(&result, "California exemption credits").map(|l| l.amount);
    assert!(credit.is_some_and(|c| near(c, expected)), "{credit:?} {expected}");
}

#[test]
fn a_california_senior_gets_a_second_credit() {
    let old = rules_with(&[person("ann", (1955, 6, 15))], single(), &[]);
    let young = single_ann();
    let inc = income(&[("ann", Character::PensionTaxable, 100_000.0)]);
    // §17.4: the senior credit is $158 more (inferred at the personal amount, §9 Q39).
    assert!(near(state_tax(&young, "ca", &inc) - state_tax(&old, "ca", &inc), 158.0));
}

#[test]
fn new_york_matches_the_worked_examples_in_the_spec() {
    // §17.5, worked examples, 2026. Joint, A = 150,000: T = 150,000 − 16,050 = 133,950; the table
    // tax is $1,174 + 5.40% × 106,050 = 6,900.70; the supplemental tax is 333 × 42,350 ÷ 50,000 =
    // 282.05; total 7,182.75.
    let two = [person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))];
    let joint = rules_with(&two, json!({ "filing_status": "married_filing_jointly" }), &[]);
    let inc = income(&[("ann", Character::Earnings, 75_000.0), ("ben", Character::Earnings, 75_000.0)]);
    assert!(near(state_tax(&joint, "ny", &inc), 7_182.75));
    // Single, A = 120,000: T = 120,000 − 8,000 = 112,000; table tax $4,191 + 5.90% × 31,350 =
    // 6,040.65; supplemental 567 × 12,350 ÷ 50,000 = 140.05; total 6,180.70.
    let single = single_ann();
    let inc = income(&[("ann", Character::Earnings, 120_000.0)]);
    assert!(near(state_tax(&single, "ny", &inc), 6_180.70));
}

#[test]
fn above_25_million_new_york_taxes_all_of_taxable_income_at_the_top_rate() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::Earnings, 30_000_000.0)]);
    // §17.5 [S68 (d-5)(3)(B)]: T = 30,000,000 − 8,000; 10.9% of it.
    assert!(near(state_tax(&rules, "ny", &inc), 0.109 * 29_992_000.0));
}

#[test]
fn new_york_from_2027_uses_the_lower_rates_and_the_2027_supplemental_figures() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::Earnings, 108_000.0)]);
    let ny = tax_in(&rules, "ny", 2027, 1.0, &inc).total - tax_in(&rules, "tx", 2027, 1.0, &inc).total;
    // §17.5 [S68 (d-6)]: A = 108,000, T = 100,000. The statute's 2027 bases are $323, $461, $572 and
    // $4,110 (each built from the one before, rounded); 5.8% applies over $80,650:
    // 4,110 + 5.8% × 19,350 = 5,232.30. Supplemental: row 1, 568 × 350 ÷ 50,000 = 3.976.
    assert!(near(ny, 5_232.30 + 3.976), "{ny}");
}

#[test]
fn new_york_leaves_out_20000_of_each_persons_pension_from_59_and_a_half() {
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let young = single_ann();
    let inc = income(&[("ann", Character::PensionTaxable, 50_000.0)]);
    // §17.5 [S69 §612(c)(3-a)]: NY AGI 50,000 − 20,000 = 30,000; T = 30,000 − 8,000 = 22,000. Bases
    // $332, $473 and $586 at 13,900; 586 + 5.4% × 8,100 = 1,023.40.
    assert!(near(state_tax(&old, "ny", &inc), 1_023.40));
    // Under 59½ nothing is left out: T = 42,000; 586 + 5.4% × 28,100 = 2,103.40.
    assert!(near(state_tax(&young, "ny", &inc), 2_103.40));
}

#[test]
fn new_york_applies_the_exclusion_to_each_spouse_separately() {
    let two = [person("ann", (1960, 6, 15)), person("ben", (1961, 2, 3))];
    let rules = rules_with(&two, json!({ "filing_status": "married_filing_jointly" }), &[]);
    let one_each =
        income(&[("ann", Character::PensionTaxable, 20_000.0), ("ben", Character::PensionTaxable, 20_000.0)]);
    let all_ann = income(&[("ann", Character::PensionTaxable, 40_000.0)]);
    // §17.5: neither spouse can use the other's unused part, so $40,000 earned by one is excluded to
    // $20,000 only, and the same total split in two is excluded in full (T = 0, no tax).
    assert!(state_tax(&rules, "ny", &one_each).abs() < 1e-9);
    assert!(state_tax(&rules, "ny", &all_ann) > 0.0);
}

#[test]
fn new_york_subtracts_a_government_pension_in_full_when_the_person_says_they_receive_one() {
    let with_flag =
        rules_with(&[person("ann", (1960, 6, 15))], single(), &[(0, json!({ "government_pension": true }))]);
    let without = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let inc = income(&[("ann", Character::DefinedBenefit, 30_000.0)]);
    // §17.5 [S69 §612(c)(3)]: all of it is subtracted, so there is no New York tax.
    assert!(state_tax(&with_flag, "ny", &inc).abs() < 1e-9);
    // Without the fact it is a private pension: 30,000 − 20,000 − 8,000 = 2,000 at 3.9%.
    assert!(near(state_tax(&without, "ny", &inc), 78.0));
}

#[test]
fn new_york_counts_a_roth_conversion_after_59_and_a_half_toward_the_exclusion() {
    let rules = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    // A conversion is `PensionTaxable` (us.md §5.4), the same as a withdrawal (§9 Q56).
    let converted = income(&[("ann", Character::PensionTaxable, 28_000.0)]);
    assert!(state_tax(&rules, "ny", &converted).abs() < 1e-9, "20,000 left out, 8,000 of standard deduction");
}

#[test]
fn washington_taxes_gains_above_the_deduction_and_nothing_else() {
    let rules = single_ann();
    let wages = income(&[("ann", Character::Earnings, 100_000.0), ("ann", Character::PensionTaxable, 50_000.0)]);
    assert!(state_tax(&rules, "wa", &wages).abs() < 1e-9, "§17.3.1: no tax on wages or retirement income");
    // §17.3.1 [S80 RCW 82.87.040; S81]: 7% × (400,000 − 290,000).
    let gains = income(&[("ann", Character::RealisedGain, 400_000.0)]);
    assert!(near(state_tax(&rules, "wa", &gains), 7_700.0));
    // Over $1,000,000: 7% × (1,200,000 − 290,000) = 63,700, plus 2.9% × 200,000 = 5,800.
    let large = income(&[("ann", Character::RealisedGain, 1_200_000.0)]);
    assert!(near(state_tax(&rules, "wa", &large), 69_500.0));
    // A sale of property is not taxed (RCW 82.87.050).
    let home = income(&[("ann", Character::PropertyGain, 400_000.0)]);
    assert!(state_tax(&rules, "wa", &home).abs() < 1e-9);
}

#[test]
fn spouses_share_one_washington_deduction_where_two_single_filers_each_have_one() {
    let two = [person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))];
    let married = rules_with(&two, json!({ "filing_status": "married_filing_jointly" }), &[]);
    let apart = rules_with(&two, json!({ "filing_status": "single" }), &[]);
    let inc = income(&[("ann", Character::RealisedGain, 300_000.0), ("ben", Character::RealisedGain, 300_000.0)]);
    // §17.3.1 [S80 RCW 82.87.060]: together 7% × (600,000 − 290,000) = 21,700.
    assert!(near(state_tax(&married, "wa", &inc), 21_700.0));
    // Apart, each: 7% × (300,000 − 290,000) = 700.
    assert!(near(state_tax(&apart, "wa", &inc), 1_400.0));
}

#[test]
fn a_state_on_the_users_rate_charges_it_on_agi_less_taxable_social_security() {
    let pack = json!({ "filing_status": "single", "state_income_tax_rate": 0.04 });
    let rules = rules_living_in("oh", &[person("ann", (1960, 6, 15))], pack, &[]);
    let pension = income(&[("ann", Character::PensionTaxable, 60_000.0)]);
    // §17.9, §9 Q33: 4% × 60,000.
    assert!(near(state_tax(&rules, "oh", &pension), 2_400.0));
    // Social Security does not raise the base.
    let with_benefits =
        income(&[("ann", Character::PensionTaxable, 60_000.0), ("ann", Character::StatePension, 30_000.0)]);
    assert!(near(state_tax(&rules, "other", &with_benefits), 2_400.0));
    let result = tax_in(&rules, "oh", 2026, 1.0, &pension);
    assert!(line(&result, "State tax at the rate you entered").is_some());
}

#[test]
fn a_state_on_the_users_rate_with_no_rate_entered_charges_nothing_and_says_so() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::PensionTaxable, 60_000.0)]);
    assert!(state_tax(&rules, "oh", &inc).abs() < 1e-9);
    let codes = |rules: &UsRules| rules.entitlement_streams().warnings.into_iter().map(|w| w.code).collect::<Vec<_>>();
    // The household starts in `ca`: no user rate is in play and nothing is said about one.
    assert!(!codes(&rules).contains(&STATE_RATE_USER_ENTERED));

    let mut h = household(&[person("ann", (1980, 6, 15))], Some("oh"), Vec::new(), single());
    let codes_oh = codes(&rules_for_household(&h));
    assert!(codes_oh.contains(&STATE_RATE_USER_ENTERED) && codes_oh.contains(&STATE_RATE_NOT_ENTERED), "{codes_oh:?}");
    assert!(!codes_oh.contains(&STATE_RATE_SHARED));

    h.scenarios[0].pack = PackData(json!({ "filing_status": "single", "state_income_tax_rate": 0.03 }));
    let codes_rate = codes(&rules_for_household(&h));
    assert!(codes_rate.contains(&STATE_RATE_USER_ENTERED) && !codes_rate.contains(&STATE_RATE_NOT_ENTERED));
}

fn rules_for_household(h: &retirecraft_core::model::household::Household) -> UsRules {
    rules(&plan(h))
}

#[test]
fn a_move_to_a_second_state_on_the_users_rate_says_one_rate_is_used_for_both() {
    let mut h = household(&[person("ann", (1980, 6, 15))], Some("oh"), Vec::new(), single());
    h.scenarios[0].moves =
        serde_json::from_value(json!([{ "from": { "Date": { "year": 2030, "month": 1 } }, "region": "other" }]))
            .unwrap();
    let codes: Vec<_> = rules_for_household(&h).entitlement_streams().warnings.into_iter().map(|w| w.code).collect();
    assert!(codes.contains(&STATE_RATE_SHARED), "{codes:?}");
}

#[test]
fn every_listed_state_is_computed_so_none_is_named_as_not_computed_even_after_a_move() {
    // us.md §17.1, §17.2: the verified set is computed in full, so a plan that starts in, or moves
    // to, any listed region never says its tax is not computed.
    let pack = json!({ "filing_status": "single", "state_income_tax_rate": 0.03 });
    for region in retirecraft_juris_us::kinds::region_specs() {
        let mut h = household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), pack.clone());
        h.scenarios[0].moves =
            serde_json::from_value(json!([{ "from": { "Date": { "year": 2030, "month": 1 } }, "region": region.id }]))
                .unwrap();
        let warnings = rules_for_household(&h).entitlement_streams().warnings;
        assert!(warnings.iter().all(|w| w.code != STATE_TAX_NOT_COMPUTED), "{}: {warnings:?}", region.id);
    }
}

#[test]
fn a_code_the_pack_does_not_list_is_not_computed_and_never_taxed_at_the_users_rate() {
    use retirecraft_juris_us::state::Treatment;
    // us.md §17.2, rule 15: `prepare` refuses an unlisted region, and a period that still reached
    // the tax with one adds no state tax and no line, rather than charging the user's rate.
    assert_eq!(Treatment::of("zz"), Treatment::Unlisted);
    let pack = json!({ "filing_status": "single", "state_income_tax_rate": 0.04 });
    let rules = rules_with(&[person("ann", (1980, 6, 15))], pack, &[]);
    let inc = income(&[("ann", Character::PensionTaxable, 60_000.0)]);
    assert!(state_tax(&rules, "zz", &inc).abs() < 1e-9);
    let h = household(&[person("ann", (1980, 6, 15))], Some("zz"), Vec::new(), single());
    assert!(
        retirecraft_juris_us::UsPack::new()
            .validate(&plan(&h), &crate::support::figures())
            .iter()
            .any(|i| i.code == "us.unknown_region")
    );
}

#[test]
fn a_stub_year_scales_the_state_deduction_and_bands_with_the_federal_ones() {
    let mut h = household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), single());
    h.as_of = retirecraft_core::YearMonth { year: 2026, month: 7 };
    let rules = rules_for_household(&h);
    let half = income(&[("ann", Character::PensionTaxable, 50_000.0)]);
    let stub = tax_in(&rules, "ca", 2026, 0.5, &half).total - tax_in(&rules, "tx", 2026, 0.5, &half).total;
    // §3.8, §17.2: half a year's income is taxed as half of the year's tax on twice as much:
    // 100,000 a year is 4,910.859, so 2,455.4295.
    assert!(near(stub, 2_455.429_5), "{stub}");
    assert!(rules.entitlement_streams().warnings.iter().any(|w| w.code == STUB_YEAR_PRORATED));
}

#[test]
fn the_margin_counts_the_state_tax_and_the_next_edge_of_either() {
    let rules = single_ann();
    let inc = income(&[("ann", Character::PensionTaxable, 100_000.0)]);
    let ca = tax_in(&rules, "ca", 2026, 1.0, &inc);
    let tx = tax_in(&rules, "tx", 2026, 1.0, &inc);
    let (with, without) = (ca.margins.get("ann"), tx.margins.get("ann"));
    // §3.8 "Margins": federal taxable income is 100,000 − 16,100 = 83,900, in the 22% band, which
    // ends at 105,700 (21,800 on); California's 9.3% band runs to 384,109, much further.
    assert!(with.zip(without).is_some_and(|(w, wo)| near(w.marginal_rate, wo.marginal_rate + 0.093)), "{with:?}");
    assert!(with.is_some_and(|w| w.next_threshold.is_some_and(|t| near(t, 21_800.0))), "{with:?}");
}

#[test]
fn a_new_york_margin_sees_the_exclusion_end_and_the_state_band_edge() {
    let rules = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    // §17.5: wages 30,000 and a pension of 10,000 at 66. New York leaves the pension out, up to
    // 20,000, so the next 10,000 of pension income is taxed only federally, and New York's rate
    // starts at that point.
    let inc = income(&[("ann", Character::Earnings, 30_000.0), ("ann", Character::PensionTaxable, 10_000.0)]);
    let ny = tax_in(&rules, "ny", 2026, 1.0, &inc);
    let tx = tax_in(&rules, "tx", 2026, 1.0, &inc);
    let (a, b) = (ny.margins.get("ann"), tx.margins.get("ann"));
    assert!(a.zip(b).is_some_and(|(a, b)| near(a.marginal_rate, b.marginal_rate)), "{a:?} {b:?}");
    assert!(a.is_some_and(|m| m.next_threshold.is_some_and(|t| near(t, 10_000.0))), "{a:?}");

    // Past the cap: pension 40,000 at 66. Federal taxable income is 40,000 − 16,100 − 2,050 − 6,000 =
    // 15,850, in the 12% band. NY AGI is 20,000, taxable income 12,000, in the 5.15% band that ends
    // at 13,900: 1,900 on.
    let inc = income(&[("ann", Character::PensionTaxable, 40_000.0)]);
    let ny = tax_in(&rules, "ny", 2026, 1.0, &inc);
    let m = ny.margins.get("ann");
    assert!(m.is_some_and(|m| near(m.marginal_rate, 0.12 + 0.0515)), "{m:?}");
    assert!(m.is_some_and(|m| m.next_threshold.is_some_and(|t| near(t, 1_900.0))), "{m:?}");
}

#[test]
fn the_margin_with_state_tax_is_the_slope_of_the_tax_and_changes_at_the_threshold_it_names() {
    // §3.8 "Margins": for incomes across California's and New York's edges, the marginal rate is the
    // change in total tax for a small rise in pension income, and the threshold is where it changes.
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let young = single_ann();
    let cases = [
        ("ca", &old, 5_000.0, 0.0),
        ("ny", &old, 5_000.0, 0.0),
        ("ca", &old, 25_000.0, 0.0),
        ("ny", &old, 30_000.0, 20_000.0),
        ("ca", &old, 60_000.0, 40_000.0),
        ("ny", &old, 60_000.0, 40_000.0),
        ("ca", &old, 120_000.0, 0.0),
        ("ny", &old, 120_000.0, 0.0),
        ("ca", &old, 300_000.0, 0.0),
        ("ny", &old, 300_000.0, 0.0),
        ("ny", &young, 5_000.0, 0.0),
        ("ca", &young, 5_000.0, 0.0),
        ("ca", &young, 20_000.0, 0.0),
    ];
    for (region, rules, pension, wages) in cases {
        let total = |pension: f64| {
            let inc = income(&[("ann", Character::PensionTaxable, pension), ("ann", Character::Earnings, wages)]);
            tax_in(rules, region, 2026, 1.0, &inc)
        };
        let now = total(pension);
        let Some(margin) = now.margins.get("ann").copied() else { panic!("no margin") };
        let slope = |from: f64| (total(pension + from + 0.01).total - total(pension + from).total) / 0.01;
        assert!((slope(0.0) - margin.marginal_rate).abs() < 1e-6, "{region} {pension} {wages}: {margin:?}");
        if let Some(next) = margin.next_threshold {
            // Just before the threshold the rate is the same; just after it is not.
            assert!((slope(next - 0.5) - margin.marginal_rate).abs() < 1e-6, "{region} {pension}: before {next}");
            assert!((slope(next + 0.5) - margin.marginal_rate).abs() > 1e-6, "{region} {pension}: after {next}");
        }
    }
    // Where the state tax starts, which the margin must see. New York, 46, pension 5,000: the 8,000
    // standard deduction is 3,000 on. California, 66, pension 25,000: taxable income is 19,100 and
    // the schedule's tax, 114.56 + 2% × 7,644 = 267.44, is under the two credits of 158 until it
    // reaches 316, 48.56 ÷ 2% = 2,428 on.
    let at = |region: &str, rules: &UsRules, pension: f64| {
        let inc = income(&[("ann", Character::PensionTaxable, pension)]);
        tax_in(rules, region, 2026, 1.0, &inc).margins.get("ann").and_then(|m| m.next_threshold)
    };
    assert!(at("ny", &young, 5_000.0).is_some_and(|t| near(t, 3_000.0)));
    assert!(at("ca", &old, 25_000.0).is_some_and(|t| near(t, 2_428.0)));
}

#[test]
fn on_a_joint_return_each_spouse_has_their_own_margin() {
    let two = [person("ann", (1980, 6, 15)), person("ben", (1960, 2, 3))];
    let rules = rules_with(&two, json!({ "filing_status": "married_filing_jointly" }), &[]);
    let inc = income(&[("ann", Character::Earnings, 60_000.0), ("ben", Character::PensionTaxable, 5_000.0)]);
    let result = tax_in(&rules, "ny", 2026, 1.0, &inc);
    // §17.5: Ben, 66, has all of his pension left out up to 20,000, so his next dollars face the
    // federal rate only: joint AGI 65,000 less 32,200 + 1,650 + 6,000 leaves 25,150 in the 12% band.
    // New York's own rate starts when his exclusion is full, 15,000 on.
    let ben = result.margins.get("ben");
    assert!(
        ben.is_some_and(|m| near(m.marginal_rate, 0.12) && m.next_threshold.is_some_and(|t| near(t, 15_000.0))),
        "{ben:?}"
    );
    // Ann's next dollar of income is taxed by New York too: NY AGI 60,000 less 16,050 is 43,950,
    // in the 5.4% band.
    let ann = result.margins.get("ann");
    assert!(ann.is_some_and(|m| near(m.marginal_rate, 0.12 + 0.054)), "{ann:?}");
}

// ---- Pennsylvania, Illinois, Georgia, North Carolina, New Jersey and Virginia (#83 part 2) ----

fn joint_of(people: &[Who]) -> UsRules {
    rules_with(people, json!({ "filing_status": "married_filing_jointly" }), &[])
}

/// The state's tax on `income` in `year` with `ledger` as the year's contributions and records for
/// each person, what the contribution, withdrawal and conversion hooks would have left in pack state.
fn state_tax_with(
    rules: &UsRules,
    region: &str,
    year: i32,
    ledger: &[(&str, Ledger)],
    income: &IncomeBreakdown,
) -> f64 {
    let mut us = UsState::default();
    for (who, l) in ledger {
        us.ledger.insert(((*who).to_owned(), year), *l);
    }
    let state = PackState::new(us);
    let alive: Vec<String> = income.by_person.keys().cloned().collect();
    let at = |region| rules.tax(&PeriodCtx { region: Some(region), ..ctx(year, &alive, &state) }, income).total;
    at(region) - at("tx")
}

/// The state's tax in a later year.
fn state_tax_in(rules: &UsRules, region: &str, year: i32, income: &IncomeBreakdown) -> f64 {
    tax_in(rules, region, year, 1.0, income).total - tax_in(rules, "tx", year, 1.0, income).total
}

#[test]
fn pennsylvania_taxes_wages_before_deferrals_interest_dividends_and_gains_but_not_benefits_or_a_pension() {
    // Ann is 66 and retired in 2025, so her pension is a retirement benefit [S72 §301; S74].
    let rules = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let inc = income(&[
        ("ann", Character::Earnings, 50_000.0),
        ("ann", Character::Interest, 1_000.0),
        ("ann", Character::Dividends, 2_000.0),
        ("ann", Character::RealisedGain, 3_000.0),
        ("ann", Character::PensionTaxable, 40_000.0),
        ("ann", Character::StatePension, 20_000.0),
    ]);
    // §17.6: 3.07% × (50,000 + 1,000 + 2,000 + 3,000) = 3.07% × 56,000 = 1,719.20.
    assert!(near(state_tax(&rules, "pa", &inc), 1_719.20));
    // A 401(k) deferral of 10,000 does not come off PA compensation: still 1,719.20.
    let deferred = Ledger { pre_tax: 10_000.0, deferred_wages: 10_000.0, deferred_401k: 10_000.0, ..Ledger::default() };
    assert!(near(state_tax_with(&rules, "pa", 2026, &[("ann", deferred)], &inc), 1_719.20));
    // A rental loss can't reduce another class [S74 Brief Overview]: still 1,719.20.
    let mut with_loss = inc.clone();
    with_loss.by_person.entry("ann".to_owned()).or_default().insert(Character::Rental, -5_000.0);
    assert!(near(state_tax(&rules, "pa", &with_loss), 1_719.20));
}

#[test]
fn pennsylvania_works_each_spouses_gains_on_their_own() {
    let rules = joint_of(&[person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))]);
    let inc = income(&[("ann", Character::RealisedGain, 10_000.0), ("ben", Character::RealisedGain, -10_000.0)]);
    // §17.6 [S73 p. 7]: Ann's 10,000 is taxed; Ben's loss counts as nothing: 3.07% × 10,000 = 307.
    assert!(near(state_tax(&rules, "pa", &inc), 307.0));
}

fn view<'a>(id: &'a String, owner: &'a String, kind: &'a String, pack: &'a PackData) -> AccountView<'a> {
    AccountView { id, owner, kind, role: Role::PreTaxPension, balance: 100_000.0, cost_basis: None, pack }
}

/// The state tax on a withdrawal of `amount` that `characterise` makes from `kind` for Ann in `region`.
fn tax_on_withdrawal(rules: &UsRules, region: &str, kind: &str, amount: f64) -> f64 {
    let pack = PackData(json!({}));
    let (id, ann, kind) = ("acct".to_owned(), "ann".to_owned(), kind.to_owned());
    let alive = vec![ann.clone()];
    let mut state = rules.initial_state();
    let parts = rules.characterise(
        &PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) },
        &view(&id, &ann, &kind, &pack),
        amount,
    );
    rules.apply(&mut state, &parts.effects);
    let inc = income(&[("ann", Character::PensionTaxable, amount)]);
    let at = |region| rules.tax(&PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) }, &inc).total;
    at(region) - at("tx")
}

#[test]
fn pennsylvania_taxes_an_early_withdrawal_and_an_employer_plans_payment_while_at_work() {
    // §17.6: 3.07% × 10,000 = 307 where PA taxes the withdrawal; nothing where it doesn't.
    let young = rules_with(&[person("ann", (1980, 6, 15))], single(), &[]);
    assert!(near(tax_on_withdrawal(&young, "pa", TRAD_IRA, 10_000.0), 307.0), "penalised IRA withdrawal");
    // At 62 and still at work (retiring in 2029): an IRA withdrawal is not penalised and is exempt;
    // a 401(k) payment before retiring from the employer is taxed [S74 Gross Compensation].
    let at_work = rules_with(&[person("ann", (1964, 6, 15))], single(), &[]);
    assert!(tax_on_withdrawal(&at_work, "pa", TRAD_IRA, 10_000.0).abs() < 1e-9);
    assert!(near(tax_on_withdrawal(&at_work, "pa", TRAD_401K, 10_000.0), 307.0));
    // Retired at 66: neither is taxed.
    let retired = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    assert!(tax_on_withdrawal(&retired, "pa", TRAD_401K, 10_000.0).abs() < 1e-9);
}

#[test]
fn pennsylvania_taxes_a_conversion_before_59_and_a_half() {
    let rules = rules_with(&[person("ann", (1980, 6, 15))], single(), &[]);
    let pack = PackData(json!({}));
    let ann = "ann".to_owned();
    let (ira, roth, from, to) = ("ira".to_owned(), "roth".to_owned(), TRAD_IRA.to_owned(), ROTH_IRA.to_owned());
    let alive = vec![ann.clone()];
    let mut state = rules.initial_state();
    let c = PeriodCtx { region: Some("pa"), ..ctx(2026, &alive, &state) };
    let parts = rules.characterise_conversion(
        &c,
        &view(&ira, &ann, &from, &pack),
        &AccountView { role: Role::TaxFreeWrapper, ..view(&roth, &ann, &to, &pack) },
        20_000.0,
    );
    let Ok(parts) = parts else { panic!("{parts:?}") };
    rules.apply(&mut state, &parts.effects);
    let inc = income(&[("ann", Character::PensionTaxable, 20_000.0)]);
    let at = |region| rules.tax(&PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) }, &inc).total;
    // §17.6: the conversion is from an account whose access is `Penalised`: 3.07% × 20,000 = 614.
    assert!(near(at("pa") - at("tx"), 614.0));
}

#[test]
fn illinois_subtracts_retirement_income_and_benefits_and_gives_each_person_an_exemption() {
    let inc = income(&[
        ("ann", Character::Earnings, 80_000.0),
        ("ann", Character::PensionTaxable, 20_000.0),
        ("ann", Character::StatePension, 24_000.0),
    ]);
    // §17.7: 4.95% × (80,000 − 2,925) = 3,815.2125 at 46, whatever the age of the withdrawal.
    assert!(near(state_tax(&single_ann(), "il", &inc), 3_815.212_5));
    // At 66 the exemption is 3,925: 4.95% × 76,075 = 3,765.7125.
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    assert!(near(state_tax(&old, "il", &inc), 3_765.712_5));
    // Joint, Ann 46 with wages of 100,000 and Ben 71 with a pension of 30,000: 4.95% × (130,000 −
    // 30,000 − 2 × 2,925 − 1,000) = 4.95% × 93,150 = 4,610.925.
    let joint = joint_of(&[person("ann", (1980, 6, 15)), person("ben", (1955, 2, 3))]);
    let inc = income(&[("ann", Character::Earnings, 100_000.0), ("ben", Character::DefinedBenefit, 30_000.0)]);
    assert!(near(state_tax(&joint, "il", &inc), 4_610.925));
}

#[test]
fn illinois_gives_no_exemption_above_the_agi_limit() {
    let rules = single_ann();
    // §17.7 [S75 line 10]: at 240,000, 4.95% × (240,000 − 2,925) = 11,735.2125; at 260,000, over
    // 250,000, 4.95% × 260,000 = 12,870.
    let at = |wages: f64| state_tax(&rules, "il", &income(&[("ann", Character::Earnings, wages)]));
    assert!(near(at(240_000.0), 11_735.212_5));
    assert!(near(at(260_000.0), 12_870.0));
}

#[test]
fn georgia_excludes_retirement_income_by_age_with_earned_income_counted_to_5000() {
    let inc = income(&[("ann", Character::PensionTaxable, 90_000.0), ("ann", Character::Earnings, 8_000.0)]);
    let at = |birth| state_tax(&rules_with(&[person("ann", birth)], single(), &[]), "ga", &inc);
    // §17.10: AGI 98,000. At 66 the exclusion is min(65,000, 5,000 + 90,000) = 65,000: 4.99% × (98,000
    // − 65,000 − 15,000) = 4.99% × 18,000 = 898.20.
    assert!(near(at((1960, 6, 15)), 898.20));
    // At 63, 35,000: 4.99% × 48,000 = 2,395.20. At 46, none: 4.99% × 83,000 = 4,141.70.
    assert!(near(at((1963, 6, 15)), 2_395.20));
    assert!(near(at((1980, 6, 15)), 4_141.70));
    // At 63, wages 40,000 and interest 10,000: the exclusion is 5,000 + 10,000 = 15,000, so
    // 4.99% × (50,000 − 15,000 − 15,000) = 998.
    let inc = income(&[("ann", Character::Earnings, 40_000.0), ("ann", Character::Interest, 10_000.0)]);
    let rules = rules_with(&[person("ann", (1963, 6, 15))], single(), &[]);
    assert!(near(state_tax(&rules, "ga", &inc), 998.0));
}

#[test]
fn georgia_counts_a_net_loss_only_as_far_as_federal_agi_takes_it() {
    let rules = rules_with(&[person("ann", (1963, 6, 15))], single(), &[]);
    let inc = income(&[
        ("ann", Character::Earnings, 40_000.0),
        ("ann", Character::PensionTaxable, 30_000.0),
        ("ann", Character::RealisedGain, -10_000.0),
    ]);
    // §17.10: AGI is 70,000 − 3,000 = 67,000. The exclusion is 5,000 + (30,000 − 3,000) = 32,000:
    // 4.99% × (67,000 − 32,000 − 15,000) = 998.
    assert!(near(state_tax(&rules, "ga", &inc), 998.0));
}

#[test]
fn neither_georgia_spouse_uses_the_others_unused_exclusion() {
    let rules = joint_of(&[person("ann", (1960, 6, 15)), person("ben", (1959, 2, 3))]);
    // §17.10 [S99 p. 21; S109]: all with Ann, her 65,000 only: 4.99% × (100,000 − 65,000 − 30,000)
    // = 249.50. Split equally, each 50,000 is excluded: no tax.
    let one = income(&[("ann", Character::PensionTaxable, 100_000.0)]);
    let both = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ben", Character::PensionTaxable, 50_000.0)]);
    assert!(near(state_tax(&rules, "ga", &one), 249.50));
    assert!(state_tax(&rules, "ga", &both).abs() < 1e-9);
}

#[test]
fn georgia_raises_the_exclusion_at_65_to_70000_from_2027_and_says_the_rate_step_is_unknown() {
    let rules = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let inc = income(&[("ann", Character::PensionTaxable, 90_000.0), ("ann", Character::Earnings, 8_000.0)]);
    // §17.10, §19 [S101 (xiv)]: 4.99% × (98,000 − 70,000 − 15,000) = 648.70, the 2026 rate and
    // standard deduction carried on (§9 Q44).
    assert!(near(state_tax_in(&rules, "ga", 2027, &inc), 648.70));
    let h = household(&[person("ann", (1960, 6, 15))], Some("ga"), Vec::new(), single());
    let codes: Vec<_> = rules_for_household(&h).entitlement_streams().warnings.into_iter().map(|w| w.code).collect();
    assert!(codes.contains(&GA_2027_STEP_UNDETERMINED), "{codes:?}");
}

#[test]
fn north_carolina_taxes_retirement_income_with_no_age_deduction() {
    // §17.11: 3.99% × (60,000 − 12,750) = 1,885.275, the same for wages at 46 and a pension at 66.
    let wages = income(&[("ann", Character::Earnings, 60_000.0)]);
    assert!(near(state_tax(&single_ann(), "nc", &wages), 1_885.275));
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let pension = income(&[("ann", Character::PensionTaxable, 60_000.0), ("ann", Character::StatePension, 20_000.0)]);
    assert!(near(state_tax(&old, "nc", &pension), 1_885.275));
    // Joint: 3.99% × (80,000 − 25,500) = 2,174.55.
    let joint = joint_of(&[person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))]);
    let inc = income(&[("ann", Character::Earnings, 60_000.0), ("ben", Character::Earnings, 20_000.0)]);
    assert!(near(state_tax(&joint, "nc", &inc), 2_174.55));
    let h = household(&[person("ann", (1960, 6, 15))], Some("nc"), Vec::new(), single());
    let codes: Vec<_> = rules_for_household(&h).entitlement_streams().warnings.into_iter().map(|w| w.code).collect();
    assert!(codes.contains(&NC_RATE_AFTER_2026_UNSETTLED), "{codes:?}");
}

#[test]
fn a_household_that_moves_to_a_state_on_the_users_rate_reads_the_rate_it_entered() {
    // #626: the rate applies in the regions a household lives in or moves to, not only where it starts.
    let pack = json!({ "filing_status": "single", "state_income_tax_rate": 0.04 });
    let mut h = household(&[person("ann", (1960, 6, 15))], Some("ca"), Vec::new(), pack);
    h.scenarios[0].moves.push(retirecraft_core::model::policy::RegionMove {
        from: retirecraft_core::model::stream::StreamBoundary::PlanStart,
        region: "oh".to_owned(),
    });
    let moving = rules(&plan(&h));
    let pension = income(&[("ann", Character::PensionTaxable, 60_000.0)]);
    assert!(state_tax(&moving, "oh", &pension) > 1_000.0, "the rate is read");
    // Staying in California, the stored rate is ignored, not read.
    let staying = rules_with(
        &[person("ann", (1960, 6, 15))],
        json!({ "filing_status": "single", "state_income_tax_rate": 0.04 }),
        &[],
    );
    assert!(state_tax(&staying, "oh", &pension).abs() < 1e-9);
}

#[test]
fn north_carolina_leaves_out_a_bailey_vested_government_pension() {
    let facts = json!({ "government_pension": true, "nc_bailey_vested": true });
    let bailey = rules_living_in("nc", &[person("ann", (1960, 6, 15))], single(), &[(0, facts)]);
    let government =
        rules_with(&[person("ann", (1960, 6, 15))], single(), &[(0, json!({ "government_pension": true }))]);
    let inc = income(&[("ann", Character::DefinedBenefit, 40_000.0), ("ann", Character::PensionTaxable, 20_000.0)]);
    // §17.11 [S113 p. 18 line 20]: 3.99% × (60,000 − 40,000 − 12,750) = 289.275; without Bailey
    // 3.99% × 47,250 = 1,885.275.
    assert!(near(state_tax(&bailey, "nc", &inc), 289.275));
    assert!(near(state_tax(&government, "nc", &inc), 1_885.275));
    // Bailey covers a government pension, so it needs that fact too.
    let mut h = household(&[person("ann", (1960, 6, 15))], Some("nc"), Vec::new(), single());
    h.people[0].pack = PackData(json!({ "nc_bailey_vested": true }));
    let issues = retirecraft_juris_us::UsPack::new().validate(&plan(&h), &crate::support::figures());
    assert!(issues.iter().any(|i| i.code == "us.bailey_needs_government_pension"), "{issues:?}");
}

#[test]
fn new_jersey_excludes_a_62_year_olds_pension_by_tier_of_total_income() {
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let young = single_ann();
    let inc = income(&[
        ("ann", Character::PensionTaxable, 90_000.0),
        ("ann", Character::Interest, 20_000.0),
        ("ann", Character::StatePension, 30_000.0),
    ]);
    // §17.13: total income 110,000, Social Security exempt. At 66 the pension exclusion is 37.5% ×
    // 90,000 = 33,750; the other exclusion 37.5% × 110,000 − 33,750 = 7,500 (Worksheet D, §9 Q49).
    // Gross income 68,750, less 2,000 of exemptions: 5.525% × 66,750 − 1,492.50 = 2,195.4375.
    assert!(near(state_tax(&old, "nj", &inc), 2_195.437_5));
    // At 46 nothing is excluded: 6.37% × (110,000 − 1,000) − 2,126.25 = 4,817.05.
    assert!(near(state_tax(&young, "nj", &inc), 4_817.05));
    // With wages over 3,000 only the pension exclusion applies, whole below 100,000: 66, pension
    // 70,000 and wages 20,000. Gross income 20,000, taxable 18,000: 1.4% × 18,000 = 252.
    let wages = income(&[("ann", Character::PensionTaxable, 70_000.0), ("ann", Character::Earnings, 20_000.0)]);
    assert!(near(state_tax(&old, "nj", &wages), 252.0));
    // Above 150,000 there is none: 6.37% × (160,000 − 2,000) − 2,126.25 = 7,938.35.
    let high = income(&[("ann", Character::PensionTaxable, 160_000.0)]);
    assert!(near(state_tax(&old, "nj", &high), 7_938.35));
}

#[test]
fn new_jersey_excludes_only_the_pension_of_the_spouse_who_is_62() {
    let rules = joint_of(&[person("ann", (1960, 6, 15)), person("ben", (1976, 2, 3))]);
    // §17.13, §9 Q51(a): Ann, 66, has the pension 50,000 and Ben, 50, wages 40,000. Total 90,000;
    // her pension is excluded; 40,000 less 3,000 of exemptions: 1.75% × 37,000 − 70 = 577.50.
    let hers = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ben", Character::Earnings, 40_000.0)]);
    assert!(near(state_tax(&rules, "nj", &hers), 577.50));
    // With the pension Ben's, none is: 5.525% × 87,000 − 2,775 = 2,031.75.
    let his = income(&[("ben", Character::PensionTaxable, 50_000.0), ("ann", Character::Earnings, 40_000.0)]);
    assert!(near(state_tax(&rules, "nj", &his), 2_031.75));
}

#[test]
fn new_jersey_charges_nothing_at_or_below_the_filing_threshold_and_all_of_it_above() {
    let rules = single_ann();
    let at = |interest| state_tax(&rules, "nj", &income(&[("ann", Character::Interest, interest)]));
    // §17.13, §9 Q58: at 10,000 no tax; at 10,001, 1.4% × (10,001 − 1,000) = 126.014.
    assert!(at(10_000.0).abs() < 1e-9);
    assert!(near(at(10_001.0), 126.014));
}

#[test]
fn new_jersey_uses_the_printed_joint_subtraction_and_takes_only_401k_deferrals_off_wages() {
    let joint = joint_of(&[person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))]);
    // §17.13, §9 Q48: two exemptions leave 73,000, in the 3.5% band: 3.5% × 73,000 − 1,154.50 =
    // 1,400.50. (Ben's nil income puts him among the living the helper passes.)
    let inc = income(&[("ann", Character::Interest, 75_000.0), ("ben", Character::Interest, 0.0)]);
    assert!(near(state_tax(&joint, "nj", &inc), 1_400.50));
    // [S121 p. 8 line 15]: wages 60,000 less a 401(k) deferral of 10,000, less 1,000: 5.525% ×
    // 49,000 − 1,492.50 = 1,214.75. A 457(b) deferral stays in wages: 5.525% × 59,000 − 1,492.50 =
    // 1,767.25.
    let rules = single_ann();
    let wages = income(&[("ann", Character::Earnings, 60_000.0)]);
    let k401 = Ledger { pre_tax: 10_000.0, deferred_wages: 10_000.0, deferred_401k: 10_000.0, ..Ledger::default() };
    let k457 = Ledger { pre_tax: 10_000.0, deferred_wages: 10_000.0, ..Ledger::default() };
    assert!(near(state_tax_with(&rules, "nj", 2026, &[("ann", k401)], &wages), 1_214.75));
    assert!(near(state_tax_with(&rules, "nj", 2026, &[("ann", k457)], &wages), 1_767.25));
}

/// The codes `end_period` raises for Ann's return in `region`, with `ledger` in pack state.
fn period_codes(rules: &UsRules, region: &str, ledger: Ledger, inc: &IncomeBreakdown) -> Vec<&'static str> {
    let mut us = UsState::default();
    us.ledger.insert(("ann".to_owned(), 2026), ledger);
    let state = PackState::new(us);
    let alive = vec!["ann".to_owned()];
    let c = PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) };
    rules.end_period(&c, &[], inc).warnings.into_iter().map(|w| w.code).collect()
}

#[test]
fn new_jersey_says_when_it_excludes_a_conversion_or_uses_the_worksheets_share_of_total_income() {
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    // §9 Q50(a): a conversion of 30,000 at 66 is excluded by the pension exclusion.
    let converted = Ledger { converted: 30_000.0, ..Ledger::default() };
    let conversion = income(&[("ann", Character::PensionTaxable, 30_000.0)]);
    assert!(period_codes(&old, "nj", converted, &conversion).contains(&NJ_CONVERSION_EXCLUDED));
    // §9 Q49: total income of 110,000 puts the other exclusion in the share-of-total-income tier.
    let tier = income(&[("ann", Character::PensionTaxable, 90_000.0), ("ann", Character::Interest, 20_000.0)]);
    let codes = period_codes(&old, "nj", Ledger::default(), &tier);
    assert!(codes.contains(&NJ_EXCLUSION_STATUTE_UNREAD) && !codes.contains(&NJ_CONVERSION_EXCLUDED), "{codes:?}");
    // In another state, or for someone too young, neither is said.
    assert!(period_codes(&old, "va", converted, &conversion).is_empty());
    assert!(period_codes(&single_ann(), "nj", converted, &conversion).is_empty());
    // A plan in New Jersey with a pre-tax account says NJ basis is not tracked (§9 Q50(b)).
    let ira = crate::support::account("ira", "ann", TRAD_IRA, "PreTaxPension", 100_000.0, json!({}));
    let h = household(&[person("ann", (1960, 6, 15))], Some("nj"), vec![ira], single());
    let codes: Vec<_> = rules_for_household(&h).entitlement_streams().warnings.into_iter().map(|w| w.code).collect();
    assert!(codes.contains(&NJ_BASIS_NOT_TRACKED), "{codes:?}");
}

#[test]
fn virginia_taxes_by_one_schedule_after_the_standard_deduction_and_exemptions() {
    // §17.14: 60,000 − 8,750 − 930 = 50,320: 720 + 5.75% × 33,320 = 2,635.90.
    let wages = income(&[("ann", Character::Earnings, 60_000.0)]);
    assert!(near(state_tax(&single_ann(), "va", &wages), 2_635.90));
    // The standard deduction is 9,200 in 2027 and 3,000 from 2030 [S132 (1)(b)]: 720 + 5.75% ×
    // (60,000 − 9,200 − 930 − 17,000) = 2,610.025, and 720 + 5.75% × (56,070 − 17,000) = 2,966.525.
    assert!(near(state_tax_in(&single_ann(), "va", 2027, &wages), 2_610.025));
    assert!(near(state_tax_in(&single_ann(), "va", 2030, &wages), 2_966.525));
}

#[test]
fn virginias_age_deduction_falls_by_each_dollar_over_50000_except_for_those_born_by_1939() {
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let at =
        |rules: &UsRules, pension: f64| state_tax(rules, "va", &income(&[("ann", Character::PensionTaxable, pension)]));
    // §17.14 [S132 (5)]: at 66 with 40,000 the deduction is whole: 40,000 − 12,000 − 8,750 − 930 −
    // 800 = 17,520: 720 + 5.75% × 520 = 749.90. With 60,000 it is 12,000 − 10,000 = 2,000: taxable
    // 47,520, 720 + 5.75% × 30,520 = 2,474.90.
    assert!(near(at(&old, 40_000.0), 749.90));
    assert!(near(at(&old, 60_000.0), 2_474.90));
    // Born in 1938, the whole 12,000 at 100,000: 100,000 − 12,000 − 10,480 = 77,520: 4,199.90.
    let older = rules_with(&[person("ann", (1938, 6, 1))], single(), &[]);
    assert!(near(at(&older, 100_000.0), 4_199.90));
}

#[test]
fn virginia_measures_the_filing_threshold_before_the_age_deduction_as_the_statute_reads() {
    let at = |rules: &UsRules, wages: f64| state_tax(rules, "va", &income(&[("ann", Character::Earnings, wages)]));
    // §17.14 [S128 (A)]: under 11,950 nothing; at 11,950, 2% × (11,950 − 9,680) = 45.40.
    assert!(at(&single_ann(), 11_949.0).abs() < 1e-9);
    assert!(near(at(&single_ann(), 11_950.0), 45.40));
    // At 66 with 23,000, VAGI after the age deduction is 11,000, under the threshold on the form;
    // the statute measures 23,000 (§9 Q52(a)): 2% × (23,000 − 12,000 − 10,480) = 10.40.
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let pension = income(&[("ann", Character::PensionTaxable, 23_000.0)]);
    assert!(near(state_tax(&old, "va", &pension), 10.40));
}

#[test]
fn a_virginia_joint_return_takes_the_spouse_tax_adjustment_up_to_its_cap() {
    let young = joint_of(&[person("ann", (1980, 6, 15)), person("ben", (1981, 2, 3))]);
    // §17.14 [S135 p. 12]: wages 60,000 and 40,000. T = 100,000 − 17,500 − 1,860 = 80,640, tax
    // 4,379.30. L = 59,070 and 39,070; the parts are 39,070 (1,989.025) and 41,570 (2,132.775), so the
    // saving is 257.50, the cap (§9 Q52(c)): 4,121.80.
    let inc = income(&[("ann", Character::Earnings, 60_000.0), ("ben", Character::Earnings, 40_000.0)]);
    assert!(near(state_tax(&young, "va", &inc), 4_121.80));
    // Wages 30,000 and 8,000: T = 18,640, 814.30; parts 7,070 (223.50) and 11,570 (448.50); the
    // saving 142.30: 672.
    let inc = income(&[("ann", Character::Earnings, 30_000.0), ("ben", Character::Earnings, 8_000.0)]);
    assert!(near(state_tax(&young, "va", &inc), 672.0));
    // Both 66, pensions 50,000 and 35,000: X = 85,000 is 10,000 over 75,000, so each age deduction
    // is 2,000 (per person, §9 Q52(b)). T = 85,000 − 4,000 − 17,500 − 1,860 − 1,600 = 60,040, tax
    // 3,194.80; the parts are each 30,020 (1,468.65), a saving of 257.50: 2,937.30.
    let old = joint_of(&[person("ann", (1960, 6, 15)), person("ben", (1959, 2, 3))]);
    let inc = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ben", Character::PensionTaxable, 35_000.0)]);
    assert!(near(state_tax(&old, "va", &inc), 2_937.30));
}

/// For pension income added to `who`'s on top of `base`, the margin is the slope of the total tax and
/// its threshold is where the slope changes or the tax steps.
fn check_margin(region: &str, rules: &UsRules, who: &'static str, base: &[(&'static str, Character, f64)]) {
    let total = |extra: f64| {
        let mut parts = base.to_vec();
        parts.push((who, Character::PensionTaxable, extra));
        tax_in(rules, region, 2026, 1.0, &income(&parts))
    };
    let Some(margin) = total(0.0).margins.get(who).copied() else { panic!("no margin") };
    let slope = |from: f64| (total(from + 0.01).total - total(from).total) / 0.01;
    let case = format!("{region} {who} {base:?}: {margin:?}");
    assert!((slope(0.0) - margin.marginal_rate).abs() < 1e-6, "{case}");
    if let Some(next) = margin.next_threshold {
        assert!((slope(next - 0.5) - margin.marginal_rate).abs() < 1e-6, "{case}: before");
        let step = total(next + 0.5).total - total(next - 0.5).total - margin.marginal_rate;
        assert!((slope(next + 0.5) - margin.marginal_rate).abs() > 1e-6 || step.abs() > 1e-6, "{case}: after");
    }
}

#[test]
fn the_margin_in_each_new_state_is_the_slope_of_the_tax_either_side_of_its_retirement_ages() {
    // §3.8 "Margins", §17.6–§17.14: each state's deductions, exemptions, exclusions, phase-outs, cliffs
    // and band edges are turning points, for ages either side of 62 and 65, single and joint.
    let births = [(1980, 6, 15), (1965, 6, 15), (1964, 6, 15), (1962, 6, 15), (1961, 6, 15), (1938, 6, 1)];
    let bases: [&[(&str, Character, f64)]; 4] = [
        &[("ann", Character::PensionTaxable, 7_300.0)],
        &[("ann", Character::PensionTaxable, 21_700.0), ("ann", Character::Earnings, 2_100.0)],
        &[("ann", Character::PensionTaxable, 61_300.0), ("ann", Character::Interest, 4_200.0)],
        &[("ann", Character::PensionTaxable, 96_900.0), ("ann", Character::Earnings, 12_400.0)],
    ];
    let regions = ["pa", "il", "ga", "nc", "nj", "va"];
    for birth in births {
        let rules = rules_with(&[person("ann", birth)], single(), &[]);
        for region in regions {
            for base in bases {
                check_margin(region, &rules, "ann", base);
            }
        }
    }
    let couples = [((1964, 6, 15), (1965, 6, 15)), ((1961, 6, 15), (1962, 6, 15)), ((1980, 6, 15), (1955, 6, 15))];
    let joint_bases: [&[(&str, Character, f64)]; 3] = [
        &[("ann", Character::PensionTaxable, 18_300.0), ("ben", Character::Earnings, 6_100.0)],
        &[("ann", Character::PensionTaxable, 52_700.0), ("ben", Character::PensionTaxable, 33_900.0)],
        &[("ann", Character::Earnings, 71_100.0), ("ben", Character::PensionTaxable, 64_300.0)],
    ];
    for (a, b) in couples {
        let rules = joint_of(&[person("ann", a), person("ben", b)]);
        for region in regions {
            for base in joint_bases {
                check_margin(region, &rules, "ann", base);
                check_margin(region, &rules, "ben", base);
            }
        }
    }
}

/// New Jersey's tax, and the federal tax, on wages of 60,000 for Ann, 46, after she defers 10,000 to a
/// traditional 401(k) account with `facts`, through the contribution hook.
fn nj_tax_after_deferral(facts: serde_json::Value) -> (f64, f64) {
    let plan_401k = crate::support::account("k", "ann", TRAD_401K, "PreTaxPension", 50_000.0, facts.clone());
    let h = household(&[person("ann", (1980, 6, 15))], Some("nj"), vec![plan_401k], single());
    let rules = rules_for_household(&h);
    let (id, ann, kind, pack) = ("k".to_owned(), "ann".to_owned(), TRAD_401K.to_owned(), PackData(facts));
    let alive = vec![ann.clone()];
    let wages = income(&[("ann", Character::Earnings, 60_000.0)]);
    let mut state = rules.initial_state();
    let months = (YearMonth { year: 2026, month: 1 }, YearMonth { year: 2026, month: 12 });
    let request = ContributionRequest { account: id.clone(), employee: 10_000.0, employer: 0.0, months };
    let c = PeriodCtx { region: Some("nj"), ..ctx(2026, &alive, &state) };
    for r in rules.contribute(&c, &wages, &[view(&id, &ann, &kind, &pack)], &[request]) {
        rules.apply(&mut state, &r.effects);
    }
    let at = |region| rules.tax(&PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) }, &wages).total;
    (at("nj") - at("tx"), at("tx"))
}

/// The federal tax on the same wages with no deferral.
fn nj_tax_after_deferral_none() -> f64 {
    let rules = single_ann();
    tax_in(&rules, "tx", 2026, 1.0, &income(&[("ann", Character::Earnings, 60_000.0)])).total
}

#[test]
fn new_jersey_keeps_a_403b_deferral_in_wages_and_takes_a_401k_one_off() {
    // §17.13 [S121 p. 8 line 15]: 401(k): 5.525% × (60,000 − 10,000 − 1,000) − 1,492.50 = 1,214.75.
    // 403(b): 5.525% × (60,000 − 1,000) − 1,492.50 = 1,767.25.
    let (k401, k403) = (nj_tax_after_deferral(json!({})), nj_tax_after_deferral(json!({ "is_403b": true })));
    assert!(near(k401.0, 1_214.75) && near(k403.0, 1_767.25), "{k401:?} {k403:?}");
    // The 403(b) deferral is still made and still lowers federal tax, by the same as the 401(k)'s:
    // only New Jersey keeps it in wages.
    assert!(k403.1 < nj_tax_after_deferral_none() - 1_000.0 && near(k403.1, k401.1), "{k401:?} {k403:?}");
}

/// On a state's cliff, where the income sits exactly on the threshold, the margin gives the rate just
/// past the step and the step itself as the threshold, about nil away. `jump` is the state tax's rise
/// over the next cent, worked from the figures.
fn check_cliff(region: &str, rules: &UsRules, base: &[(&'static str, Character, f64)], jump: f64) {
    let total = |extra: f64| {
        let mut parts = base.to_vec();
        parts.push(("ann", Character::PensionTaxable, extra));
        tax_in(rules, region, 2026, 1.0, &income(&parts))
    };
    let Some(margin) = total(0.0).margins.get("ann").copied() else { panic!("no margin") };
    let case = format!("{region} {base:?}: {margin:?}");
    assert!(margin.next_threshold.is_some_and(|t| t > 0.0 && t < 0.01), "{case}");
    let past = (total(0.02).total - total(0.01).total) / 0.01;
    assert!((past - margin.marginal_rate).abs() < 1e-6, "{case}: rate past the step {past}");
    let state = |extra: f64| {
        let mut parts = base.to_vec();
        parts.push(("ann", Character::PensionTaxable, extra));
        state_tax(rules, region, &income(&parts))
    };
    assert!(near(state(0.01) - state(0.0), jump), "{case}: jump {}", state(0.01) - state(0.0));
}

#[test]
fn on_a_states_cliff_the_margin_gives_the_rate_past_the_step_and_the_step_itself() {
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    // §17.13: Ann, 66, pension 100,000. At 100,000 of total income the exclusion is whole (75,000):
    // 1.75% × (25,000 − 2,000) − 70 = 332.50. Past it, 37.5% × pension: 5.525% × (62,500 − 2,000) −
    // 1,492.50 = 1,850.125, a jump of 1,517.625.
    check_cliff("nj", &old, &[("ann", Character::PensionTaxable, 100_000.0)], 1_517.625);
    // At 150,000, 18.75%: 6.37% × (121,875 − 2,000) − 2,126.25 = 5,509.7875. Past it, none: 6.37% ×
    // 148,000 − 2,126.25 = 7,301.35, a jump of 1,791.5625.
    check_cliff("nj", &old, &[("ann", Character::PensionTaxable, 150_000.0)], 1_791.562_5);
    // §17.13, §9 Q58: at the 10,000 filing threshold, nothing; past it 1.4% × 9,000 = 126.
    check_cliff("nj", &single_ann(), &[("ann", Character::Interest, 10_000.0)], 126.0);
    // §17.7 [S75 line 10]: at the 250,000 AGI limit the exemption stays; past it, it goes: 4.95% ×
    // 2,925 = 144.7875.
    check_cliff("il", &single_ann(), &[("ann", Character::Earnings, 250_000.0)], 144.787_5);
}

#[test]
fn a_region_the_pack_does_not_compute_is_named_in_a_run_warning() {
    use retirecraft_juris_us::rules::{PlanFacts, RunNotes};
    // us.md §17.2, rule 15: `prepare` refuses an unlisted region, so a plan never reaches this; the
    // rules still name such a region rather than charge nothing in silence.
    let notes = RunNotes { state_not_computed: vec!["zz".to_owned()], ..RunNotes::default() };
    let filing = retirecraft_juris_us::rules::FilingStatus::Single;
    let rules = UsRules::new(filing, BTreeMap::new(), BTreeMap::new(), UsState::default(), notes, PlanFacts::default());
    let warnings = rules.entitlement_streams().warnings;
    let found = warnings.iter().find(|w| w.code == STATE_TAX_NOT_COMPUTED);
    assert!(found.is_some_and(|w| w.data["states"] == json!(["zz"])), "{warnings:?}");
}

#[test]
fn a_kink_at_the_income_is_not_a_cliff_and_a_cliff_takes_the_slope_just_past_it() {
    // §17.10: Ann, 66, in Georgia with wages of 74,549.50 only. Her unearned income is nil, a point
    // where the slope may change but the tax doesn't jump. The extra pension is inside her exclusion
    // (5,000 + 0 is far under 65,000), so Georgia adds nothing; federal taxable income is 74,549.50 −
    // 16,100 − 2,050 − 6,000 = 50,399.50, in the 12% band, until the senior deduction starts to
    // phase out at 75,000 of MAGI, 0.50 on (§3.4).
    let old = rules_with(&[person("ann", (1960, 6, 15))], single(), &[]);
    let base = [("ann", Character::Earnings, 74_549.5)];
    check_margin("ga", &old, "ann", &base);
    let m = tax_in(&old, "ga", 2026, 1.0, &income(&base)).margins.get("ann").copied();
    assert!(m.is_some_and(|m| near(m.marginal_rate, 0.12) && m.next_threshold.is_some_and(|t| near(t, 0.5))), "{m:?}");

    // §17.13: a joint return, Ann 66 with a pension of 34,000.80 and Ben 50 with wages of 65,999.20:
    // total income is exactly 100,000, so her pension is excluded whole: 2.45% × (65,999.20 − 3,000) −
    // 420 = 1,123.4804. Past it the exclusion is 50% of her pension: taxable 100,000 − 17,000.40 −
    // 3,000 = 79,999.60, 3.5% × 79,999.60 − 1,154.50 = 1,645.486, a jump of 522.0056. The 5.525% band
    // starts at 80,000, which half of each further dollar reaches 0.80 on. Just past the step the
    // rate is the federal 12% (100,000 − 32,200 − 1,650 − 6,000 = 60,150) and 3.5% × 50% = 1.75%.
    let joint = joint_of(&[person("ann", (1960, 6, 15)), person("ben", (1976, 2, 3))]);
    let base = [("ann", Character::PensionTaxable, 34_000.8), ("ben", Character::Earnings, 65_999.2)];
    check_cliff("nj", &joint, &base, 522.005_6);
    let m = tax_in(&joint, "nj", 2026, 1.0, &income(&base)).margins.get("ann").copied();
    assert!(m.is_some_and(|m| near(m.marginal_rate, 0.12 + 0.0175)), "{m:?}");
}

#[test]
fn a_run_with_pay_says_tax_on_pay_is_not_taken_off_and_a_run_without_pay_does_not() {
    // #608: Social Security and Medicare tax is not modelled, so a run with pay says so once.
    let codes = |plan: &retirecraft_core::model::plan::Plan| {
        rules(plan).entitlement_streams().warnings.into_iter().map(|w| w.code).collect::<Vec<_>>()
    };
    let h = household(&[person("ann", (1980, 6, 15))], Some("tx"), Vec::new(), single());
    let mut p = plan(&h);
    assert!(!codes(&p).contains(&PAY_TAX_NOT_MODELLED));
    let stream = |id: &str, end: serde_json::Value| {
        serde_json::from_value(json!({
            "id": id, "name": id, "owner": "ann", "direction": "Income", "annual_amount": 60000.0,
            "start": "PlanStart", "end": end, "growth": "None", "survivor_percentage": null, "kind": "General",
            "character": "Earnings", "class": "Essential",
        }))
        .unwrap()
    };
    p.streams.push(stream("pay", json!("PlanEnd")));
    p.streams.push(stream("more pay", json!("PlanEnd")));
    assert_eq!(codes(&p).iter().filter(|c| **c == PAY_TAX_NOT_MODELLED).count(), 1, "said once for the run");
    // Pay that ended before the plan starts is not pay in the run.
    p.streams.clear();
    p.streams.push(stream("old pay", json!({ "Date": { "year": 2000, "month": 1 } })));
    assert!(!codes(&p).contains(&PAY_TAX_NOT_MODELLED));
}

#[test]
fn pay_entered_as_an_event_counts_and_an_expense_does_not() {
    // #608: an event's earnings flow or lump sum of income is pay; an expense stored as earnings is not.
    let codes = |plan: &retirecraft_core::model::plan::Plan| {
        rules(plan).entitlement_streams().warnings.into_iter().map(|w| w.code).collect::<Vec<_>>()
    };
    let h = household(&[person("ann", (1980, 6, 15))], Some("tx"), Vec::new(), single());
    let event = |effect: serde_json::Value| -> retirecraft_core::model::event::Event {
        serde_json::from_value(json!({
            "id": "e", "name": "e", "category": "Other", "about": { "Person": "ann" }, "start": "PlanStart",
            "end": null, "effects": [effect], "note": "",
        }))
        .unwrap()
    };
    let flow = |direction: &str| {
        event(json!({ "Flow": {
            "direction": direction, "annual_amount": 20000.0, "growth": "None", "class": "Essential",
            "character": "Earnings", "counterparty": null,
        } }))
    };
    let lump = event(json!({ "LumpSum": {
        "direction": "Income", "amount": 5000.0, "real": true, "character": "Earnings", "account": null, "counterparty": null,
    } }));
    let mut p = plan(&h);
    p.events.push(flow("Expense"));
    assert!(!codes(&p).contains(&PAY_TAX_NOT_MODELLED), "an expense is not pay");
    p.events.clear();
    p.events.push(flow("Income"));
    assert!(codes(&p).contains(&PAY_TAX_NOT_MODELLED), "an event's flow of pay is pay");
    p.events.clear();
    p.events.push(lump);
    assert!(codes(&p).contains(&PAY_TAX_NOT_MODELLED), "an event's lump sum of pay is pay");
}
