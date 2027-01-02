//! Tests for the Monte Carlo runner (#33, docs/07 §7.5, §7.7, §14.2 "Determinism" and "Events in
//! Monte Carlo"). Expected figures are worked on paper in the comment above them (R21); where a
//! figure is just one we chose, the test asserts a relation (rule 28).

use std::sync::atomic::Ordering;

use retirecraft_core::Character;
use retirecraft_core::model::account::AllocationRef;
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::event::{Effect, Event, EventCategory};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::stream::{StreamBoundary, StreamDirection};
use retirecraft_core::monte_carlo::{Cancelled, MAX_PATHS, MonteCarloResult, RunControl, monte_carlo};
use retirecraft_core::returns::{FixedReturns, ReturnModel};
use retirecraft_core::sim::simulate;
use retirecraft_core::spending::{GuardrailMeasure, Restore, SpendingRule};

use crate::mc_support::{Table, close, four_years, long_plan, pool, prepared, stochastic, tiers, ym};

#[test]
fn results_are_identical_on_one_two_and_eight_threads() {
    // A guardrail is in the plan so the rule's per-path state is part of what must not depend on
    // the schedule.
    let mut plan = long_plan();
    plan.spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::PlannedPath,
        trigger: 0.85,
        release: 1.0,
        cut: 0.5,
        restore: Restore::InSteps(0.5),
    };
    let run = prepared(&plan);
    let returns = stochastic(&plan, 99);
    let on = |threads: usize| pool(threads).install(|| monte_carlo(&run, &returns, 400, None).expect("runs"));
    let one = on(1);
    assert_eq!(one, on(2));
    assert_eq!(one, on(8));
    // The run is a real mixture of outcomes, so equality is not between two trivial results.
    assert!(one.success_rate > 0.0 && one.success_rate < 1.0, "success rate {}", one.success_rate);
}

#[test]
fn the_same_seed_gives_the_same_result_and_another_seed_a_different_one() {
    let plan = long_plan();
    let run = prepared(&plan);
    let result = |seed: u64| monte_carlo(&run, &stochastic(&plan, seed), 300, None).expect("runs");
    assert_eq!(result(5), result(5));
    assert_ne!(result(5).percentiles, result(6).percentiles);
}

#[test]
fn every_path_has_the_same_event_dates_and_amounts() {
    // R26. A windfall of 1,000 lands in January 2030, period 4 of the plan, on every path; what
    // differs between paths is returns alone.
    let mut plan = long_plan();
    plan.events.push(Event {
        id: "windfall".into(),
        name: "windfall".into(),
        category: EventCategory::Other,
        about: None,
        start: StreamBoundary::Date(ym(2030, 1)),
        end: None,
        effects: vec![Effect::LumpSum {
            direction: StreamDirection::Income,
            amount: 1_000.0,
            real: false,
            character: Character::Windfall,
            account: None,
            counterparty: None,
        }],
        note: String::new(),
    });
    let run = prepared(&plan);
    let returns = stochastic(&plan, 1);
    let first = simulate(&run, &returns, 0);
    let mut net_worths_differ = false;
    for path in 1..40 {
        let other = simulate(&run, &returns, path);
        for (a, b) in first.periods.iter().zip(&other.periods) {
            assert_eq!(a.events_active, b.events_active, "events active, path {path} period {}", a.period);
            assert_eq!(
                a.income_by_stream.get("windfall"),
                b.income_by_stream.get("windfall"),
                "windfall, path {path} period {}",
                a.period
            );
            net_worths_differ |= a.net_worth != b.net_worth;
        }
        assert_eq!(first.one_time, other.one_time, "one-time items, path {path}");
    }
    assert!(net_worths_differ, "the paths should differ in returns, or the test shows nothing");
    for s in &first.periods {
        let expected = if s.period == 4 { Some(1_000.0) } else { None };
        assert_eq!(s.income_by_stream.get("windfall").copied(), expected, "period {}", s.period);
    }
}

