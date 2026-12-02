// Tests ported and adapted from `crates/engine/src/model/year_month.rs` and
// `crates/engine/src/model/price_level.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Tests for the calendar helpers on `Date`, months, the fiscal-year grid, stream accrual and the
//! price level (#24). `decompose` is #26's and adds its tests elsewhere.

use retirecraft_core::Period;
use retirecraft_core::grid::{MAX_PERIODS, grid, period_index};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel, PricePath, index_to};
use retirecraft_core::model::stream::{
    GrowthRule, StreamKind, compound, growth_anchor, growth_factor, overlap_fraction,
};
use retirecraft_core::time::{Date, FiscalYear, TimeError, YearMonth, days_in_month};

const APRIL: FiscalYear = FiscalYear { start_month: 4 };
const JANUARY: FiscalYear = FiscalYear { start_month: 1 };

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
}

fn path(start: YearMonth, assumed: f64, rates: &[f64]) -> PriceLevel {
    PriceLevel::Path(PricePath { start, assumed, rates: rates.to_vec() })
}

// Months

#[test]
fn month_index_round_trips() {
    for (y, m) in [(1983, 8), (2038, 8), (2000, 1), (1999, 12), (-5, 3)] {
        let month = ym(y, m);
        assert_eq!(YearMonth::from_month_index(month.month_index()), month);
    }
}

#[test]
fn arithmetic_crosses_year_boundaries() {
    let nov = ym(2025, 11);
    assert_eq!(nov.add_months(3), ym(2026, 2));
    assert_eq!(nov.add_months(-10), ym(2025, 1));
    assert_eq!(nov.add_months(-11), ym(2024, 12));
    assert_eq!(nov.add_years(10), ym(2035, 11));
    assert_eq!(ym(1983, 8).months_until(ym(2038, 8)), 55 * 12);
    assert_eq!(ym(2038, 8).months_until(ym(1983, 8)), -55 * 12);
}

#[test]
fn a_month_outside_the_year_is_refused_not_a_panic() {
    assert_eq!(YearMonth::new(2025, 13), Err(TimeError::InvalidMonth { month: 13 }));
    assert_eq!(YearMonth::new(2025, 0), Err(TimeError::InvalidMonth { month: 0 }));
    assert_eq!(YearMonth::new(2025, 12), Ok(ym(2025, 12)));
    // Arithmetic at the edge of the range saturates rather than overflowing.
    assert!(ym(i32::MAX, 12).add_months(1_000) >= ym(i32::MAX, 12));
}

// Dates

#[test]
fn a_date_exists_only_on_the_calendar() {
    assert!(date(2024, 2, 29).exists());
    assert!(!date(2025, 2, 29).exists());
    assert!(!date(1900, 2, 29).exists());
    assert!(date(2000, 2, 29).exists());
    assert!(date(2025, 4, 30).exists());
    assert!(!date(2025, 4, 31).exists());
    assert!(!date(2025, 0, 10).exists());
    assert!(!date(2025, 13, 10).exists());
    assert!(!date(2025, 5, 0).exists());
    assert_eq!(Date::new(2025, 2, 29), Err(TimeError::InvalidDate { year: 2025, month: 2, day: 29 }));
    assert_eq!(Date::new(2024, 2, 29), Ok(date(2024, 2, 29)));
}

#[test]
fn every_month_has_its_last_day_and_no_more() {
    for month in 1..=12 {
        let last = days_in_month(2025, month).expect("a month");
        assert!(date(2025, month, last).exists(), "{month}");
        assert!(!date(2025, month, last + 1).exists(), "{month}");
    }
    assert_eq!(days_in_month(2025, 13), None);
}

