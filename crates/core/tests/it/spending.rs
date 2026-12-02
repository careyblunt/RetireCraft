//! Tests for the guardrail spending rule and for sustainable spending (#33, docs/07 §7.9, §7.10).
//!
//! The rule's cases run the four-period plan of `mc_support::four_years` (100,000 in one account,
//! 10,000 a year essential and 10,000 a year discretionary, no tax) over a table of returns written
//! by hand, so every figure is worked on paper in the comment above it (R21). The deterministic
//! projection the rule measures against earns nothing, so it holds 100,000, 80,000, 60,000 and
//! 40,000 at the start of the four periods and withdraws 20,000 in each.

use retirecraft_core::model::stream::{SpendingClass, StreamBoundary};
use retirecraft_core::monte_carlo::{RunControl, RunError, monte_carlo};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::projection::Projection;
use retirecraft_core::sim::simulate;
use retirecraft_core::spending::{
    GuardrailMeasure, Restore, SearchOutcome, SpendingRule, SpendingScope, SustainableConfig, sustainable_spending,
};
use retirecraft_flat::FlatPack;
use std::sync::atomic::Ordering;

use crate::mc_support::{
    Table, close, expense, figures, four_years, long_plan, prepared, prices, stochastic, tiers, ym,
};

fn guardrail(measure: GuardrailMeasure, trigger: f64, release: f64, cut: f64, restore: Restore) -> SpendingRule {
    SpendingRule::Guardrail { measure, trigger, release, cut, restore }
}

/// A fall of 40% in the first period, then nothing.
fn bad_start() -> Table {
    Table(vec![-0.4, 0.0, 0.0, 0.0])
}

fn run_with(rule: SpendingRule, returns: &Table) -> Projection {
    let mut plan = four_years();
    plan.spending_rule = rule;
    simulate(&prepared(&plan), returns, 0)
}

fn cuts(p: &Projection) -> Vec<f64> {
    p.periods.iter().map(|s| s.spending_cut).collect()
}

fn net_worths(p: &Projection) -> Vec<f64> {
    p.periods.iter().map(|s| s.net_worth).collect()
}

fn assert_all_close(actual: &[f64], expected: &[f64], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: {actual:?} against {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!(close(*a, *e), "{label}: {actual:?} against {expected:?}");
    }
}

#[test]
fn a_cut_is_not_a_failure_and_the_rule_is_what_saves_the_path() {
    // Without a rule: period 0 spends 20,000 and the 80,000 left falls 40% to 48,000. Periods 1
    // and 2 spend 20,000 each: 28,000, then 8,000. Period 3 needs 20,000 and has 8,000: a
    // shortfall of 12,000, so the path fails there.
    let none = run_with(SpendingRule::None, &bad_start());
    assert_all_close(&net_worths(&none), &[48_000.0, 28_000.0, 8_000.0, 0.0], "no rule");
    assert_eq!(none.depleted_period(), Some(3));
    assert!(close(none.periods[3].shortfall, 12_000.0), "shortfall: {}", none.periods[3].shortfall);

    // The rule cuts half the discretionary spending once the portfolio is under 0.8 of the plan.
    // Period 0 is at the plan (100,000 / 100,000 = 1). Period 1 opens at 48,000 against 80,000: 0.6,
    // so it spends 10,000 + 5,000 = 15,000, leaving 33,000. Period 2: 33,000 / 60,000 = 0.55, so
    // 15,000 again: 18,000. Period 3: 18,000 / 40,000 = 0.45, so 15,000: 3,000 is left.
    let rule = guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::AtOnce);
    let cut = run_with(rule, &bad_start());
    assert_all_close(&cuts(&cut), &[0.0, 0.5, 0.5, 0.5], "cut share");
    assert_all_close(&net_worths(&cut), &[48_000.0, 33_000.0, 18_000.0, 3_000.0], "net worth");
    let expenses: Vec<f64> = cut.periods.iter().map(|s| s.expenses).collect();
    assert_all_close(&expenses, &[20_000.0, 15_000.0, 15_000.0, 15_000.0], "expenses");
    assert_eq!(cut.depleted_period(), None, "a cut is not a failure");
    assert!(cut.ever_cut());
    assert_eq!(cut.periods_cut(), 3);
    assert!(!cut.warnings.iter().any(|w| w.code.starts_with("spending_rule")), "{:?}", cut.warnings);
}

