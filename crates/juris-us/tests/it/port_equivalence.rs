//! Port equivalence with the vendored eelozano engine (#84; docs/07 §14.2, Appendix A).
//!
//! Each expected value is one eelozano itself states: an expected value in its own tests
//! (`vendor/eelozano/crates/engine/src/strategies/tax.rs` and
//! `vendor/eelozano/crates/engine/tests/published/`) or a row of its golden projection
//! (`vendor/eelozano/fixtures/demo/golden-projections.csv`). The Verifier checked each against the
//! cited 2026 figures before using it. Where the law has changed since, or RetireCraft decided
//! differently, the test says so and asserts the RetireCraft value, worked out by hand, with the
//! size of the difference. Those differences are listed in `docs/verifier/us-2026.md`.
//!
//! What the two share on these inputs: the 2026 rate schedules and standard deduction, the gains
//! stacking of the Form 1040 worksheet and the Pub. 915 benefit formula. What eelozano does not
//! have: qualified dividends apart from gains, the NIIT, and the senior deduction of 26 U.S.C.
//! §151(d)(5)(C) (2025–2028). Every case here under 65 is below the NIIT threshold.

use std::collections::BTreeMap;

use retirecraft_core::{Character, Date, IncomeBreakdown, PeriodCtx, Rules, YearMonth};
use retirecraft_juris_us::UsRules;
use retirecraft_juris_us::social_security::claim_factor;
use serde_json::{Value, json};

use crate::support::{Who, ctx, household, joint, person, plan, rules, single};

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

fn rules_in(people: &[Who], region: &str, pack: Value) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    rules(&plan(&household(&people, Some(region), Vec::new(), pack)))
}

/// The 2026 tax on `parts` in `region`.
fn tax(r: &UsRules, region: &str, alive: &[&str], parts: &IncomeBreakdown) -> f64 {
    let alive: Vec<String> = alive.iter().map(|s| (*s).to_owned()).collect();
    let state = r.initial_state();
    r.tax(&PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) }, parts).total
}

fn under_65_single() -> UsRules {
    rules_in(&[person("a", (1980, 6, 15))], "tx", single())
}

fn under_65_couple() -> UsRules {
    rules_in(&[person("a", (1980, 6, 15)), person("b", (1982, 3, 3))], "tx", joint())
}

#[test]
fn eelozano_s_federal_cases_under_65_give_the_same_tax() {
    // Each (ordinary income, gain) with eelozano's expected 2026 federal tax, from its tests:
    // `single_tax_inside_a_bracket` (28,598), `deduction_left_over_from_ordinary_income_shelters_
    // gains` (667.50), `ordinary_income_spans_multiple_federal_brackets` (13,170),
    // `capital_gains_stack_on_top_of_ordinary_income` ($1,240 + 12% × $11,500 + 15% × $24,450 =
    // 6,287.50), and joint `gains_straddling_the_zero_rate_boundary` (10,475),
    // `unabsorbed_standard_deduction_shelters_capital_gains` (10,335),
    // `deduction_is_shared_between_ordinary_income_and_gains` (1,335),
    // `deduction_change_is_a_no_op_when_ordinary_income_exceeds_it` (19,615) and
    // `ordinary_income_exactly_equal_to_the_deduction_shelters_no_gain` (15,165). The Verifier
    // redid each by the Form 1040 worksheet on Rev. Proc. 2025-32's figures and agrees. All are
    // under 65 with MAGI at or below the NIIT threshold, so RetireCraft owes the same.
    let single_cases = [
        (166_100.0, 0.0, 28_598.0),
        (10_000.0, 60_000.0, 667.50),
        (100_000.0, 0.0, 13_170.0),
        (40_000.0, 50_000.0, 6_287.50),
    ];
    let alone = under_65_single();
    for (ordinary, gain, expected) in single_cases {
        let parts = income(&[("a", Character::PensionTaxable, ordinary), ("a", Character::RealisedGain, gain)]);
        let t = tax(&alone, "tx", &["a"], &parts);
        assert!(close(t, expected), "single {ordinary} + {gain}: {t}, eelozano {expected}");
    }
    let joint_cases = [
        (100_000.0, 50_000.0, 10_475.0),
        (0.0, 200_000.0, 10_335.0),
        (10_000.0, 130_000.0, 1_335.0),
        (50_000.0, 200_000.0, 19_615.0),
        (32_200.0, 200_000.0, 15_165.0),
    ];
    let couple = under_65_couple();
    for (ordinary, gain, expected) in joint_cases {
        let parts = income(&[("a", Character::PensionTaxable, ordinary), ("b", Character::RealisedGain, gain)]);
        let t = tax(&couple, "tx", &["a", "b"], &parts);
        assert!(close(t, expected), "joint {ordinary} + {gain}: {t}, eelozano {expected}");
    }
}

#[test]
fn eelozano_s_benefit_case_with_gains_in_provisional_income_gives_the_same_tax() {
    // eelozano `capital_gains_count_toward_social_security_provisional_income`: joint, $68,000 of
    // benefits and an $80,000 gain, no other income. Pub. 915 Worksheet 1 (the Verifier redid it):
    // taxable benefits $57,800; taxable income $105,600, $25,600 ordinary ($2,576) and $80,000 of
    // gain, $6,700 of it over $98,900 at 15% ($1,005): $3,581. Under 65 (eelozano's test has no age
    // term), and MAGI $137,800 is under $250,000.
    let couple = under_65_couple();
    let parts = income(&[("a", Character::StatePension, 68_000.0), ("b", Character::RealisedGain, 80_000.0)]);
    let t = tax(&couple, "tx", &["a", "b"], &parts);
    assert!(close(t, 3_581.0), "{t}");
}