#[test]
fn a_leap_day_birthday_is_kept_on_the_28th_in_a_common_year() {
    let born = date(1984, 2, 29);
    assert_eq!(born.anniversary(2025), Some(date(2025, 2, 28)));
    assert_eq!(born.anniversary(2028), Some(date(2028, 2, 29)));
    // The 29 February rule never moves the birthday out of its month, so the month an age is
    // reached is the birth month either way.
    for age in [60, 61, 65] {
        assert_eq!(born.month_reaching_age(age).map(|m| m.month), Some(2));
    }
    // A month end is kept as it is.
    assert_eq!(date(1990, 1, 31).anniversary(2030), Some(date(2030, 1, 31)));
    assert_eq!(date(1990, 4, 30).anniversary(2030), Some(date(2030, 4, 30)));
}

#[test]
fn the_month_an_age_is_reached_is_that_birthday_month() {
    assert_eq!(date(1960, 3, 31).month_reaching_age(66), Some(ym(2026, 3)));
    assert_eq!(date(1960, 12, 1).month_reaching_age(0), Some(ym(1960, 12)));
    // Whatever the day, the same month.
    let (early, late) = (date(1970, 5, 1), date(1970, 5, 31));
    assert_eq!(early.month_reaching_age(65), late.month_reaching_age(65));
}

#[test]
fn helpers_refuse_a_date_that_does_not_exist() {
    let bad = date(2025, 2, 30);
    assert_eq!(bad.anniversary(2030), None);
    assert_eq!(bad.month_reaching_age(65), None);
    assert_eq!(date(i32::MAX, 6, 1).month_reaching_age(65), None);
}

// The fiscal-year grid

fn assert_contiguous(periods: &[Period]) {
    for (n, pair) in periods.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        assert_eq!(a.end, b.start, "period {n} meets the next");
        assert_eq!(b.index, n + 1);
    }
}

#[test]
fn an_april_start_in_an_april_year_has_no_stub() {
    let periods = grid(ym(2026, 4), ym(2030, 8), APRIL);
    assert!(periods.iter().all(|p| p.fraction == 1.0 && p.months() == 12));
    assert_eq!(periods[0].start, ym(2026, 4));
    assert_contiguous(&periods);
}

#[test]
fn a_december_start_in_an_april_year_has_a_four_month_stub() {
    let periods = grid(ym(2026, 12), ym(2030, 8), APRIL);
    let stub = periods[0];
    assert_eq!(stub.months(), 4);
    assert_eq!(stub.end, ym(2027, 4));
    assert_eq!(stub.tax_year, 2026);
    assert!(stub.fraction < 1.0);
    // Everything after the stub is a whole fiscal year.
    assert!(periods[1..].iter().all(|p| p.fraction == 1.0 && p.start.month == 4));
    assert_contiguous(&periods);
    // The fractions add up to the span, with nothing counted twice.
    let span = periods[0].start.months_until(periods[periods.len() - 1].end);
    let total: f64 = periods.iter().map(|p| p.fraction).sum();
    assert!(close(total, span as f64 / 12.0));
}

#[test]
fn a_calendar_year_pack_cuts_at_january() {
    let periods = grid(ym(2026, 10), ym(2029, 6), JANUARY);
    assert_eq!(periods[0].months(), 3);
    assert_eq!(periods[1].start, ym(2027, 1));
    assert_eq!(periods[1].tax_year, 2027);
}

#[test]
fn a_mid_year_death_ends_the_grid_at_that_fiscal_years_end() {
    // A death in September 2040 is in the fiscal year that started in April 2040.
    let periods = grid(ym(2026, 4), ym(2040, 9), APRIL);
    let last = periods[periods.len() - 1];
    assert_eq!(last.end, ym(2041, 4));
    assert!(last.contains(ym(2040, 9)));
    // A death in the fiscal year's first month and in its last end it in the same place: the
    // person is alive in the month of death, so that month's year has its period.
    for death in [ym(2040, 4), ym(2041, 3)] {
        let periods = grid(ym(2026, 4), death, APRIL);
        assert_eq!(periods[periods.len() - 1].end, ym(2041, 4));
    }
    assert_eq!(period_index(&periods, ym(2040, 9)), Some(periods.len() - 1));
    assert_eq!(period_index(&periods, ym(2041, 4)), None);
}

