//! Social Security (us.md §12, #82). Every expected value is us.md's own (the §12.2 tables, the
//! §12.3, §12.4 and §12.7 Verifier examples) or arithmetic from the rule it cites, worked step by
//! step in the test (R21).

use std::collections::BTreeMap;

use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::household::Household;
use retirecraft_core::model::price_level::{PriceLevel, PricePath};
use retirecraft_core::model::stream::{CashFlowStream, GrowthRule, StreamBoundary};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{Character, Date, IncomeBreakdown, Jurisdiction, PackState, Rules, YearMonth};
use retirecraft_juris_us::UsPack;
use retirecraft_juris_us::milestones::full_retirement_age;
use retirecraft_juris_us::rules::{Ledger, UsState};
use retirecraft_juris_us::social_security::{
    CLAIM_MONTH_ASSUMED, SOCIAL_SECURITY_SIMPLIFIED, claim_factor, survivor_full_retirement_age, taxable_benefits,
    widow_benefit,
};
use serde_json::{Value, json};

use crate::support::{Who, ctx, figures, household, joint, person, plan, rules, single};

// The base and adjusted base amounts of 26 U.S.C. §86(c) (S47), fixed in the statute and held in the
// figures (us.md §12.7); the tests pass them to `taxable_benefits` directly.
const BASE_SINGLE: f64 = 25_000.0;
const ADJUSTED_BASE_SINGLE: f64 = 34_000.0;
const BASE_JOINT: f64 = 32_000.0;
const ADJUSTED_BASE_JOINT: f64 = 44_000.0;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

/// `who`, who dies at `life_expectancy`.
fn dies_at(id: &'static str, birth: (i32, u8, u8), life_expectancy: u8) -> Who {
    Who { life_expectancy, ..person(id, birth) }
}

/// `h` with a Social Security benefit for `owner`: `facts` and `policy` are its pack data.
fn with_benefit(mut h: Household, owner: &str, facts: Value, policy: Value) -> Household {
    let id = format!("ss_{owner}");
    h.entitlements.push(
        serde_json::from_value(
            json!({ "id": id, "owner": owner, "name": "Social Security", "kind": "us.social_security", "pack": facts }),
        )
        .unwrap(),
    );
    h.scenarios[0].entitlements.insert(id, serde_json::from_value(json!({ "pack": policy })).unwrap());
    h
}

fn claim(year: i32, month: u8) -> Value {
    json!({ "claim_month": { "year": year, "month": month } })
}

fn pia(monthly: f64) -> Value {
    json!({ "benefit_at_full_retirement_age": monthly })
}

fn streams(h: &Household) -> Vec<CashFlowStream> {
    rules(&plan(h)).entitlement_streams().streams
}

fn warning_codes(h: &Household) -> Vec<&'static str> {
    rules(&plan(h)).entitlement_streams().warnings.iter().map(|w| w.code).collect()
}

fn issue_codes(h: &Household) -> Vec<String> {
    UsPack::new().validate(&plan(h), &figures()).into_iter().map(|i| i.code).collect()
}

fn find<'a>(streams: &'a [CashFlowStream], id: &str) -> &'a CashFlowStream {
    streams.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no stream {id} in {streams:?}"))
}

#[test]
fn full_retirement_age_follows_the_us_md_table_for_each_band() {
    // us.md §12.2, own benefit: (year of birth, years, months), mid-year birthdays.
    let own = [
        (1937, 65, 0),
        (1938, 65, 2),
        (1942, 65, 10),
        (1943, 66, 0),
        (1954, 66, 0),
        (1955, 66, 2),
        (1957, 66, 6),
        (1959, 66, 10),
        (1960, 67, 0),
        (1975, 67, 0),
    ];
    for (year, years, months) in own {
        assert_eq!(full_retirement_age(date(year, 6, 15)), (years, months), "own, born {year}");
    }
    // us.md §12.2, survivor benefit.
    let survivor = [
        (1939, 65, 0),
        (1940, 65, 2),
        (1944, 65, 10),
        (1945, 66, 0),
        (1956, 66, 0),
        (1957, 66, 2),
        (1961, 66, 10),
        (1962, 67, 0),
    ];
    for (year, years, months) in survivor {
        assert_eq!(survivor_full_retirement_age(date(year, 6, 15)), (years, months), "survivor, born {year}");
    }
    // §12.2: born on 1 January, in the previous year's row.
    assert_eq!(survivor_full_retirement_age(date(1962, 1, 1)), (66, 10));
}

