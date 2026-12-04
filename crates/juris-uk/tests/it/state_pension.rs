//! The State Pension (uk.md §11) as the streams the pack hands the core.
//!
//! R21: each expected value is a worked example uk.md cites, or arithmetic shown step by step from
//! its figures: the full rate £241.30 a week in 2026/27 (§11.1 [S71]); a year of 52 weeks, as
//! gov.uk's 52 weeks of arrears are £241.30 × 52 = £12,547.60 (§11.1 [S80]); N/35 of the full rate
//! for 10 to 34 qualifying years (§11.1 [S76]); and 1/9 of 1% for each whole week deferred, none
//! below 9 weeks (§11.3 [S78; S79]).

use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::stream::{CashFlowStream, GrowthRule, StreamBoundary, StreamKind};
use retirecraft_core::{Character, Date, EntitlementOutput, YearMonth};
use retirecraft_juris_uk::entitlements::{deferral_increment, deferral_weeks, new_state_pension_weekly};
use retirecraft_juris_uk::milestones::state_pension_age;
use serde_json::{Value, json};

use crate::fixture::{date, entitlement, person, plan, prepared, project};

const FULL: f64 = 241.30;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// One person born on `birth` with a State Pension of the facts and decisions given.
fn with_state_pension(birth: Date, facts: Value, policy: Value) -> Plan {
    let mut p = plan(Some("eng"), vec![person("a", birth)]);
    p.entitlements.push(entitlement("sp", "a", "uk.state_pension", facts, policy));
    p
}

fn output(p: &Plan) -> Result<EntitlementOutput, Vec<retirecraft_core::Issue>> {
    prepared(p).map(|r| r.entitlement_streams())
}

fn stream<'a>(out: &'a EntitlementOutput, id: &str) -> Option<&'a CashFlowStream> {
    out.streams.iter().find(|s| s.id == id)
}

fn codes(out: &EntitlementOutput) -> Vec<&'static str> {
    out.warnings.iter().map(|w| w.code).collect()
}

/// Someone born 2 July 1961 reaches State Pension age on their 67th birthday, 2 July 2028 (uk.md
/// §11.2: births from 6 March 1961 to 5 April 1977).
fn born_july_1961() -> Date {
    date(1961, 7, 2)
}

#[test]
fn the_full_rate_for_a_year_is_fifty_two_weeks() {
    // gov.uk [S80]: 52 weeks at £241.30 are £12,547.60.
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL }),
        json!({ "uprating": "none" }),
    );
    let out = output(&p).unwrap();
    let base = stream(&out, "sp").unwrap();
    close(base.annual_amount, 12_547.60);
    assert_eq!(base.character, Character::StatePension);
    // §11.2: undeferred, it starts at the State Pension age milestone.
    assert_eq!(base.start, StreamBoundary::Milestone { who: "a".to_owned(), code: "uk.state_pension_age".to_owned() });
    // §11.7: the person's own, it stops at death with nothing for a survivor.
    assert_eq!(base.end, StreamBoundary::AtDeath("a".to_owned()));
    assert_eq!(base.survivor_percentage, None);
}

#[test]
fn qualifying_years_give_n_thirty_fifths_of_the_full_rate_from_ten_years() {
    // uk.md §11.1, the Verifier's example: 20 years give 20/35 × £241.30 = £137.8857… a week.
    close(new_state_pension_weekly(20, FULL), 20.0 / 35.0 * 241.30);
    close(new_state_pension_weekly(9, FULL), 0.0);
    close(new_state_pension_weekly(35, FULL), FULL);
    close(new_state_pension_weekly(44, FULL), FULL);

    // Qualifying years so far and further years expected add up: 15 + 5 = 20.
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "qualifying_years", "qualifying_years": 15, "further_years": 5 }),
        json!({ "uprating": "none" }),
    );
    close(stream(&output(&p).unwrap(), "sp").unwrap().annual_amount, 20.0 / 35.0 * 241.30 * 52.0);

    // Fewer than 10 pay nothing, and the run says why.
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "qualifying_years", "qualifying_years": 9 }),
        json!({ "uprating": "none" }),
    );
    let out = output(&p).unwrap();
    assert!(stream(&out, "sp").is_none());
    assert!(codes(&out).contains(&"uk.state_pension_too_few_years"), "{:?}", codes(&out));
}

