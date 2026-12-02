//! Tests for the back-test mechanism (#33, docs/07 §7.5): a series the user supplied, checked, and
//! the plan replayed from each of its start years. Expected figures are worked on paper in the
//! comment above them (R21). The plan is `mc_support::four_years`: 100,000 at the moderate tier,
//! 20,000 spent a year over four years, no tax. Each tier holds all stocks except the most
//! conservative, which holds none, so the moderate account earns the year's stock return.

use std::sync::atomic::Ordering;

use retirecraft_core::historical::{BacktestResult, CohortStatus, HistoricalYear, History, backtest, backtest_cohort};
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::monte_carlo::{RunControl, RunError};
use retirecraft_flat::FlatPack;

use crate::mc_support::{close, figures, four_years, pool};

fn shares() -> StrategyRates {
    StrategyRates { very_aggressive: 1.0, aggressive: 1.0, moderate: 1.0, conservative: 1.0, very_conservative: 0.0 }
}

/// Years from 2000 with the stock returns given, zero bonds and zero inflation.
#[cfg(test)]
fn series(stocks: &[f64]) -> History {
    let years = stocks
        .iter()
        .zip(2000..)
        .map(|(s, year)| HistoricalYear { year, stocks: *s, bonds: 0.0, inflation: 0.0 })
        .collect();
    History::new("a test file", years).expect("a valid series")
}

#[cfg(test)]
fn run(history: &History) -> BacktestResult {
    let pack = FlatPack::new();
    backtest(&four_years(), &pack, &figures(&pack), history, shares(), None).expect("runs")
}

fn statuses(result: &BacktestResult) -> Vec<CohortStatus> {
    result.cohorts.iter().map(|c| c.status).collect()
}