#[test]
fn claiming_at_62_with_a_full_retirement_age_of_67_pays_70_percent() {
    // us.md §12.3 Verifier example: 60 months early, 36 × 5/9% + 24 × 5/12% = 30%. Born on the
    // 2nd, so the 62nd-birthday month is the first month (§9 Q23) and 60 months before the full
    // retirement age month, June 2032 (67, §12.2).
    let h = with_benefit(
        household(&[person("ann", (1965, 6, 2))], Some("tx"), Vec::new(), single()),
        "ann",
        pia(2_000.0),
        claim(2027, 6),
    );
    let found = streams(&h);
    let own = find(&found, "ss_ann");
    assert!(close(own.annual_amount, 2_000.0 * 12.0 * 0.70), "{}", own.annual_amount);
    assert_eq!(own.start, StreamBoundary::Date(ym(2027, 6)));
    assert_eq!(own.end, StreamBoundary::AtDeath("ann".to_owned()));
    assert_eq!(own.character, Character::StatePension);
}

#[test]
fn claiming_at_70_with_a_full_retirement_age_of_67_pays_124_percent_and_no_later_claim_is_allowed() {
    // us.md §12.4 Verifier example: 36 × 2/3% = 24%.
    let born = (1965, 6, 15);
    let at_70 = with_benefit(
        household(&[person("ann", born)], Some("tx"), Vec::new(), single()),
        "ann",
        pia(2_000.0),
        claim(2035, 6),
    );
    let found = streams(&at_70);
    assert!(close(find(&found, "ss_ann").annual_amount, 2_000.0 * 12.0 * 1.24));
    // §12.4: a claim month after the 70th birthday's is refused.
    let late = with_benefit(
        household(&[person("ann", born)], Some("tx"), Vec::new(), single()),
        "ann",
        pia(2_000.0),
        claim(2035, 7),
    );
    assert!(issue_codes(&late).contains(&"us.claim_after_70".to_owned()), "{:?}", issue_codes(&late));
}

#[test]
fn a_claim_before_the_first_month_is_refused() {
    // §12.3, §9 Q23: born on the 15th, the first month is the one after the 62nd-birthday month.
    let early = with_benefit(
        household(&[person("ann", (1965, 6, 15))], Some("tx"), Vec::new(), single()),
        "ann",
        pia(2_000.0),
        claim(2027, 6),
    );
    assert!(issue_codes(&early).contains(&"us.claim_before_earliest".to_owned()), "{:?}", issue_codes(&early));
}

#[test]
fn claiming_later_never_lowers_the_benefit_and_full_retirement_age_pays_the_pia() {
    for birth in [date(1958, 3, 1), date(1960, 1, 1), date(1962, 11, 2), date(1966, 7, 20)] {
        let first = birth.month_reaching_age(62).unwrap();
        let last = birth.month_reaching_age(70).unwrap();
        let mut previous = 0.0;
        let mut month = first;
        while month <= last {
            let factor = claim_factor(birth, month);
            assert!(factor >= previous, "{birth:?} {month}: {factor} < {previous}");
            assert!(factor > 0.0);
            previous = factor;
            month = month.add_months(1);
        }
        let (years, months) = full_retirement_age(birth);
        let mut at_full = birth.month_reaching_age(years).unwrap().add_months(i64::from(months));
        if birth.day == 1 {
            at_full = at_full.add_months(-1);
        }
        assert!(close(claim_factor(birth, at_full), 1.0), "{birth:?}");
    }
}

/// The benefit of someone already paid $2,000 a month, in each tax year of a run at `prices`.
fn paid_by_year(policy: Value, prices: PriceLevel) -> BTreeMap<i32, f64> {
    let h = with_benefit(
        household(&[person("ann", (1955, 6, 15))], Some("tx"), Vec::new(), single()),
        "ann",
        json!({ "benefit_at_full_retirement_age": 2_000.0, "in_payment": 2_000.0 }),
        policy,
    );
    let p = plan(&h);
    let run = prepare_run(&p, &UsPack::new(), &figures(), &prices).unwrap();
    let projection = simulate(&run, &FixedReturns::new(StrategyRates::default()), 0);
    projection.periods.iter().filter_map(|q| Some((q.tax_year, *q.income_by_stream.get("ss_ann")?))).collect()
}

