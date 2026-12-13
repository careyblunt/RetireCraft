//! Defined benefit schemes (uk.md §12) as the streams and lump sums the pack hands the core.
//!
//! R21: each expected value is HMRC's own worked example, named where used, or arithmetic shown
//! step by step from what the user enters (§12.1: the scheme's terms are the user's) and the
//! figures uk.md cites: the lump sum allowance £268,275 (§3.3), the valuation factor of 20 in the
//! applicable amount (§12.4 [S49]) and the full State Pension of £241.30 a week (§11.1).

use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::stream::{CashFlowStream, GrowthRule, StreamBoundary, StreamKind};
use retirecraft_core::{
    Character, EntitlementLump, EntitlementOutput, IncomeParts, PackData, PackState, PeriodCtx, PersonId, YearMonth,
};
use retirecraft_juris_uk::entitlements::{bridging_limit, commutation_maximum};
use serde_json::{Value, json};

use crate::fixture::{date, entitlement, person, plan, prepared, project, project_at};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// Someone born 10 April 1966: 65 in April 2031, five years after the plan's start in April 2026.
fn with_db(facts: Value, policy: Value, person_facts: Value) -> Plan {
    let mut a = person("a", date(1966, 4, 10));
    a.person.pack = PackData(person_facts);
    let mut p = plan(Some("eng"), vec![a]);
    p.entitlements.push(entitlement("db", "a", "uk.defined_benefit", facts, policy));
    p
}

fn facts(extra: Value) -> Value {
    let mut base = json!({
        "annual_pension": 10_000.0,
        "normal_pension_age": 65,
        "revaluation": "none",
        "indexation": "none",
    });
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        base.extend(extra.clone());
    }
    base
}

fn output(p: &Plan) -> Result<EntitlementOutput, Vec<retirecraft_core::Issue>> {
    prepared(p).map(|r| r.entitlement_streams())
}

fn stream<'a>(out: &'a EntitlementOutput, id: &str) -> Option<&'a CashFlowStream> {
    out.streams.iter().find(|s| s.id == id)
}