#[test]
fn essential_spending_is_never_cut() {
    // A cut of 100% takes all the discretionary spending and none of the essential: periods 1 to 3
    // spend 10,000 each. 48,000 after period 0, then 38,000, 28,000 and 18,000.
    let rule = guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 1.0, Restore::AtOnce);
    let p = run_with(rule, &bad_start());
    for s in &p.periods {
        assert!(close(s.expenses_by_stream["essential"], 10_000.0), "essential in period {}", s.period);
    }
    for s in &p.periods[1..] {
        assert!(close(s.expenses_by_stream["discretionary"], 0.0), "discretionary in period {}", s.period);
    }
    assert_all_close(&net_worths(&p), &[48_000.0, 38_000.0, 28_000.0, 18_000.0], "net worth");

    // With nothing discretionary to cut, the rule has no effect, and says so.
    let mut plan = four_years();
    plan.streams.retain(|s| s.class == SpendingClass::Essential);
    plan.spending_rule = guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::AtOnce);
    let none = simulate(&prepared(&plan), &bad_start(), 0);
    assert!(none.warnings.iter().any(|w| w.code == "spending_rule_nothing_to_cut"), "{:?}", none.warnings);
    assert!(!none.ever_cut());
}

#[test]
fn spending_returns_at_once_or_in_steps_once_the_measure_passes_the_release() {
    // A 40% fall, then a 100% rise. Period 1 opens at 48,000 against 80,000 (0.6) and cuts: 15,000
    // spent, 33,000 left, doubled to 66,000. Period 2 opens at 66,000 against 60,000: 1.1, past the
    // release of 0.95.
    let table = Table(vec![-0.4, 1.0, 0.0, 0.0]);

    // At once: period 2 spends the full 20,000 (46,000 left) and so does period 3 (26,000).
    let at_once = run_with(guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::AtOnce), &table);
    assert_all_close(&cuts(&at_once), &[0.0, 0.5, 0.0, 0.0], "at once");
    assert_all_close(&net_worths(&at_once), &[48_000.0, 66_000.0, 46_000.0, 26_000.0], "at once net worth");

    // In steps of half the cut: period 2 gives back 0.5 of the 0.5 cut, so it still cuts 0.25 and
    // spends 10,000 + 7,500 = 17,500 (48,500 left); period 3 gives back the rest and spends
    // 20,000 (28,500 left).
    let stepped = run_with(guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::InSteps(0.5)), &table);
    assert_all_close(&cuts(&stepped), &[0.0, 0.5, 0.25, 0.0], "in steps");
    assert_all_close(&net_worths(&stepped), &[48_000.0, 66_000.0, 48_500.0, 28_500.0], "in steps net worth");
}

#[test]
fn the_rule_does_nothing_before_the_first_retirement() {
    // Retirement is in January 2028, the start of period 2, which is the reference period. Period 0
    // spends 20,000 and falls to 48,000. Period 1 opens at 48,000 against 80,000, a ratio of 0.6 that
    // would cut, but the rule has not begun: it spends 20,000 and leaves 28,000. Period 2 opens at
    // 28,000 against 60,000 (0.47), so it cuts: 15,000 spent, 13,000 left. Period 3 opens at 13,000
    // against 40,000, cuts, and needs 15,000 of the 13,000: a shortfall of 2,000.
    let mut plan = four_years();
    plan.people[0].policy.retirement = ym(2028, 1);
    plan.spending_rule = guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::AtOnce);
    let p = simulate(&prepared(&plan), &bad_start(), 0);
    assert_all_close(&cuts(&p), &[0.0, 0.0, 0.5, 0.5], "cut share");
    assert!(close(p.periods[3].shortfall, 2_000.0), "shortfall: {}", p.periods[3].shortfall);
}

#[test]
fn the_withdrawal_rate_measure_cuts_when_the_rate_rises_and_stops_at_until() {
    // The plan withdraws 20,000 of 100,000 at the reference point: a rate of 0.2. In period 1 the
    // plan's withdrawal of 20,000 is 20,000 / 48,000 = 0.417 of this path's portfolio, a multiple
    // of 2.08 of the reference rate; period 2 is 20,000 / 33,000 over 0.2, 3.03; period 3 is
    // 20,000 / 18,000 over 0.2, 5.56. All are past a trigger of 1.25, so it cuts as the planned-path
    // rule did, leaving the same 48,000, 33,000, 18,000 and 3,000.
    let measure = GuardrailMeasure::WithdrawalRate { until: None };
    let p = run_with(guardrail(measure, 1.25, 1.1, 0.5, Restore::AtOnce), &bad_start());
    assert_all_close(&cuts(&p), &[0.0, 0.5, 0.5, 0.5], "cut share");
    assert_all_close(&net_worths(&p), &[48_000.0, 33_000.0, 18_000.0, 3_000.0], "net worth");

    // Stopping at January 2028 (the start of period 2): the rule covers periods 0 and 1 only.
    // Period 2 then spends 20,000 of 33,000 (13,000 left) and period 3 needs 20,000 of 13,000: a
    // shortfall of 7,000.
    let measure = GuardrailMeasure::WithdrawalRate { until: Some(StreamBoundary::Date(ym(2028, 1))) };
    let p = run_with(guardrail(measure, 1.25, 1.1, 0.5, Restore::AtOnce), &bad_start());
    assert_all_close(&cuts(&p), &[0.0, 0.5, 0.0, 0.0], "cut share until 2028");
    assert!(close(p.periods[3].shortfall, 7_000.0), "shortfall: {}", p.periods[3].shortfall);
}