#[test]
fn each_start_year_is_judged_on_the_years_history_covers() {
    // 2000 falls 50%, then six flat years follow. The cohort starting in 2000: 100,000 less 20,000
    // is 80,000, halved to 40,000; then 20,000; then 0; period 3 needs 20,000 and has none, so it
    // runs short. 2001 and 2002 have four flat years and end with 20,000. 2003, 2004 and 2005 have
    // three, two and one years of history left, and are still paying in full where it ends.
    let history = series(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let result = run(&history);
    use CohortStatus::{Depleted, InProgress, Succeeded};
    assert_eq!(statuses(&result), [Depleted, Succeeded, Succeeded, InProgress, InProgress, InProgress]);
    assert_eq!((result.succeeded, result.depleted, result.in_progress), (2, 1, 3));
    // Decided cohorts: two of three succeeded.
    assert!(close(result.success_rate.expect("some cohort is decided"), 2.0 / 3.0));
    assert_eq!(result.n_periods, 4);
    assert_eq!(result.cohorts[0].depleted_period, Some(3));
    assert_eq!(result.cohorts.iter().map(|c| c.periods_covered).collect::<Vec<_>>(), [4, 4, 4, 3, 2, 1]);
    assert_eq!((result.data_first_year, result.data_last_year), (2000, 2005));
    assert_eq!(result.source, "a test file");

    // The 2001 cohort in today's money: with no inflation, 80,000, 60,000, 40,000 and 20,000.
    let real = &result.cohorts[1].net_worth_real;
    for (got, want) in real.iter().zip([80_000.0, 60_000.0, 40_000.0, 20_000.0]) {
        assert!(close(*got, want), "{real:?}");
    }
    assert!(close(result.cohorts[1].min_net_worth_real, 20_000.0));
    assert!(close(result.cohorts[1].end_net_worth_real, 20_000.0));
}

#[test]
fn a_recent_start_year_that_has_already_run_short_counts_as_failed() {
    // Four years of history, the third falling 90%. The 2002 cohort has two years: 80,000 after
    // the first period falls to 8,000, and the second (a flat year) needs 20,000 of 8,000. It ran
    // short inside the years it covers, so it has failed though history is short of the plan.
    // 2001 runs short in period 2 and 2000 in period 3. Only 2003, with one flat year, is open.
    let result = run(&series(&[0.0, 0.0, -0.9, 0.0]));
    use CohortStatus::{Depleted, InProgress};
    assert_eq!(statuses(&result), [Depleted, Depleted, Depleted, InProgress]);
    assert_eq!(result.cohorts[2].depleted_period, Some(1));
    assert_eq!(result.success_rate, Some(0.0));
}

#[test]
fn what_each_tier_compounded_at_is_the_geometric_mean_after_inflation() {
    // Stocks -50% in one year of six and flat otherwise, with no inflation: the geometric mean is
    // 0.5^(1/6) - 1. The most conservative tier holds no stocks, and bonds earned nothing.
    let result = run(&series(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let expected = 0.5_f64.powf(1.0 / 6.0) - 1.0;
    assert!((result.historical_real_return.moderate - expected).abs() < 1e-12);
    assert_eq!(result.historical_real_return.very_conservative, 0.0);
}

#[test]
fn a_cohort_in_full_has_the_covered_periods_and_the_market_it_earned() {
    let pack = FlatPack::new();
    let history = series(&[0.0, 0.0, -0.9, 0.0]);
    let detail = backtest_cohort(&four_years(), &pack, &figures(&pack), &history, shares(), 2002)
        .expect("runs")
        .expect("2002 is in the history");
    assert_eq!(detail.projection.periods.len(), 2);
    assert_eq!(detail.market.iter().map(|m| m.historical_year).collect::<Vec<_>>(), [2002, 2003]);
    assert!((detail.market[0].tier_returns.moderate + 0.9).abs() < 1e-12);
    assert_eq!(detail.status, CohortStatus::Depleted);
    assert!(backtest_cohort(&four_years(), &pack, &figures(&pack), &history, shares(), 1999).expect("runs").is_none());
}

#[test]
fn the_result_does_not_depend_on_the_thread_count() {
    let history = series(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2, -0.1]);
    let one = pool(1).install(|| run(&history));
    assert_eq!(one, pool(8).install(|| run(&history)));
}

#[test]
fn progress_counts_each_cohort_and_a_cancelled_back_test_stops() {
    let history = series(&[0.0; 6]);
    let pack = FlatPack::new();
    let control = RunControl::default();
    backtest(&four_years(), &pack, &figures(&pack), &history, shares(), Some(&control)).expect("runs");
    assert_eq!(control.progress.load(Ordering::Relaxed), 6);

    control.cancel.store(true, Ordering::Relaxed);
    let result = backtest(&four_years(), &pack, &figures(&pack), &history, shares(), Some(&control));
    assert_eq!(result.map(|_| ()), Err(RunError::Cancelled));
}

#[test]
fn a_series_that_cannot_be_used_is_refused_with_the_place_it_goes_wrong() {
    let year = |year: i32, stocks: f64| HistoricalYear { year, stocks, bonds: 0.0, inflation: 0.0 };
    let issue = |years: Vec<HistoricalYear>| History::new("file", years).expect_err("refused");

    assert_eq!(issue(vec![]).path, "years");
    // A year missing, and one repeated.
    assert_eq!(issue(vec![year(2000, 0.0), year(2002, 0.0)]).path, "years[1].year");
    assert_eq!(issue(vec![year(2000, 0.0), year(2000, 0.0)]).path, "years[1].year");
    // A figure that is not a number, or is a loss of everything or more.
    assert_eq!(issue(vec![year(2000, f64::NAN)]).path, "years[0].stocks");
    assert_eq!(issue(vec![year(2000, 0.0), year(2001, -1.0)]).path, "years[1].stocks");
    let mut bad = year(2000, 0.0);
    bad.inflation = f64::INFINITY;
    assert_eq!(issue(vec![bad]).path, "years[0].inflation");
    assert!(History::new("file", vec![year(2000, 0.1), year(2001, -0.3)]).is_ok());
}

#[test]
fn a_share_in_stocks_outside_zero_to_one_is_refused() {
    // A share of -1 would turn a 50% fall into a 50% gain.
    let pack = FlatPack::new();
    let history = series(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    for bad in [-1.0, 1.5, f64::NAN, f64::INFINITY] {
        let mut share = shares();
        share.aggressive = bad;
        let result = backtest(&four_years(), &pack, &figures(&pack), &history, share, None);
        assert!(
            matches!(result, Err(RunError::Invalid(ref i)) if i[0].code == "stock_share_invalid" && i[0].path == "stock_share.aggressive"),
            "{bad}: {result:?}"
        );
        let one = backtest_cohort(&four_years(), &pack, &figures(&pack), &history, share, 2000);
        assert!(matches!(one, Err(RunError::Invalid(_))), "{bad}");
    }
}