#[test]
fn a_year_of_deferral_adds_the_statute_s_increment() {
    // uk.md §11.3: 52 weeks give 52/900 of the weekly rate, 52/900 × £241.30 = £13.94 a week (the
    // statute, not gov.uk's £13.99; §9 Q22). State Pension age is 2 July 2028; a claim in July
    // 2029 counts the whole weeks to 1 July 2029: 364 days, 52 weeks.
    let spa = state_pension_age(born_july_1961()).unwrap();
    assert_eq!(spa, date(2028, 7, 2));
    assert_eq!(deferral_weeks(spa, ym(2029, 7)), 52);
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL }),
        json!({ "claim": ym(2029, 7), "uprating": "none" }),
    );
    let out = output(&p).unwrap();
    let base = stream(&out, "sp").unwrap();
    assert_eq!(base.start, StreamBoundary::Date(ym(2029, 7)));
    let extra = stream(&out, "sp.deferral").unwrap();
    close(extra.annual_amount, 52.0 / 900.0 * 241.30 * 52.0);
    assert_eq!(((extra.annual_amount / 52.0) * 100.0).round() / 100.0, 13.94);
    assert_eq!(extra.start, StreamBoundary::Date(ym(2029, 7)));
    // §11.3: the increment rises with prices, whatever the base's assumption.
    assert_eq!(extra.growth, GrowthRule::Inflation { floor: None, cap: None });
    assert_eq!(extra.kind, StreamKind::DefinedBenefit);
}

#[test]
fn fewer_than_nine_weeks_of_deferral_add_nothing() {
    // §11.3, s.17(2): an increase below 1% of the weekly rate is not given. A claim in August 2028
    // counts 2 July to 1 August 2028: 30 days, 4 weeks.
    assert_eq!(deferral_weeks(date(2028, 7, 2), ym(2028, 8)), 4);
    assert_eq!(deferral_increment(8), 0.0);
    assert!(deferral_increment(9) > 0.0);
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL }),
        json!({ "claim": ym(2028, 8), "uprating": "none" }),
    );
    assert!(stream(&output(&p).unwrap(), "sp.deferral").is_none());
}

#[test]
fn deferring_longer_never_lowers_the_weekly_amount_at_the_claim() {
    for uprating in [json!({ "uprating": "none" }), json!({ "uprating": "prices" })] {
        let mut previous = 0.0;
        for months in 0..72 {
            let claim = ym(2028, 7).add_months(months);
            let mut policy = uprating.clone();
            policy["claim"] = json!(claim);
            let p =
                with_state_pension(born_july_1961(), json!({ "basis": "forecast", "weekly_forecast": FULL }), policy);
            let out = output(&p).unwrap();
            // The base at the claim, uprated from the plan's start at 2%, and the increment's
            // first payment.
            let years = YearMonth { year: 2026, month: 4 }.months_until(claim) as f64 / 12.0;
            let uprated = if uprating["uprating"] == "prices" { 1.02_f64.powf(years) } else { 1.0 };
            let weekly = stream(&out, "sp").unwrap().annual_amount * uprated
                + stream(&out, "sp.deferral").map_or(0.0, |s| s.annual_amount);
            assert!(weekly >= previous - 1e-9, "claiming in {claim} pays {weekly}, less than {previous}");
            previous = weekly;
        }
    }
}

#[test]
fn a_claim_before_state_pension_age_is_refused() {
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL }),
        json!({ "claim": ym(2028, 6), "uprating": "none" }),
    );
    let issues = prepared(&p).err().unwrap();
    assert!(issues.iter().any(|i| i.code == "uk.state_pension_claim_before_age"), "{issues:?}");
}

#[test]
fn the_state_pension_is_uprated_by_the_scenario_s_assumption() {
    // Someone born 15 May 1958 reached State Pension age on their 66th birthday in May 2024
    // (§11.2), so a forecast of £200 a week pays all of 2026/27: 200 × 52 = £10,400. With prices
    // at 2% a year the next year pays 10,400 × 1.02 = £10,608; at a fixed 5%, 10,400 × 1.05 =
    // £10,920; not uprated, £10,400 again.
    for (uprating, next) in [
        (json!({ "uprating": "prices" }), 10_608.0),
        (json!({ "uprating": "fixed", "uprating_rate": 0.05 }), 10_920.0),
        (json!({ "uprating": "none" }), 10_400.0),
    ] {
        let p =
            with_state_pension(date(1958, 5, 15), json!({ "basis": "forecast", "weekly_forecast": 200.0 }), uprating);
        let run = project(&p).unwrap();
        let paid = |i: usize| run.periods.get(i).and_then(|p| p.income_by_stream.get("sp")).copied().unwrap();
        close(paid(0), 10_400.0);
        close(paid(1), next);
        let codes: Vec<&str> = run.warnings.iter().map(|w| w.code).collect();
        assert!(!codes.contains(&"uk.entitlement_not_modelled"), "{codes:?}");
    }
}