#[test]
fn the_benefit_does_not_fall_in_a_year_prices_fall() {
    // §12.5 [S55 §415(i)]: no COLA in a year with no CPI rise. Prices fall 3% in 2027, the
    // second period, so 2028's benefit, grown over 2027, is no lower than 2027's.
    let path = PricePath { start: ym(2026, 1), assumed: 0.025, rates: vec![0.025, -0.03, 0.025] };
    let paid = paid_by_year(json!({}), PriceLevel::Path(path));
    assert!(close(paid[&2026], 24_000.0), "{paid:?}");
    assert!(paid[&2028] >= paid[&2027] - 1e-6, "{paid:?}");
}

#[test]
fn the_benefit_rises_each_year_by_the_inflation_path_or_the_fixed_cola_entered() {
    // §12.5: the COLA is the plan's inflation (2.5% here) unless a fixed rate is entered. One
    // year's benefit over the year before's is 1 + the rate.
    let ratio = |policy: Value| {
        let paid = paid_by_year(policy, PriceLevel::Constant(0.025));
        // In payment from the plan start: twelve months of $2,000 in 2026.
        assert!(close(paid[&2026], 24_000.0), "{paid:?}");
        paid[&2027] / paid[&2026]
    };
    assert!(close(ratio(json!({})), 1.025));
    assert!(close(ratio(json!({ "cola_rate": 0.03 })), 1.03));
}

/// A married couple: `a` with a PIA of $3,000 claimed at full retirement age (March 2027, 67), who
/// dies at 75 (March 2035); and `b`, born `b_birth`.
fn couple(
    b_birth: (i32, u8, u8),
    b_benefit: Option<(f64, YearMonth)>,
    a_claim: YearMonth,
    a_birth: (i32, u8, u8),
) -> Household {
    let h = household(&[dies_at("a", a_birth, 75), person("b", b_birth)], Some("tx"), Vec::new(), joint());
    let h = with_benefit(h, "a", pia(3_000.0), claim(a_claim.year, a_claim.month));
    match b_benefit {
        Some((monthly, month)) => with_benefit(h, "b", pia(monthly), claim(month.year, month.month)),
        None => h,
    }
}

#[test]
fn a_survivor_past_full_retirement_age_takes_the_larger_benefit() {
    // a dies in March 2035; b, born 1962, is 72, past the survivor full retirement age (67,
    // §12.2), so the widow(er)'s benefit is a's PIA, $3,000, unreduced (§12.6 [S54 §402(e)(2)(A)]).
    // b's own benefit is $1,000; b is paid the larger from the month after the death.
    let h = couple((1962, 8, 15), Some((1_000.0, ym(2029, 8))), ym(2027, 3), (1960, 3, 15));
    let found = streams(&h);
    let survivor = find(&found, "ss_a.survivor");
    assert_eq!(survivor.owner.as_deref(), Some("b"));
    assert_eq!(survivor.start, StreamBoundary::AtDeath("a".to_owned()));
    assert_eq!(survivor.end, StreamBoundary::AtDeath("b".to_owned()));
    assert!(close(survivor.annual_amount, 3_000.0 * 12.0), "{}", survivor.annual_amount);
    // b's own benefit stops where the survivor benefit starts; a's runs to a's death.
    assert_eq!(find(&found, "ss_b").end, StreamBoundary::AtDeath("a".to_owned()));
    assert_eq!(find(&found, "ss_a").end, StreamBoundary::AtDeath("a".to_owned()));
    // Two unmarried people: no widow(er)'s benefit (§12.6).
    let unmarried = {
        let h =
            household(&[dies_at("a", (1960, 3, 15), 75), person("b", (1962, 8, 15))], Some("tx"), Vec::new(), single());
        with_benefit(h, "a", pia(3_000.0), claim(2027, 3))
    };
    assert!(streams(&unmarried).iter().all(|s| !s.id.contains("survivor")));
}

#[test]
fn a_survivor_of_a_reduced_benefit_gets_at_least_82_and_a_half_percent_of_the_pia() {
    // a, born 2 March 1960, claims at 62 in March 2022: 60 months before full retirement age, 70%
    // of the PIA (§12.3). b is past the survivor full retirement age at the death, so unreduced.
    // §12.6 [S54 §402(e)(2)(D)]: no more than the larger of 70% and 82½% of $3,000 = $2,475.
    let h = couple((1958, 8, 15), None, ym(2022, 3), (1960, 3, 2));
    let found = streams(&h);
    assert!(close(find(&found, "ss_a").annual_amount, 3_000.0 * 0.70 * 12.0));
    assert!(close(find(&found, "ss_a.survivor").annual_amount, 2_475.0 * 12.0));
}