#[test]
fn a_death_before_the_start_gives_no_periods() {
    assert!(grid(ym(2026, 12), ym(2026, 11), APRIL).is_empty());
    // A death in the start month itself is lived in, so the stub exists.
    assert_eq!(grid(ym(2026, 12), ym(2026, 12), APRIL).len(), 1);
}

#[test]
fn a_hostile_horizon_is_bounded_and_the_top_of_the_range_does_not_loop() {
    let far = grid(ym(2026, 4), ym(2_000_000_000, 1), APRIL);
    assert_eq!(far.len(), MAX_PERIODS);
    assert_contiguous(&far);
    // A longer horizon never gives fewer periods than a shorter one, up to the bound.
    let shorter = grid(ym(2026, 4), ym(2100, 1), APRIL);
    assert!(shorter.len() <= far.len());
    // Where the year runs out the grid is cut short, not stuck.
    let top = grid(ym(i32::MAX, 5), ym(i32::MAX, 6), JANUARY);
    assert!(top.len() <= 1);
}

// Stream accrual

#[test]
fn a_stream_accrues_by_its_overlap_with_the_period() {
    let (start, end) = (ym(2026, 4), ym(2027, 4));
    assert_eq!(overlap_fraction(start, end, ym(2020, 1), ym(2040, 1)), 1.0);
    assert_eq!(overlap_fraction(start, end, ym(2030, 1), ym(2040, 1)), 0.0);
    assert_eq!(overlap_fraction(start, end, ym(2020, 1), ym(2026, 10)), 0.5);
    assert_eq!(overlap_fraction(start, end, ym(2026, 10), ym(2040, 1)), 0.5);
    // A window that ends before it starts, or an empty period, accrues nothing.
    assert_eq!(overlap_fraction(start, end, ym(2026, 10), ym(2026, 6)), 0.0);
    assert_eq!(overlap_fraction(start, start, ym(2020, 1), ym(2040, 1)), 0.0);
}

#[test]
fn overlaps_across_the_grid_add_up_to_the_window() {
    let periods = grid(ym(2026, 12), ym(2040, 1), APRIL);
    let (from, to) = (ym(2028, 7), ym(2033, 2));
    let months: f64 = periods.iter().map(|p| overlap_fraction(p.start, p.end, from, to) * p.months() as f64).sum();
    assert!(close(months, from.months_until(to) as f64));
}

#[test]
fn a_stub_earns_its_share_of_a_years_return() {
    assert_eq!(compound(0.07, 1.0), 0.07);
    let four_months = compound(0.07, 4.0 / 12.0);
    assert!(0.0 < four_months && four_months < 0.07);
    // Three stubs of a third of a year make one year.
    assert!(close((1.0 + four_months).powi(3), 1.07));
    // A loss of everything stays a loss of everything: no NaN.
    assert_eq!(compound(-1.5, 0.5), -1.0);
}

#[test]
fn a_defined_benefit_grows_from_its_first_payment_and_other_streams_from_the_plan_start() {
    let plan_start = ym(2026, 12);
    let first = ym(2040, 4);
    assert_eq!(growth_anchor(StreamKind::General, Some(first), plan_start), plan_start);
    assert_eq!(growth_anchor(StreamKind::DefinedBenefit, Some(first), plan_start), first);
    // Already in payment, or not resolvable: from the plan start.
    assert_eq!(growth_anchor(StreamKind::DefinedBenefit, Some(ym(2020, 1)), plan_start), plan_start);
    assert_eq!(growth_anchor(StreamKind::DefinedBenefit, None, plan_start), plan_start);
}