#[test]
fn success_rate_percentiles_and_failures_match_a_plan_worked_by_hand() {
    // No returns, so every path is the same. 100,000 and 20,000 spent a year over four years: 80,000,
    // 60,000, 40,000 and 20,000 left, and every path succeeds.
    let plan = four_years();
    let run = prepared(&plan);
    let result = monte_carlo(&run, &FixedReturns::new(tiers(0.0)), 50, None).expect("runs");
    assert_eq!(result.n_paths, 50);
    assert!(close(result.success_rate, 1.0));
    let p50: Vec<f64> = result.percentiles.iter().map(|p| p.p50).collect();
    assert_eq!(p50.len(), 4);
    for (got, want) in p50.iter().zip([80_000.0, 60_000.0, 40_000.0, 20_000.0]) {
        assert!(close(*got, want), "{p50:?}");
    }
    assert!(result.percentiles.iter().all(|p| p.p10 == p.p50 && p.p50 == p.p90), "all paths are the same");
    assert!(result.diagnostics.failed.is_none());

    // With 60,000 instead: 40,000, 20,000, 0, then period 3 needs 20,000 and has none. Every path
    // fails in period 3.
    let mut poor = four_years();
    poor.accounts[0].account.observations[0].balance = 60_000.0;
    let result = monte_carlo(&prepared(&poor), &FixedReturns::new(tiers(0.0)), 50, None).expect("runs");
    assert!(close(result.success_rate, 0.0));
    assert_eq!(result.diagnostics.depletion_histogram, [0, 0, 0, 50]);
    assert_eq!(result.diagnostics.failed.as_ref().map(|g| g.n), Some(50));
    assert!(result.diagnostics.succeeded.is_none());
    assert!(result.cut_share.is_none(), "no path succeeded, so there is no share of them");
}

#[test]
fn the_share_of_successful_paths_with_a_cut_is_reported_beside_the_success_rate() {
    // The four-period plan after a 40% fall in period 0 cuts in periods 1 to 3 and still pays
    // (3,000 is left), so every path succeeds, every successful path cut, in three periods.
    let mut plan = four_years();
    plan.spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::PlannedPath,
        trigger: 0.8,
        release: 0.95,
        cut: 0.5,
        restore: Restore::AtOnce,
    };
    let run = prepared(&plan);
    let bad = monte_carlo(&run, &Table(vec![-0.4, 0.0, 0.0, 0.0]), 20, None).expect("runs");
    assert!(close(bad.success_rate, 1.0));
    assert_eq!(bad.succeeded_with_cut, 20);
    assert_eq!(bad.cut_share, Some(1.0));
    assert_eq!(bad.periods_cut.map(|s| s.p50), Some(3.0));

    // With no fall, nothing is cut.
    let calm = monte_carlo(&run, &Table(vec![]), 20, None).expect("runs");
    assert_eq!(calm.succeeded_with_cut, 0);
    assert_eq!(calm.cut_share, Some(0.0));
    assert_eq!(calm.periods_cut, None);
}

/// The long plan with a guardrail that cuts on some paths and not others, some of which fail.
fn long_plan_with_a_guardrail() -> Plan {
    let mut plan = long_plan();
    plan.spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::PlannedPath,
        trigger: 0.85,
        release: 1.0,
        cut: 0.5,
        restore: Restore::InSteps(0.5),
    };
    plan
}