#[test]
fn a_survivor_at_60_is_reduced_by_28_and_a_half_percent_until_their_own_claim() {
    // a dies in March 2035; b, born 15 April 1975, turns 60 in April 2035, the month after. The
    // survivor full retirement age for 1975 is 67 (§12.2), 84 months on, so the reduction is the
    // full 28.5% (§12.6 [S54 §402(q)(9)(B)]): 3,000 × 0.715 = $2,145 a month. b claims their own
    // $2,500 at full retirement age, April 2042 (§12.2), and is then paid the larger.
    let h = couple((1975, 4, 15), Some((2_500.0, ym(2042, 4))), ym(2027, 3), (1960, 3, 15));
    let found = streams(&h);
    let widow = find(&found, "ss_a.survivor");
    assert_eq!(widow.start, StreamBoundary::AtDeath("a".to_owned()));
    assert_eq!(widow.end, StreamBoundary::Date(ym(2042, 4)));
    assert!(close(widow.annual_amount, 2_145.0 * 12.0), "{}", widow.annual_amount);
    let later = find(&found, "ss_b.with_survivor");
    assert_eq!(later.start, StreamBoundary::Date(ym(2042, 4)));
    assert!(close(later.annual_amount, 2_500.0 * 12.0));
    // Their own stream never pays on its own: the survivor benefit came first.
    assert!(found.iter().all(|s| s.id != "ss_b"));
    // A survivor still under 60 waits for 60 (§12.6): b, born 15 September 1980, from September 2040.
    let younger = couple((1980, 9, 15), None, ym(2027, 3), (1960, 3, 15));
    let found = streams(&younger);
    assert_eq!(find(&found, "ss_a.survivor").start, StreamBoundary::Date(ym(2040, 9)));
}

#[test]
fn a_survivor_born_on_the_1st_starts_at_60_in_the_month_before_and_is_reduced_by_exactly_28_and_a_half_percent() {
    // §12.6, the lead's ruling on #82: b, born 1 October 1980, attains 60 on 30 September 2040
    // [S57], so the survivor benefit starts in September 2040. The survivor full retirement age
    // for 1980 is 67 (§12.2), attained on 30 September 2047: 84 months on, the whole span from 60,
    // so the reduction is 28.5% and the benefit 3,000 × 0.715 = $2,145 a month.
    let h = couple((1980, 10, 1), None, ym(2027, 3), (1960, 3, 15));
    let found = streams(&h);
    let survivor = find(&found, "ss_a.survivor");
    assert_eq!(survivor.start, StreamBoundary::Date(ym(2040, 9)));
    assert!(close(survivor.annual_amount, 2_145.0 * 12.0), "{}", survivor.annual_amount);
}

#[test]
fn the_deceaseds_delayed_credits_carry_over_to_the_survivor() {
    // §12.6 [S54 §402(e)(2)(C)]. A benefit claimed at 70 with a full retirement age of 67 is 124%
    // of the PIA (§12.4); the survivor, unreduced for age, gets 3,000 × 1.24 = $3,720.
    assert!(close(widow_benefit(3_000.0, 1.24, 1.0), 3_720.0));
    // a, born 15 March 1960, reaches full retirement age (67) in March 2027 and plans to claim in
    // March 2030, but dies at 68, in March 2028, before claiming. Credits count up to the month
    // before death: March 2027 to February 2028, 12 months × 2/3% = 8%. b, born 1958, is past the
    // survivor full retirement age (66 and 4 months, §12.2), so is paid 3,000 × 1.08 = $3,240.
    let h = household(&[dies_at("a", (1960, 3, 15), 68), person("b", (1958, 8, 15))], Some("tx"), Vec::new(), joint());
    let h = with_benefit(h, "a", pia(3_000.0), claim(2030, 3));
    let found = streams(&h);
    assert!(close(find(&found, "ss_a.survivor").annual_amount, 3_240.0 * 12.0));
    assert!(found.iter().all(|s| s.id != "ss_a"), "a never claimed");
}