#[test]
fn growth_follows_its_rule() {
    let prices = PriceCurve::new(&PriceLevel::Constant(0.03), APRIL);
    let plain = GrowthRule::Inflation { floor: None, cap: None };
    assert!(close(growth_factor(plain, &prices, 0.0, 10.0), 1.03f64.powi(10)));
    assert!(close(growth_factor(GrowthRule::Fixed(0.05), &prices, 3.0, 2.0), 1.05f64.powi(2)));
    assert_eq!(growth_factor(GrowthRule::None, &prices, 0.0, 10.0), 1.0);
}

#[test]
fn a_capped_stream_never_grows_faster_than_its_cap() {
    let rates = [0.08, 0.01, 0.12, 0.00, 0.06, 0.02, 0.09, 0.03];
    let cap = 0.05;
    let capped = GrowthRule::Inflation { floor: None, cap: Some(cap) };
    let plain = GrowthRule::Inflation { floor: None, cap: None };
    for start in [ym(2026, 4), ym(2026, 12)] {
        let prices = PriceCurve::new(&path(start, 0.10, &rates), APRIL);
        for from in [0.0, 0.25, 1.5, 4.0] {
            for years in [0.25, 1.0, 2.5, 6.0, 9.0] {
                let held = growth_factor(capped, &prices, from, years);
                assert!(held <= (1.0f64 + cap).powf(years) * (1.0 + 1e-12), "{start} {from} {years}");
                assert!(held <= growth_factor(plain, &prices, from, years) * (1.0 + 1e-12), "{start} {from} {years}");
            }
        }
    }
}

#[test]
fn a_floored_stream_never_grows_slower_than_its_floor_and_a_floor_above_the_cap_gives_the_cap() {
    let prices = PriceCurve::new(&path(ym(2026, 4), 0.0, &[0.0, 0.01, 0.04, -0.02]), APRIL);
    let floored = GrowthRule::Inflation { floor: Some(0.025), cap: None };
    for years in [0.5, 1.0, 3.0, 4.0, 7.0] {
        assert!(growth_factor(floored, &prices, 0.0, years) >= 1.025f64.powf(years) * (1.0 - 1e-12), "{years}");
    }
    let inverted = GrowthRule::Inflation { floor: Some(0.05), cap: Some(0.02) };
    assert!(close(growth_factor(inverted, &prices, 0.0, 3.0), 1.02f64.powi(3)));
}

#[test]
fn bounds_wide_enough_to_never_bite_leave_growth_unchanged() {
    let prices = PriceCurve::new(&path(ym(2026, 12), 0.03, &[0.02, 0.07, -0.01, 0.04]), APRIL);
    let wide = GrowthRule::Inflation { floor: Some(-0.5), cap: Some(0.5) };
    let plain = GrowthRule::Inflation { floor: None, cap: None };
    for (from, years) in [(0.0, 2.0), (0.33, 3.0), (1.2, 5.5), (0.0, 0.2)] {
        let (a, b) = (growth_factor(wide, &prices, from, years), growth_factor(plain, &prices, from, years));
        assert!(close(a, b), "{from} {years}");
    }
}

// The price level

#[test]
fn deflators_fall_with_positive_inflation_and_are_one_with_none() {
    for level in [PriceLevel::Constant(0.03), path(ym(2026, 12), 0.02, &[0.04, 0.01, 0.06])] {
        let prices = PriceCurve::new(&level, APRIL);
        let deflators: Vec<f64> = (0..=240).map(|m| prices.deflator(f64::from(m) / 12.0)).collect();
        assert_eq!(deflators[0], 1.0);
        assert!(deflators.windows(2).all(|w| w[1] < w[0]));
    }
    let flat = PriceCurve::new(&PriceLevel::Constant(0.0), APRIL);
    assert!((0..=240).all(|m| flat.deflator(f64::from(m) / 12.0) == 1.0));
}

#[test]
fn with_zero_inflation_nominal_is_real() {
    let nominal = 1_000.0;
    for level in [PriceLevel::Constant(0.0), path(ym(2026, 12), 0.0, &[0.0; 10])] {
        let prices = PriceCurve::new(&level, APRIL);
        for years in [0.0, 0.33, 1.0, 7.5] {
            assert_eq!(nominal * prices.deflator(years), nominal);
        }
        assert_eq!(prices.over_fiscal_years(2026, 2040), 1.0);
    }
}