#[test]
fn a_rule_that_cannot_act_is_a_warning_and_never_a_panic() {
    for (label, rule) in [
        ("not a number", guardrail(GuardrailMeasure::PlannedPath, f64::NAN, 0.95, 0.5, Restore::AtOnce)),
        ("infinite cut", guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, f64::INFINITY, Restore::AtOnce)),
        ("cut over a whole", guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 1.5, Restore::AtOnce)),
        ("empty steps", guardrail(GuardrailMeasure::PlannedPath, 0.8, 0.95, 0.5, Restore::InSteps(0.0))),
        ("release below trigger", guardrail(GuardrailMeasure::PlannedPath, 0.9, 0.8, 0.5, Restore::AtOnce)),
        (
            "release above trigger",
            guardrail(GuardrailMeasure::WithdrawalRate { until: None }, 1.1, 1.3, 0.5, Restore::AtOnce),
        ),
    ] {
        let p = run_with(rule, &bad_start());
        assert!(p.warnings.iter().any(|w| w.code == "spending_rule_invalid"), "{label}: {:?}", p.warnings);
        assert!(!p.ever_cut(), "{label}");
    }
}

#[test]
fn guardrail_never_lowers_the_success_rate() {
    // Cutting spending leaves every balance at least as high, so on the same paths the rule can
    // only add successes.
    let plain = long_plan();
    let mut ruled = long_plan();
    ruled.spending_rule = guardrail(GuardrailMeasure::PlannedPath, 0.85, 1.0, 0.5, Restore::AtOnce);
    let returns = stochastic(&plain, 7);
    let before = monte_carlo(&prepared(&plain), &returns, 300, None).expect("runs");
    let after = monte_carlo(&prepared(&ruled), &returns, 300, None).expect("runs");
    assert!(after.success_rate >= before.success_rate, "{} against {}", after.success_rate, before.success_rate);
    assert_eq!(before.succeeded_with_cut, 0);
    assert!(after.succeeded_with_cut > 0, "the rule should have cut on some successful path");
}

// ---------------------------------------------------------------------------------------------
// Sustainable spending
// ---------------------------------------------------------------------------------------------

fn search(
    plan: &retirecraft_core::model::plan::Plan,
    returns: &dyn retirecraft_core::returns::ReturnModel,
    config: &SustainableConfig,
) -> Result<retirecraft_core::spending::SustainableSpending, RunError> {
    let pack = FlatPack::new();
    sustainable_spending(plan, &pack, &figures(&pack), &prices(plan), returns, config, None)
}

fn config(target: f64, paths: u32, scope: SpendingScope) -> SustainableConfig {
    SustainableConfig { target, band: vec![], paths, scope, tolerance: 0.0025 }
}

#[test]
fn sustainable_spending_finds_the_level_a_hand_worked_plan_runs_out_at() {
    // No returns, so every path is the same and the success rate is 1 or 0. The account holds
    // 100,000 and the plan runs four years, so spending of S a year lasts exactly when 4 S is at
    // most 100,000: S = 25,000. Spending is 20,000 now, so scaling everything finds the factor
    // 25,000 / 20,000 = 1.25.
    let plan = four_years();
    let zero = FixedReturns::new(tiers(0.0));
    let all = search(&plan, &zero, &config(0.8, 20, SpendingScope::All)).expect("searches");
    assert_eq!(all.chosen.outcome, SearchOutcome::Found);
    assert!((all.chosen.factor - 1.25).abs() < 1e-4, "factor {}", all.chosen.factor);
    assert!((all.chosen.annual_spending - 25_000.0).abs() < 1.0, "spending {}", all.chosen.annual_spending);
    assert!(close(all.chosen.success_rate, 1.0));
    // The plan as it stands: 20,000 a year, which these returns can pay.
    assert!(close(all.current_spending, 20_000.0));
    assert!(close(all.current_success_rate, 1.0));
    assert_eq!(all.first_year, Some(ym(2026, 1)));

    // Scaling only the discretionary 10,000: 10,000 + 10,000 f = 25,000 gives f = 1.5, and the
    // yearly spending is the same 25,000 with the essential 10,000 untouched.
    let some = search(&plan, &zero, &config(0.8, 20, SpendingScope::DiscretionaryOnly)).expect("searches");
    assert!((some.chosen.factor - 1.5).abs() < 1e-4, "factor {}", some.chosen.factor);
    assert!((some.chosen.annual_spending - 25_000.0).abs() < 1.0, "spending {}", some.chosen.annual_spending);
}