#[test]
fn over_65_retirecraft_also_takes_the_senior_deduction_eelozano_predates() {
    // Two eelozano cases for a joint return with both spouses over 65, where RetireCraft owes less
    // by the senior deduction (26 U.S.C. §151(d)(5)(C), from 2025): $6,000 each, MAGI under
    // $150,000, so $12,000 more off taxable income. A recorded difference, not a defect.
    // 1. `retired_couple_with_social_security_and_gains` (born 1955): pre-tax $30,000, gains
    //    $20,000, benefits $50,000; taxable benefits $32,350, AGI $82,350. eelozano: taxable
    //    $46,850, tax $2,726. RetireCraft: taxable $34,850, of which $14,850 ordinary, $1,485, and
    //    the gain still at 0%. Difference $1,241 (10% × $10,000 + 12% × $2,050).
    // 2. `a_retired_couple_with_social_security_pays_the_measured_tax`: pre-tax $40,000, benefits
    //    $68,000; taxable benefits $31,500, AGI $71,500. eelozano: taxable $36,000, $3,824.
    //    RetireCraft: taxable $24,000, $2,400.
    let couple = rules_in(&[person("a", (1955, 6, 15)), person("b", (1955, 9, 1))], "tx", joint());
    let first = income(&[
        ("a", Character::PensionTaxable, 30_000.0),
        ("b", Character::RealisedGain, 20_000.0),
        ("a", Character::StatePension, 50_000.0),
    ]);
    let t = tax(&couple, "tx", &["a", "b"], &first);
    assert!(close(t, 1_485.0), "{t}");
    let second = income(&[("a", Character::PensionTaxable, 40_000.0), ("b", Character::StatePension, 68_000.0)]);
    let t = tax(&couple, "tx", &["a", "b"], &second);
    assert!(close(t, 2_400.0), "{t}");
}

#[test]
fn the_tax_on_the_golden_projection_s_2026_magi_is_the_same() {
    // `vendor/eelozano/fixtures/demo/golden-projections.csv`, base-plan, 2026: taxes $39,232.00,
    // MAGI $215,500, no withdrawals; `demo-household.yaml`: a joint couple born 1979 and 1981, no
    // benefits yet, Colorado at a flat 4.4% with no deduction. With no benefits or gains, the MAGI
    // is the ordinary income after the year's pre-tax deferrals. This checks the tax on that row's
    // MAGI only, entered here as wages: the household's salaries, deferrals, match and HSA are not
    // modelled and the projection is not compared (that is #586). Federal: $215,500 − $32,200 =
    // $183,300; $11,600 + 22% × $82,500 = $29,750. State: 4.4% × $215,500 = $9,482. Total
    // $39,232. RetireCraft takes Colorado, outside its verified set, at the user's rate on AGI
    // less taxable benefits (us.md §17.9), the same base here.
    let pack = json!({ "filing_status": "married_filing_jointly", "state_income_tax_rate": 0.044 });
    let couple = rules_in(&[person("alex", (1979, 4, 15)), person("jordan", (1981, 9, 15))], "other", pack);
    let parts = income(&[("alex", Character::Earnings, 120_000.0), ("jordan", Character::Earnings, 95_500.0)]);
    let t = tax(&couple, "other", &["alex", "jordan"], &parts);
    assert!(close(t, 39_232.0), "{t}");
}

#[test]
fn whole_year_claiming_ages_give_eelozano_s_factors() {
    // eelozano `tests/published/social_security.rs` (20 CFR 404.409, 404.410(a), 404.313): with a
    // full retirement age of 67, claiming at 63–70 gives 0.75, 0.80, 13/15, 14/15, 1, 1.08, 1.16
    // and 1.24; with 66 (born 1943–1954), 63–70 gives 0.80, 13/15, 14/15, 1, 1.08, 1.16, 1.24 and
    // 1.32. eelozano counts whole years of age; RetireCraft counts months, so a claim in the
    // month a person attains an age (the birthday month for someone born after the 1st, 20 CFR
    // 404.2(c)(4)) is the same number of months early or late.
    // The one age left out is 62: someone attains 62 in a month but is not 62 throughout it, so
    // the first month of entitlement is the next one (20 CFR 404.311(a)(2)), one month less early
    // than eelozano's (59 months at full retirement age 67, not 60; part 1 test
    // `a_claim_at_62_and_a_month_is_59_months_early`). A recorded difference.
    let born_1960 = Date { year: 1960, month: 6, day: 15 };
    let fra_67 =
        [(63, 0.75), (64, 0.80), (65, 13.0 / 15.0), (66, 14.0 / 15.0), (67, 1.0), (68, 1.08), (69, 1.16), (70, 1.24)];
    for (age, expected) in fra_67 {
        let f = claim_factor(born_1960, YearMonth { year: 1960 + age, month: 6 });
        assert!((f - expected).abs() < 1e-9, "1960 at {age}: {f}, eelozano {expected}");
    }
    let born_1950 = Date { year: 1950, month: 6, day: 15 };
    let fra_66 =
        [(63, 0.80), (64, 13.0 / 15.0), (65, 14.0 / 15.0), (66, 1.0), (67, 1.08), (68, 1.16), (69, 1.24), (70, 1.32)];
    for (age, expected) in fra_66 {
        let f = claim_factor(born_1950, YearMonth { year: 1950 + age, month: 6 });
        assert!((f - expected).abs() < 1e-9, "1950 at {age}: {f}, eelozano {expected}");
    }
}