#[test]
fn the_tax_path_works_social_security_from_income_after_deferrals() {
    // Single, B = $20,000, wages $40,000, $10,000 deferred to a 401(k) (§11.7). M = 40,000 −
    // 10,000 = 30,000; P = 30,000 + 10,000 = 40,000 > $34,000. First tier min(10,000, 7,500) =
    // 7,500; taxable = min(17,000, 0.85 × 6,000 + min(7,500, 4,500)) = 5,100 + 4,500 = 9,600
    // (§12.7). AGI = 30,000 + 9,600 = $39,600. Working §86 on the gross $40,000 first would give
    // P = 50,000, taxable min(0.85 × 20,000, 0.85 × 16,000 + 4,500) = min(17,000, 18,100) =
    // 17,000, capped at 85% of B (§12.7 [S47 §86(a)(2)]), and 40,000 + 17,000 − 10,000 = $47,000.
    let r = rules(&plan(&household(&[person("ann", (1980, 6, 15))], Some("tx"), Vec::new(), single())));
    let mut held = UsState::default();
    held.ledger
        .insert(("ann".to_owned(), 2026), Ledger { deferrals: 10_000.0, pre_tax: 10_000.0, ..Ledger::default() });
    let state = PackState::new(held);
    let alive = ["ann".to_owned()];
    let paid = income(&[("ann", Character::StatePension, 20_000.0), ("ann", Character::Earnings, 40_000.0)]);
    let result = r.tax(&ctx(2026, &alive, &state), &paid);
    let agi = result.lines.iter().find(|l| l.label_key == "Federal adjusted gross income").unwrap().base;
    assert!(close(agi, 39_600.0), "{agi}");
}

#[test]
fn the_run_names_what_social_security_does_not_model_and_an_assumed_claim_month() {
    let h = with_benefit(
        household(&[person("ann", (1965, 6, 15))], Some("tx"), Vec::new(), single()),
        "ann",
        pia(2_000.0),
        json!({}),
    );
    let codes = warning_codes(&h);
    assert!(codes.contains(&SOCIAL_SECURITY_SIMPLIFIED), "{codes:?}");
    assert!(codes.contains(&CLAIM_MONTH_ASSUMED), "{codes:?}");
    // Claimed at full retirement age (June 2032, §12.2): the PIA itself.
    let found = streams(&h);
    let own = find(&found, "ss_ann");
    assert_eq!(own.start, StreamBoundary::Date(ym(2032, 6)));
    assert!(close(own.annual_amount, 24_000.0));
    assert_eq!(own.growth, GrowthRule::Inflation { floor: Some(0.0), cap: None });
}

#[test]
fn taxable_benefits_follow_each_provisional_income_tier() {
    // us.md §12.7. Single, B = $20,000.
    // P = 10,000 + 10,000 = 20,000 ≤ $25,000: none taxable.
    assert!(close(taxable_benefits(20_000.0, 10_000.0, BASE_SINGLE, ADJUSTED_BASE_SINGLE), 0.0));
    // P = 20,000 + 10,000 = 30,000, between $25,000 and $34,000: min(10,000, 5,000 / 2) = $2,500.
    assert!(close(taxable_benefits(20_000.0, 20_000.0, BASE_SINGLE, ADJUSTED_BASE_SINGLE), 2_500.0));
    // P = 100,000 + 10,000 = 110,000 > $34,000: first tier min(10,000, 42,500) = 10,000;
    // min(17,000, 0.85 × 76,000 + min(10,000, 4,500)) = min(17,000, 69,100) = $17,000, 85% of B.
    assert!(close(taxable_benefits(20_000.0, 100_000.0, BASE_SINGLE, ADJUSTED_BASE_SINGLE), 17_000.0));
    // Joint, the §12.7 Verifier example: B = M = $40,000 gives $19,600.
    assert!(close(taxable_benefits(40_000.0, 40_000.0, BASE_JOINT, ADJUSTED_BASE_JOINT), 19_600.0));
}

#[test]
fn the_taxable_share_never_passes_85_percent_and_never_falls_as_other_income_rises() {
    for benefits in [1_000.0, 12_000.0, 30_000.0, 80_000.0] {
        let mut previous = 0.0;
        for step in 0..400 {
            let other = f64::from(step) * 500.0 - 5_000.0;
            let taxable = taxable_benefits(benefits, other, BASE_JOINT, ADJUSTED_BASE_JOINT);
            assert!(taxable <= 0.85 * benefits + 1e-9, "{benefits} {other}: {taxable}");
            assert!(taxable >= previous - 1e-9, "{benefits} {other}");
            previous = taxable;
        }
    }
}

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