#[test]
fn a_target_the_plan_cannot_reach_is_named_not_approximated() {
    // The essential 10,000 a year for four years is 40,000 and the account holds 30,000, so no
    // level of discretionary spending, not even none, pays in full.
    let mut plan = four_years();
    plan.accounts[0].account.observations[0].balance = 30_000.0;
    let zero = FixedReturns::new(tiers(0.0));
    let found = search(&plan, &zero, &config(0.8, 20, SpendingScope::DiscretionaryOnly)).expect("searches");
    assert_eq!(found.chosen.outcome, SearchOutcome::TargetUnreachable);
    assert!(close(found.chosen.factor, 0.0));
    assert!(found.chosen.success_rate < 0.8);
}

#[test]
fn a_plan_that_never_runs_short_reports_the_top_of_the_search() {
    // Income is not modelled here, so spending nothing at all always succeeds: scale only a
    // discretionary stream of 1 against 100,000, which 4,096 times is still 4,096.
    let mut plan = four_years();
    plan.streams = vec![
        expense("essential", 1.0, SpendingClass::Essential),
        expense("discretionary", 1.0, SpendingClass::Discretionary),
    ];
    let zero = FixedReturns::new(tiers(0.0));
    let found = search(&plan, &zero, &config(0.8, 5, SpendingScope::DiscretionaryOnly)).expect("searches");
    assert_eq!(found.chosen.outcome, SearchOutcome::AboveSearchRange);
}

#[test]
fn sustainable_spending_repeats_and_never_rises_with_the_target() {
    let plan = long_plan();
    let returns = stochastic(&plan, 11);
    let again = |target: f64| search(&plan, &returns, &config(target, 150, SpendingScope::All)).expect("searches");
    let first = again(0.8);
    assert_eq!(first, again(0.8), "the same plan gives the same answer");

    let targets = [0.5, 0.7, 0.8, 0.95];
    let levels: Vec<_> = targets.iter().map(|t| again(*t).chosen).collect();
    for pair in levels.windows(2) {
        assert!(
            pair[1].annual_spending <= pair[0].annual_spending,
            "target {} gave {} but {} gave {}",
            pair[0].target,
            pair[0].annual_spending,
            pair[1].target,
            pair[1].annual_spending
        );
    }
    // Each answer reaches its target, and lies within the tolerance of it unless the search ended
    // on its bracket.
    for level in &levels {
        if level.outcome == SearchOutcome::Found {
            assert!(level.success_rate >= level.target, "{level:?}");
        }
    }
}

#[test]
fn the_reported_success_rate_is_what_a_run_at_that_spending_gives() {
    // The answer is a factor on the plan's expense streams. Scale them by hand, run the same paths,
    // and the rate is the one reported.
    let plan = long_plan();
    let returns = stochastic(&plan, 3);
    let found = search(&plan, &returns, &config(0.8, 120, SpendingScope::All)).expect("searches");
    let mut scaled = plan.clone();
    for s in &mut scaled.streams {
        s.annual_amount *= found.chosen.factor;
    }
    let again = monte_carlo(&prepared(&scaled), &returns, 120, None).expect("runs");
    assert!(close(again.success_rate, found.chosen.success_rate), "{} against {:?}", again.success_rate, found.chosen);
}

#[test]
fn the_band_gives_a_level_for_each_target_and_hostile_requests_are_refused() {
    let plan = long_plan();
    let returns = stochastic(&plan, 5);
    let with_band = SustainableConfig { band: vec![0.7, 0.95], paths: 100, ..SustainableConfig::default() };
    let found = search(&plan, &returns, &with_band).expect("searches");
    assert_eq!(found.band.iter().map(|l| l.target).collect::<Vec<_>>(), [0.7, 0.95]);

    for bad in [f64::NAN, 0.0, 1.5, f64::INFINITY] {
        let result = search(&plan, &returns, &SustainableConfig { target: bad, ..config(0.8, 10, SpendingScope::All) });
        assert!(
            matches!(result, Err(RunError::Invalid(ref issues)) if issues[0].path == "target"),
            "{bad}: {result:?}"
        );
    }
}

#[test]
fn a_cancelled_search_stops_with_cancelled() {
    let plan = long_plan();
    let returns = stochastic(&plan, 5);
    let control = RunControl::default();
    control.cancel.store(true, Ordering::Relaxed);
    let pack = FlatPack::new();
    let result = sustainable_spending(
        &plan,
        &pack,
        &figures(&pack),
        &prices(&plan),
        &returns,
        &SustainableConfig::default(),
        Some(&control),
    );
    assert_eq!(result, Err(RunError::Cancelled));
}