#[test]
fn each_period_s_share_of_paths_cut_counts_every_path_cut_in_it() {
    // #216: the share is of all the paths that ran, failed ones too, and a period has a share
    // above zero exactly when some path was cut in it.
    let plan = long_plan_with_a_guardrail();
    let run = prepared(&plan);
    let returns = stochastic(&plan, 99);
    let n = 200;
    let result = monte_carlo(&run, &returns, n, None).expect("runs");
    let paths: Vec<_> = (0..u64::from(n)).map(|path| simulate(&run, &returns, path)).collect();
    assert!(
        paths.iter().any(|p| p.depleted_period().is_some() && p.ever_cut()),
        "a failed path was cut, so counting only the successful ones would show"
    );
    let mut some_cut = false;
    for band in &result.percentiles {
        let share = band.cut_share.expect("a rule that acts gives every period a share");
        assert!((0.0..=1.0).contains(&share), "period {}: {share}", band.period);
        let cut = paths.iter().filter(|p| p.periods[band.period].spending_cut > 0.0).count();
        assert!(close(share * f64::from(n), cut as f64), "period {}: {share} of {n} paths, {cut} cut", band.period);
        assert_eq!(share > 0.0, cut > 0, "period {}", band.period);
        some_cut |= cut > 0;
    }
    assert!(some_cut, "the rule cut in some period");
    assert!(result.percentiles.iter().any(|b| b.cut_share == Some(0.0)), "and not in every one");

    let again = monte_carlo(&run, &returns, n, None).expect("runs");
    let shares = |r: &MonteCarloResult| r.percentiles.iter().map(|b| b.cut_share).collect::<Vec<_>>();
    assert_eq!(shares(&result), shares(&again), "the same seed gives the same shares (R6)");
}

#[test]
fn with_no_rule_that_acts_no_period_has_a_share_of_paths_cut() {
    let none = monte_carlo(&prepared(&long_plan()), &stochastic(&long_plan(), 99), 50, None).expect("runs");
    assert!(none.percentiles.iter().all(|b| b.cut_share.is_none()), "no rule");
    let json = serde_json::to_value(&none.percentiles[0]).expect("serialises");
    assert!(json.get("cut_share").is_none(), "and none is written: {json}");

    // A rule the core sets aside (its release on the wrong side of its trigger) does not act, so
    // no share of zero is reported as its verdict.
    let mut plan = long_plan_with_a_guardrail();
    if let SpendingRule::Guardrail { release, .. } = &mut plan.spending_rule {
        *release = 0.5;
    }
    let aside = monte_carlo(&prepared(&plan), &stochastic(&plan, 99), 50, None).expect("runs");
    assert!(aside.percentiles.iter().all(|b| b.cut_share.is_none()), "a rule set aside");
}

#[test]
fn the_path_count_is_held_between_one_and_the_cap() {
    let run = prepared(&four_years());
    let returns = FixedReturns::new(tiers(0.0));
    assert_eq!(monte_carlo(&run, &returns, 0, None).expect("runs").n_paths, 1);
    assert_eq!(monte_carlo(&run, &returns, MAX_PATHS + 5_000, None).expect("runs").n_paths, MAX_PATHS);
}

#[test]
fn progress_counts_each_path_and_a_cancelled_run_stops_early() {
    let plan = long_plan();
    let run = prepared(&plan);
    let returns = stochastic(&plan, 2);

    let control = RunControl::default();
    monte_carlo(&run, &returns, 64, Some(&control)).expect("runs");
    assert_eq!(control.progress.load(Ordering::Relaxed), 64);

    // Cancelled before it starts: nothing runs.
    let control = RunControl::default();
    control.cancel.store(true, Ordering::Relaxed);
    assert_eq!(monte_carlo(&run, &returns, 64, Some(&control)).map(|_| ()), Err(Cancelled));
    assert_eq!(control.progress.load(Ordering::Relaxed), 0);

    // Cancelled part-way, on one thread so the order is plain: the run ends short of its paths.
    struct CancelsAfter<'a> {
        control: &'a RunControl,
        calls: std::sync::atomic::AtomicU32,
    }
    impl ReturnModel for CancelsAfter<'_> {
        fn returns_for(&self, _period: usize, _path: u64) -> StrategyRates {
            if self.calls.fetch_add(1, Ordering::Relaxed) == 100 {
                self.control.cancel.store(true, Ordering::Relaxed);
            }
            tiers(0.0)
        }
    }
    let control = RunControl::default();
    let model = CancelsAfter { control: &control, calls: Default::default() };
    let result = pool(1).install(|| monte_carlo(&run, &model, 500, Some(&control)).map(|_| ()));
    assert_eq!(result, Err(Cancelled));
    assert!(control.progress.load(Ordering::Relaxed) < 500);
}