#[test]
fn the_pub_915_worksheet_1_example_taxes_2990_of_5980() {
    // Pub 915 (2026), Worksheet 1, Example 1 [S142]: single; box 5 benefits $5,980; a pension of
    // $18,600, wages of $9,400 and interest of $990, $28,990 in all.
    // Line 1: 5,980. Line 2: 5,980 × 50% = 2,990. Line 3: 28,990. Lines 4, 5: 0.
    // Line 6: 2,990 + 28,990 + 0 + 0 = 31,980. Line 7: 0. Line 8: 31,980 − 0 = 31,980.
    // Line 9: 25,000. Line 10: 31,980 − 25,000 = 6,980. Line 11: 9,000.
    // Line 12: 6,980 − 9,000, not below zero, 0. Line 13: min(6,980, 9,000) = 6,980.
    // Line 14: 6,980 × 50% = 3,490. Line 15: min(2,990, 3,490) = 2,990. Line 16: 0 × 85% = 0.
    // Line 17: 2,990 + 0 = 2,990. Line 18: 5,980 × 85% = 5,083. Line 19: min(2,990, 5,083) = $2,990.
    assert!(close(taxable_benefits(5_980.0, 28_990.0, BASE_SINGLE, ADJUSTED_BASE_SINGLE), 2_990.0));
}

#[test]
fn a_stub_year_scales_the_base_amounts_with_the_brackets() {
    // §3.8 "Stub period": half a year scales the single base amounts to $12,500 and $17,000.
    // B = $10,000 and M = $10,000: P = 15,000, so taxable = min(5,000, (15,000 − 12,500) / 2) =
    // $1,250. A full year's $25,000 base would tax none of it.
    let r = rules(&plan(&household(&[person("ann", (1980, 6, 15))], Some("tx"), Vec::new(), single())));
    let alive = ["ann".to_owned()];
    let state = r.initial_state();
    let mut half = ctx(2026, &alive, &state);
    half.fraction = 0.5;
    let result = r.tax(
        &half,
        &income(&[("ann", Character::StatePension, 10_000.0), ("ann", Character::PensionTaxable, 10_000.0)]),
    );
    let taxable = result.lines.iter().find(|l| l.label_key == "Taxable part of Social Security benefits").unwrap();
    assert!(close(taxable.base, 1_250.0), "{}", taxable.base);
}

#[test]
fn a_joint_return_taxes_the_part_of_the_benefits_the_verifier_example_gives() {
    // §12.7 Verifier example through the return: B = $40,000 and M = $40,000 give $19,600, so AGI
    // is 40,000 + 19,600 = $59,600 (§3.8 steps 3–4).
    let r = rules(&plan(&household(
        &[person("ann", (1970, 2, 1)), person("ben", (1971, 9, 9))],
        Some("tx"),
        Vec::new(),
        joint(),
    )));
    let alive = ["ann".to_owned(), "ben".to_owned()];
    let state = r.initial_state();
    let result = r.tax(
        &ctx(2026, &alive, &state),
        &income(&[
            ("ann", Character::StatePension, 25_000.0),
            ("ben", Character::StatePension, 15_000.0),
            ("ann", Character::PensionTaxable, 40_000.0),
        ]),
    );
    let line = |label: &str| result.lines.iter().find(|l| l.label_key == label).map(|l| l.base);
    assert!(close(line("Taxable part of Social Security benefits").unwrap(), 19_600.0));
    assert!(close(line("Federal adjusted gross income").unwrap(), 59_600.0));
}

#[test]
fn in_the_first_tier_each_extra_dollar_brings_50_cents_of_benefit_into_tax() {
    // Single, under 65, B = $20,000 and M = $20,000: P = $30,000, in the first tier (§12.7). AGI =
    // 20,000 + 2,500 = 22,500; taxable income 22,500 − 16,100 (§3.4) = 6,400, in the 10% band.
    // Each $1 more adds $1.50 to taxable income, so the margin is 1.5 × 10% = 15%.
    let r = rules(&plan(&household(&[person("ann", (1980, 6, 15))], Some("tx"), Vec::new(), single())));
    let alive = ["ann".to_owned()];
    let state = r.initial_state();
    let result = r.tax(
        &ctx(2026, &alive, &state),
        &income(&[("ann", Character::StatePension, 20_000.0), ("ann", Character::PensionTaxable, 20_000.0)]),
    );
    let margin = result.margins.get("ann").unwrap();
    assert!(close(margin.marginal_rate, 0.15), "{}", margin.marginal_rate);
    // P reaches the $34,000 adjusted base after $4,000 more, so the rate changes by then.
    assert!(margin.next_threshold.is_some_and(|d| d <= 4_000.0 + 1e-6), "{:?}", margin.next_threshold);
}