#[test]
fn a_path_at_one_rate_is_the_constant() {
    let constant = PriceCurve::new(&PriceLevel::Constant(0.03), APRIL);
    for start in [ym(2026, 4), ym(2026, 10)] {
        let curve = PriceCurve::new(&path(start, 0.03, &[0.03; 40]), APRIL);
        for months in 0..600 {
            let t = f64::from(months) / 12.0;
            assert!(close(curve.growth(0.0, t), constant.growth(0.0, t)), "{t}");
            assert!(close(curve.growth(1.25, t), constant.growth(1.25, t)), "{t}");
        }
        for year in 2020..2080 {
            assert!(close(curve.over_fiscal_years(2026, year), constant.over_fiscal_years(2026, year)));
        }
    }
}

#[test]
fn a_stub_period_takes_its_share_of_the_year() {
    // A December start in an April year: period 0 is four months of a 10% year.
    let prices = PriceCurve::new(&path(ym(2026, 12), 0.0, &[0.10, 0.20]), APRIL);
    let stub = 4.0 / 12.0;
    assert!(close(prices.growth(0.0, stub), 1.1f64.powf(stub)));
    // Then a whole 20% year.
    assert!(close(prices.growth(stub, 1.0), 1.2));
    // Past the sequence, the assumed rate: zero.
    assert!(close(prices.growth(1.0 + stub, 5.0), 1.0));
    // Fiscal-year start to fiscal-year start counts whole years, stub or not.
    assert!(close(prices.over_fiscal_years(2026, 2027), 1.1));
    assert!(close(prices.over_fiscal_years(2026, 2028), 1.1 * 1.2));
    assert!(close(prices.over_fiscal_years(2027, 2026), 1.0 / 1.1));
}

#[test]
fn deflation_lowers_the_level() {
    let prices = PriceCurve::new(&path(ym(1930, 1), 0.03, &[-0.06, -0.09]), JANUARY);
    assert!(close(prices.growth(0.0, 2.0), 0.94 * 0.91));
    assert!(close(prices.over_fiscal_years(1929, 1930), 1.03));
    assert!(prices.deflator(2.0) > 1.0);
}

#[test]
fn indexing_steps_down_to_the_statutory_increment() {
    let base = 10_030.0;
    for factor in [1.0, 1.019, 1.1, 1.4] {
        let indexed = index_to(base, 100.0, factor);
        assert!(indexed <= base * factor);
        assert!(base * factor - indexed < 100.0);
        assert_eq!(indexed % 100.0, 0.0);
    }
    // No step, no rounding.
    assert_eq!(index_to(base, 0.0, 1.5), base * 1.5);
}

#[test]
fn growth_over_a_negative_span_is_the_inverse_whether_or_not_it_is_bounded() {
    let level = path(ym(2026, 4), 0.03, &[0.04, 0.05, 0.02]);
    let prices = PriceCurve::new(&level, APRIL);
    let plain = GrowthRule::Inflation { floor: None, cap: None };
    let capped = GrowthRule::Inflation { floor: None, cap: Some(0.1) };
    for (from, years) in [(2.0, -1.0), (1.5, -0.5), (3.0, -3.0)] {
        let back = growth_factor(capped, &prices, from, years);
        let forward = growth_factor(capped, &prices, from + years, -years);
        assert!(close(back * forward, 1.0), "{from} {years}");
        // Never an increase, since prices rose.
        assert!(back < 1.0);
        assert!(close(back, growth_factor(plain, &prices, from, years)), "{from} {years}");
    }
    let constant = PriceCurve::new(&PriceLevel::Constant(0.04), APRIL);
    assert!(growth_factor(capped, &constant, 2.0, -1.0) < 1.0);
}