#[test]
fn hostile_returns_do_not_panic() {
    // A table of values no model should give: the run finishes, whatever it says about them.
    let run = prepared(&four_years());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 1e300] {
        let table = Table(vec![bad, bad, bad, bad]);
        let _ = monte_carlo(&run, &table, 4, None);
    }
}

// The accounts' bands and the sample of whole paths (#662).

fn mixed(paths: u32, seed: u64) -> Result<MonteCarloResult, Cancelled> {
    let plan = long_plan();
    monte_carlo(&prepared(&plan), &stochastic(&plan, seed), paths, None)
}

#[test]
fn the_accounts_percentiles_are_ordered_and_the_outer_pair_is_wider_than_the_inner() {
    let result = mixed(500, 7).expect("runs");
    for p in &result.percentiles {
        let a = &p.accounts;
        let ordered = [a.p2, a.p10, a.p25, a.p50, a.p75, a.p90, a.p98];
        assert!(ordered.windows(2).all(|w| w[0] <= w[1]), "period {}: {ordered:?}", p.period);
    }
    // Early in a plan with varied returns nobody is out of money yet, so the outer pair is wider than the 10th to 90th.
    let early = result.percentiles.get(5).expect("periods");
    assert!(early.accounts.p2 < early.accounts.p10 && early.accounts.p90 < early.accounts.p98);
}

#[test]
fn at_zero_counts_the_paths_out_of_money_and_matches_those_that_ran_short_when_none_recovers() {
    // 60,000 and 20,000 spent a year with no returns: every path is empty from period 2 and fails in period 3.
    let mut poor = four_years();
    poor.accounts[0].account.observations[0].balance = 60_000.0;
    let result = monte_carlo(&prepared(&poor), &FixedReturns::new(tiers(0.0)), 50, None).expect("runs");
    let at_zero: Vec<u32> = result.percentiles.iter().map(|p| p.at_zero).collect();
    assert_eq!(at_zero.first(), Some(&0));
    let failed: u32 = result.diagnostics.depletion_histogram.iter().sum();
    assert_eq!(at_zero.last(), Some(&failed));
    assert_eq!(at_zero.last(), Some(&result.n_paths));
    // Nobody is out of money in the plan that lasts.
    let fine = monte_carlo(&prepared(&four_years()), &FixedReturns::new(tiers(0.0)), 50, None).expect("runs");
    assert!(fine.percentiles.iter().all(|p| p.at_zero == 0));
}

#[test]
fn the_sample_is_the_same_for_the_same_seed_and_differs_for_another() {
    assert_eq!(mixed(400, 3).expect("runs").sample, mixed(400, 3).expect("runs").sample);
    assert_ne!(mixed(400, 3).expect("runs").sample, mixed(400, 4).expect("runs").sample);
}

#[test]
fn every_failed_path_in_the_sample_has_a_period_it_ran_short_in_and_is_empty_by_then() {
    let result = mixed(1_000, 11).expect("runs");
    let failed: Vec<_> = result.sample.iter().filter(|s| s.first_short.is_some()).collect();
    assert!(!failed.is_empty(), "the plan has failures, so the sample has some");
    for path in &failed {
        let short = path.first_short.expect("filtered");
        assert!(
            path.accounts.get(short).is_some_and(|b| *b <= 0.0),
            "rank {}: empty by the period it ran short",
            path.rank
        );
    }
    // Paths that lasted never name a period.
    assert!(result.sample.iter().filter(|s| s.first_short.is_none()).all(|s| s.accounts.iter().all(|b| *b > 0.0)));
}