#[test]
fn a_protected_payment_is_paid_on_top_and_rises_with_prices() {
    // §11.1: the protected payment is paid on top of the full rate and uprated by CPI [S71; S72].
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL, "protected_payment": 10.0 }),
        json!({ "uprating": "fixed", "uprating_rate": 0.05 }),
    );
    let out = output(&p).unwrap();
    let protected = stream(&out, "sp.protected").unwrap();
    close(protected.annual_amount, 10.0 * 52.0);
    assert_eq!(protected.growth, GrowthRule::Inflation { floor: None, cap: None });
    assert_eq!(stream(&out, "sp").unwrap().growth, GrowthRule::Fixed(0.05));
}

#[test]
fn deferral_counts_calendar_days_across_a_leap_february_and_never_runs_backwards() {
    // 15 December 2027 to 1 March 2028: 17 days of December (15th to 31st), 31 of January and 29
    // of February 2028, a leap year: 77 days, 11 whole weeks. A year earlier February has 28: 76
    // days, still 10 weeks and 6 days, so 10 weeks.
    assert_eq!(deferral_weeks(date(2027, 12, 15), ym(2028, 3)), 11);
    assert_eq!(deferral_weeks(date(2026, 12, 15), ym(2027, 3)), 10);
    // A claim in the month of State Pension age, or before it, defers nothing.
    assert_eq!(deferral_weeks(date(2028, 7, 2), ym(2028, 7)), 0);
    assert_eq!(deferral_weeks(date(2028, 7, 2), ym(2027, 1)), 0);
}

#[test]
fn a_deferral_increment_is_worked_out_on_the_protected_payment_too() {
    // The UK Verifier's D2 (docs/verifier/uk-2026.md, #173), whose arithmetic is the expected value
    // (R21). Pensions Act 2014 s.17(4) [S78] takes the increment on "the weekly rate of the state
    // pension", which for a pre-2016 record is the transitional rate, s.5(1) and Sch 2 para 4(4)
    // [S130]: the full rate plus the excess, the protected payment. Full rate £241.30 plus £20:
    // £261.30 a week, 52 weeks deferred (born 2 July 1961, claim July 2029): 52/900 × £261.30 × 52
    // = £785.06 a year of increments, a year in all of £261.30 × 52 × (1 + 52/900) = £14,372.66,
    // against £14,312.57 with the increment on the full rate alone.
    let facts = json!({ "basis": "forecast", "weekly_forecast": FULL, "protected_payment": 20.0 });
    let p = with_state_pension(born_july_1961(), facts.clone(), json!({ "claim": ym(2029, 7), "uprating": "none" }));
    let out = output(&p).unwrap();
    // The pack always rises the protected payment by prices (Sch 2 para 4(3); uk.md §11.1), even with
    // the full rate not uprated, so by the claim it is £20 × the growth to then. The increment is on
    // that: 52/900 of £241.30 plus the protected payment so uprated, times 52.
    let years = YearMonth { year: 2026, month: 4 }.months_until(ym(2029, 7)) as f64 / 12.0;
    let at_claim = 1.02_f64.powf(years);
    let increment = stream(&out, "sp.deferral").unwrap();
    close(increment.annual_amount, 52.0 / 900.0 * (FULL + 20.0 * at_claim) * 52.0);

    // s.17(4) takes the rate "immediately before the end of that period": with uprating on, the
    // full rate and the protected payment (Sch 2 para 4(3)) each as they stand at the claim. Both
    // rise by prices here, so the increments are 52/900 of the two together on the same growth.
    let p = with_state_pension(born_july_1961(), facts, json!({ "claim": ym(2029, 7), "uprating": "prices" }));
    let out = output(&p).unwrap();
    let (base, protected) = (stream(&out, "sp").unwrap(), stream(&out, "sp.protected").unwrap());
    assert_eq!(base.growth, protected.growth);
    let increment = stream(&out, "sp.deferral").unwrap();
    close(increment.annual_amount, 52.0 / 900.0 * (base.annual_amount + protected.annual_amount) * at_claim);
}

#[test]
fn a_protected_payment_with_under_nine_weeks_of_deferral_gets_no_increment() {
    // s.17(2) [S78]: an increase below 1% of the weekly rate is not given, protected payment or not.
    // A claim in August 2028 is 4 weeks after State Pension age.
    let p = with_state_pension(
        born_july_1961(),
        json!({ "basis": "forecast", "weekly_forecast": FULL, "protected_payment": 20.0 }),
        json!({ "claim": ym(2028, 8), "uprating": "none" }),
    );
    assert!(stream(&output(&p).unwrap(), "sp.deferral").is_none());
}