fn amount(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

fn issue_codes(p: &Plan) -> Vec<String> {
    prepared(p).err().unwrap_or_default().into_iter().map(|i| i.code).collect()
}

#[test]
fn a_deferred_pension_is_revalued_to_its_start_then_indexed_in_payment() {
    // §12.2, §12.3, §9 Q24: £10,000 a year in today's money, revalued at a fixed 3% for the five
    // years to April 2031: 10,000 × 1.03^5 = £11,592.74; then indexed at a fixed 2%, so 2032/33
    // pays 11,592.74 × 1.02.
    let p = with_db(
        facts(
            json!({ "revaluation": "fixed", "revaluation_rate": 0.03, "indexation": "fixed", "indexation_rate": 0.02 }),
        ),
        json!({ "lump_sum": "none" }),
        json!({}),
    );
    let out = output(&p).unwrap();
    let db = stream(&out, "db").unwrap();
    let first = 10_000.0 * 1.03_f64.powi(5);
    close(db.annual_amount, first);
    assert_eq!(db.start, StreamBoundary::Date(ym(2031, 4)));
    assert_eq!(db.growth, GrowthRule::Fixed(0.02));
    assert_eq!(db.kind, StreamKind::DefinedBenefit);
    assert_eq!(db.character, Character::DefinedBenefit);

    let run = project(&p).unwrap();
    let paid = |year: i32| {
        run.periods
            .iter()
            .find(|p| p.tax_year == year)
            .and_then(|p| p.income_by_stream.get("db"))
            .copied()
            .unwrap_or(0.0)
    };
    close(paid(2030), 0.0);
    close(paid(2031), first);
    close(paid(2032), first * 1.02);
}

#[test]
fn the_largest_lump_sum_follows_hmrc_s_commutation_example() {
    // PTM063300 example 7 [S49], uk.md §12.4: a factor of 15 on a pension of £30,000 gives at most
    // 20 × 15 × 30,000 / (20 + 3 × 15) = 9,000,000 / 65 = £138,461.54.
    close(commutation_maximum(15.0, 30_000.0, 0.0), 9_000_000.0 / 65.0);
    // The pension left is 30,000 − 138,461.54 / 15 = £20,769.23, and the applicable amount
    // (A + 20 × C) / 4 is then the lump sum itself: it is exactly within it.
    let lump = 9_000_000.0 / 65.0;
    let left = 30_000.0 - lump / 15.0;
    close((lump + 20.0 * left) / 4.0, lump);

    let p = with_db(
        facts(json!({ "annual_pension": 30_000.0, "commutation_factor": 15.0 })),
        json!({ "lump_sum": "maximum" }),
        json!({}),
    );
    let out = output(&p).unwrap();
    close(stream(&out, "db").unwrap().annual_amount, left);
    let (month, paid) = out.lumps.first().unwrap();
    assert_eq!(*month, ym(2031, 4));
    close(paid.amount, lump);
}

#[test]
fn a_chosen_lump_sum_above_the_maximum_is_held_to_it_with_a_warning() {
    let p = with_db(
        facts(json!({ "annual_pension": 30_000.0, "commutation_factor": 15.0 })),
        json!({ "lump_sum": "chosen", "lump_sum_amount": 200_000.0 }),
        json!({}),
    );
    let out = output(&p).unwrap();
    close(out.lumps.first().unwrap().1.amount, 9_000_000.0 / 65.0);
    assert!(out.warnings.iter().any(|w| w.code == "uk.db_lump_sum_above_maximum"));
}

#[test]
fn a_lump_sum_above_the_allowance_left_is_taxed_on_the_excess() {
    // §12.4 example 8 and §9 Q32: with £100,000 of lump sum allowance left, a £105,000 PCLS is
    // tax-free to £100,000 and the other £5,000 is taxed. £100,000 left is £268,275 − £168,275
    // used.
    let p = with_db(
        facts(json!({})),
        json!({ "lump_sum": "none" }),
        json!({ "lump_sum_allowance_used": 168_275.0, "lump_sum_and_death_benefit_allowance_used": 168_275.0 }),
    );
    let r = prepared(&p).unwrap();
    let mut state: PackState = r.initial_state();
    let alive: Vec<PersonId> = vec!["a".to_owned()];
    let lump = EntitlementLump {
        entitlement: "db".to_owned(),
        person: "a".to_owned(),
        amount: 105_000.0,
        tag: "uk.db_commutation",
    };
    let ctx = PeriodCtx {
        period: 5,
        tax_year: 2031,
        start: ym(2031, 4),
        end: ym(2032, 4),
        fraction: 1.0,
        region: Some("eng"),
        alive: &alive,
        state: &state,
    };
    let parts = r.characterise_entitlement_lump(&ctx, &lump);
    close(amount(&parts, &Character::PensionTaxFree), 100_000.0);
    close(amount(&parts, &Character::PensionTaxable), 5_000.0);
    assert!(parts.warnings.iter().any(|w| w.code == "uk.lump_sum_allowance_reached"));
    r.apply(&mut state, &parts.effects);
    let left = r.state_view(&state).into_iter().find(|l| l.label_key == "Lump sum allowance remaining").unwrap();
    close(left.value, 0.0);
}

#[test]
fn a_bridging_pension_stops_at_state_pension_age_within_twice_the_full_rate() {
    // §12.5 [S88]: the step-down may be at most 200% of the full State Pension: 2 × £241.30 × 52
    // = £25,095.20 a year at 2026/27 rates.
    close(bridging_limit(241.30), 25_095.20);
    let p = with_db(facts(json!({ "bridging_pension": 10_000.0 })), json!({ "lump_sum": "none" }), json!({}));
    let out = output(&p).unwrap();
    let bridging = stream(&out, "db.bridging").unwrap();
    close(bridging.annual_amount, 10_000.0);
    assert_eq!(
        bridging.end,
        StreamBoundary::Milestone { who: "a".to_owned(), code: "uk.state_pension_age".to_owned() }
    );

    let over = with_db(facts(json!({ "bridging_pension": 26_000.0 })), json!({ "lump_sum": "none" }), json!({}));
    assert!(issue_codes(&over).contains(&"uk.db_bridging_above_limit".to_owned()));
}

#[test]
fn the_largest_lump_sum_never_gives_up_more_than_the_main_pension() {
    // §12.4, a model rule: the pack commutes only the main pension, so it never offers more than
    // f × g. £10,000 at 12 with £20,000 bridging: the law's 20 × 12 × £30,000 / 56 = £128,571.43
    // would give up £10,714.29 a year, more than the £10,000 there is. The most is 12 × £10,000 =
    // £120,000, within the applicable amount (£120,000 + 20 × £20,000)/4 = £130,000, and no main
    // pension is left.
    close(commutation_maximum(12.0, 10_000.0, 20_000.0), 120_000.0);
    let p = with_db(
        facts(json!({ "commutation_factor": 12.0, "bridging_pension": 20_000.0 })),
        json!({ "lump_sum": "maximum" }),
        json!({}),
    );
    let out = output(&p).unwrap();
    close(out.lumps.first().unwrap().1.amount, 120_000.0);
    close(stream(&out, "db").unwrap().annual_amount, 0.0);
}

#[test]
fn a_bridging_pension_that_stops_within_the_first_year_counts_at_its_full_rate() {
    // §12.4: FA 2004 Sch 29 para 2C(2) [S49] takes C as payable for the 12 months "at the rate at
    // which it is payable on that day". Starting in March 2033, a month before State Pension age
    // (10 April 2033), the bridging pension stops after a month but still counts at £8,000:
    // 20 × 15 × (£30,000 + £8,000) / 65 = £175,384.62.
    let p = with_db(
        facts(json!({ "annual_pension": 30_000.0, "commutation_factor": 15.0, "bridging_pension": 8_000.0 })),
        json!({ "lump_sum": "maximum", "start": ym(2033, 3) }),
        json!({}),
    );
    let out = output(&p).unwrap();
    close(out.lumps.first().unwrap().1.amount, 20.0 * 15.0 * 38_000.0 / 65.0);
}

#[test]
fn a_bridging_pension_that_starts_at_or_after_state_pension_age_is_refused() {
    // §12.5: a bridging pension is paid until State Pension age. Born on 10 April 1966, "a"
    // reaches State Pension age at 67 (§11.2), on 10 April 2033. Starting at 65, in April 2031,
    // it is paid for two years; starting in April 2033 or later it is never paid.
    let bridging = || facts(json!({ "bridging_pension": 10_000.0 }));
    let code = "uk.db_bridging_never_paid".to_owned();
    let at_65 = with_db(bridging(), json!({ "lump_sum": "none" }), json!({}));
    assert!(!issue_codes(&at_65).contains(&code));
    for start in [ym(2033, 4), ym(2034, 4)] {
        let late = with_db(bridging(), json!({ "lump_sum": "none", "start": start }), json!({}));
        assert!(issue_codes(&late).contains(&code), "{start:?}: {:?}", issue_codes(&late));
    }
    // Without a bridging pension a late start is fine.
    let plain = with_db(facts(json!({})), json!({ "lump_sum": "none", "start": ym(2034, 4) }), json!({}));
    assert!(!issue_codes(&plain).contains(&code));
}

#[test]
fn a_start_before_the_minimum_pension_age_or_a_lump_sum_without_a_factor_is_refused() {
    // §12.4: not before the normal minimum pension age (§3.1). A pension already in payment when
    // the plan starts is as entered and not tested.
    let early = with_db(facts(json!({})), json!({ "lump_sum": "none", "start": ym(2020, 4) }), json!({}));
    assert!(issue_codes(&early).is_empty(), "{:?}", issue_codes(&early));
    // Someone born on 1 January 1980 is 47 in April 2027, below 55.
    let mut young = with_db(facts(json!({})), json!({ "lump_sum": "none", "start": ym(2027, 4) }), json!({}));
    young.people[0].person.birth = date(1980, 1, 1);
    assert!(issue_codes(&young).contains(&"uk.db_start_before_minimum_pension_age".to_owned()));

    let no_factor = with_db(facts(json!({})), json!({ "lump_sum": "maximum" }), json!({}));
    assert!(issue_codes(&no_factor).contains(&"uk.db_commutation_factor_missing".to_owned()));
}

#[test]
fn a_start_away_from_the_normal_pension_age_says_the_scheme_s_factor_is_not_applied() {
    let p = with_db(facts(json!({})), json!({ "lump_sum": "none", "start": ym(2030, 4) }), json!({}));
    let out = output(&p).unwrap();
    assert!(out.warnings.iter().any(|w| w.code == "uk.db_retirement_factor_not_applied"));
    close(stream(&out, "db").unwrap().annual_amount, 10_000.0);
}

/// What the deferred DB pension of [`with_db`], £10,000 a year with neither growth entered unless
/// `growth` says, pays in 2031/32 and 2032/33 at `inflation` a year, with the run's warnings.
fn deferred_at(growth: Value, inflation: f64) -> Result<(f64, f64, Vec<&'static str>), Vec<retirecraft_core::Issue>> {
    let mut facts = json!({ "annual_pension": 10_000.0, "normal_pension_age": 65 });
    if let (Some(facts), Some(growth)) = (facts.as_object_mut(), growth.as_object()) {
        facts.extend(growth.clone());
    }
    let run = project_at(&with_db(facts, json!({ "lump_sum": "none" }), json!({})), inflation)?;
    let paid = |year: i32| {
        run.periods
            .iter()
            .find(|p| p.tax_year == year)
            .and_then(|p| p.income_by_stream.get("db"))
            .copied()
            .unwrap_or(0.0)
    };
    Ok((paid(2031), paid(2032), run.warnings.iter().map(|w| w.code).collect()))
}

#[test]
fn revaluation_and_indexation_not_entered_rise_with_inflation_and_the_run_says_so() {
    // uk.md §23.4, decided by the lead: not entered, both "with inflation". £10,000 in today's
    // money, revalued at the plan's 2% for the five years to April 2031: 10,000 × 1.02^5 =
    // £11,040.81; then indexed in payment at 2%, so 2032/33 pays 11,040.81 × 1.02 = £11,261.62.
    let (first, second, codes) = deferred_at(json!({}), 0.02).unwrap();
    close(first, 10_000.0 * 1.02_f64.powi(5));
    close(second, 10_000.0 * 1.02_f64.powi(6));
    assert!(codes.contains(&"uk.revaluation_not_entered"), "{codes:?}");
    assert!(codes.contains(&"uk.indexation_not_entered"), "{codes:?}");
    // Entered, there is nothing to say.
    let (_, _, codes) = deferred_at(json!({ "revaluation": "prices", "indexation": "none" }), 0.02).unwrap();
    assert!(!codes.iter().any(|c| c.ends_with("ation_not_entered")), "{codes:?}");
    // §23.4: a pension already in payment is not revalued, so only its indexation is assumed.
    let mut p = plan(Some("eng"), vec![person("a", date(1955, 4, 10))]);
    let facts = json!({ "annual_pension": 10_000.0, "normal_pension_age": 65 });
    p.entitlements.push(entitlement("db", "a", "uk.defined_benefit", facts, json!({ "lump_sum": "none" })));
    let codes: Vec<&str> = output(&p).unwrap().warnings.iter().map(|w| w.code).collect();
    assert!(!codes.contains(&"uk.revaluation_not_entered"), "{codes:?}");
    assert!(codes.contains(&"uk.indexation_not_entered"), "{codes:?}");
}

#[test]
fn with_prices_falling_a_db_pension_is_neither_revalued_nor_indexed_down() {
    // uk.md §23.4: the pack floors revaluation and indexation with inflation at zero, consistent
    // with Sch 3 [S166] and s.51 [S89], which give only increases. At −2% a year the £10,000 is
    // still £10,000 at its start in April 2031, not 10,000 × 0.98^5 = £9,039.21, and 2032/33 pays
    // £10,000 again, not £9,800. Entered as "with inflation" or not entered.
    for growth in [json!({}), json!({ "revaluation": "prices", "indexation": "prices" })] {
        let (first, second, _) = deferred_at(growth.clone(), -0.02).unwrap();
        close(first, 10_000.0);
        close(second, 10_000.0);
    }
}