#[test]
fn the_even_sample_includes_the_lowest_and_highest_end_balance_and_keeps_rank_order() {
    let result = mixed(1_000, 5).expect("runs");
    let ranks: Vec<u32> = result.sample.iter().map(|s| s.rank).collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]), "ordered by rank, no path twice");
    assert_eq!(ranks.first(), Some(&1));
    assert_eq!(ranks.last(), Some(&1_000));
    let ends: Vec<f64> = result.sample.iter().map(|s| s.accounts.last().copied().unwrap_or(f64::NAN)).collect();
    assert!(ends.windows(2).all(|w| w[0] <= w[1]), "a higher rank never has a lower end balance");
    assert!(result.sample.len() <= 2 * retirecraft_core::monte_carlo::SAMPLE_HALF);
    assert!(
        result
            .sample
            .iter()
            .all(|s| s.accounts.len() == result.percentiles.len() && s.withdrawals.len() == s.accounts.len())
    );
}

#[test]
fn a_run_of_a_hundred_paths_or_fewer_is_sampled_whole() {
    let result = mixed(60, 2).expect("runs");
    let ranks: Vec<u32> = result.sample.iter().map(|s| s.rank).collect();
    assert_eq!(ranks, (1..=60).collect::<Vec<u32>>());
}

#[test]
fn with_two_accounts_and_nothing_locked_the_paths_at_zero_are_the_paths_that_ran_short() {
    // 362,086.63 in the aggressive tier and 237,913.37 in the moderate one, no income, proportional drawdown: nothing
    // is locked and no path recovers, so a path that ran short is a path with nothing left. Drawing down in
    // proportion leaves a float remainder of about 1e-12 in one account.
    let mut plan = long_plan();
    plan.accounts[0].account.observations[0].balance = 362_086.63;
    let mut second = plan.accounts[0].clone();
    second.account.id = "second".into();
    second.account.allocation = AllocationRef::Moderate;
    second.account.observations[0].balance = 237_913.37;
    plan.accounts.push(second);
    let result = monte_carlo(&prepared(&plan), &stochastic(&plan, 11), 1_000, None).expect("runs");
    let failed: u32 = result.diagnostics.depletion_histogram.iter().sum();
    assert!(failed > 0 && failed < result.n_paths, "a mixture of outcomes: {failed}");
    let last = result.percentiles.last().expect("periods");
    assert_eq!(last.at_zero, failed);
    let short: Vec<_> = result.sample.iter().filter(|s| s.first_short.is_some()).collect();
    assert!(!short.is_empty());
    for path in short {
        let at = path.first_short.expect("filtered");
        assert!(path.accounts.get(at).is_some_and(|b| *b < 0.5), "rank {}: {:?}", path.rank, path.accounts.get(at));
    }
}

#[test]
fn the_ran_short_half_of_the_sample_adds_the_failed_paths_the_even_spread_missed() {
    let result = mixed(1_000, 11).expect("runs");
    let failed = result.sample.iter().filter(|s| s.first_short.is_some()).count();
    let total_failed: u32 = result.diagnostics.depletion_histogram.iter().sum();
    // The even set is the ranks round(i * 999 / 99) + 1; a failed path in it is not an addition.
    let even_ranks: std::collections::BTreeSet<usize> = (0..100).map(|i| (2 * i * 999 + 99) / 198 + 1).collect();
    let failed_in_even =
        result.sample.iter().filter(|s| s.first_short.is_some() && even_ranks.contains(&(s.rank as usize))).count();
    let added = result.sample.len() - 100;
    assert_eq!(added, (total_failed as usize - failed_in_even).min(100));
    if total_failed as usize - failed_in_even <= 100 {
        assert_eq!(failed, total_failed as usize, "every failed path is in the sample");
    }
    let mut ranks: Vec<u32> = result.sample.iter().map(|s| s.rank).collect();
    ranks.dedup();
    assert_eq!(ranks.len(), result.sample.len(), "no rank twice");
}
