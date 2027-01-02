// Ported from `crates/engine/src/sim/monte_carlo.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: a run takes a `PreparedRun` and a path count, and runs at most `MAX_PATHS` paths
// (default `DEFAULT_PATHS`); success is "no period with a shortfall" (§7.7), and the share of
// successful paths with a spending cut is reported beside it (§7.9, §7.7), and each period carries
// the share of all paths cut in it (#216); the seed is the return model's, now `u64`; the
// early-retirement anchor is the first full period at or after the first retirement of the plan's
// people; cancellation and refused inputs are `Cancelled` and
// `RunError`, and nothing panics.
//
//! Monte Carlo (docs/07 §7.5). The ported rayon loop keeps paths in order, so results are
//! identical bit for bit whatever the thread count. [`monte_carlo`] runs the paths of a
//! [`PreparedRun`] under a return model and summarises them: the success rate, the share of
//! successful paths in which a spending rule cut spending, net-worth percentiles and the share of
//! paths cut for each period, and what the failed paths had in common.
//!
//! The default is [`DEFAULT_PATHS`] (1,000) and the cap is [`MAX_PATHS`] (10,000). A run reports
//! progress and can be cancelled through [`RunControl`]. Every path runs the same plan, so the
//! events, their dates and their amounts are the same on every path (R26); only returns differ.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rayon::prelude::*;
use serde::Serialize;

use crate::issue::Issue;
use crate::returns::ReturnModel;
use crate::sim::projection::Projection;
use crate::sim::{PreparedRun, simulate};
use crate::time::YearMonth;

/// The number of paths a run uses when the caller does not say (§7.5).
pub const DEFAULT_PATHS: u32 = 1_000;

/// The most paths one run takes; a larger request is run at this many (§7.5).
pub const MAX_PATHS: u32 = 10_000;

/// The length of the early-retirement window the diagnostics split on, in years: the conventional
/// first five years of the sequence-of-returns framing. Periods are fiscal years, so it is also
/// its length in periods.
pub const EARLY_RETIREMENT_WINDOW_YEARS: u32 = 5;

/// Progress and cancellation for a long run (§7.5, §7.10), shared with the caller.
#[derive(Debug, Default)]
pub struct RunControl {
    /// Paths finished so far.
    pub progress: AtomicU32,
    /// Set by the caller to stop the run.
    pub cancel: AtomicBool,
}

/// A run stopped through [`RunControl::cancel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

/// Why a run did not finish: its inputs were refused, or the caller cancelled it.
#[derive(Clone, Debug, PartialEq)]
pub enum RunError {
    /// The plan, the pack's data or the request were refused, with the issues found.
    Invalid(Vec<Issue>),
    /// The caller cancelled the run.
    Cancelled,
}

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The run was cancelled.")
    }
}

impl std::error::Error for Cancelled {}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(issues) => match issues.first() {
                Some(issue) => write!(f, "The run was refused: {} ({})", issue.message, issue.path),
                None => f.write_str("The run was refused."),
            },
            Self::Cancelled => f.write_str("The run was cancelled."),
        }
    }
}

impl std::error::Error for RunError {}

impl From<Cancelled> for RunError {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

fn is_cancelled(control: Option<&RunControl>) -> bool {
    control.is_some_and(|c| c.cancel.load(Ordering::Relaxed))
}

fn advance(control: Option<&RunControl>) {
    if let Some(c) = control {
        c.progress.fetch_add(1, Ordering::Relaxed);
    }
}

/// Net-worth percentiles across all paths at one period, in nominal money (the convention of
/// `PeriodSnapshot`): the data for a percentile-fan chart.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PeriodPercentiles {
    /// The period's index.
    pub period: usize,
    /// Its first month.
    pub start: YearMonth,
    /// Prices at the period's start relative to the plan start.
    pub deflator: f64,
    /// Prices at the period's end relative to the plan start. The percentiles are of net worth,
    /// an end-of-period figure, so this is what they are divided by for real terms.
    pub deflator_end: f64,
    /// The 10th percentile.
    pub p10: f64,
    /// The 25th percentile.
    pub p25: f64,
    /// The median.
    pub p50: f64,
    /// The 75th percentile.
    pub p75: f64,
    /// The 90th percentile.
    pub p90: f64,
    /// Percentiles of the accounts' balance at the period's end, nominal: net worth without property and debts.
    pub accounts: AccountBands,
    /// How many paths have an accounts' balance at the period's end below [`AT_ZERO_BELOW`]: what rounds to 0 at output.
    /// Balances are never negative. A path that ran short can still hold money in a locked account, and a drained
    /// account can keep a float remainder, so this is not the count of paths that ran short.
    pub at_zero: u32,
    /// The share of all the paths that ran ([`MonteCarloResult::n_paths`]) in which the scenario's spending rule cut
    /// spending in this period (§7.9). It counts every path, the failed ones too, not only the successful ones, so it
    /// does not move with the success rate. `None` when the run has no spending rule that acts: the scenario has none,
    /// or the rule was set aside with a warning because it cannot act; it is then left out when serialised.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_share: Option<f64>,
}

/// Nearest-rank percentiles of the accounts' balance across all paths at one period end, nominal (#662). The outer
/// pair is 2/98: 1/99 is noisy at 1,000 paths.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct AccountBands {
    /// The 2nd percentile.
    pub p2: f64,
    /// The 10th percentile.
    pub p10: f64,
    /// The 25th percentile.
    pub p25: f64,
    /// The median.
    pub p50: f64,
    /// The 75th percentile.
    pub p75: f64,
    /// The 90th percentile.
    pub p90: f64,
    /// The 98th percentile.
    pub p98: f64,
}

/// One path kept whole, as the sample (#662): its accounts' balance and gross withdrawals for each period, nominal.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SampledPath {
    /// 1-based rank over all the paths by the accounts' balance at the plan's end, lowest first; a tie goes to the
    /// lower path index.
    pub rank: u32,
    /// The accounts' balance at each period's end.
    pub accounts: Vec<f64>,
    /// The projection's gross withdrawals in each period (not summed): required withdrawals that are reinvested and
    /// one-time outflows included.
    pub withdrawals: Vec<f64>,
    /// The period the path first ran short in; `None` when it never did.
    pub first_short: Option<usize>,
}

/// Half of the smallest whole unit of money: a balance below it rounds to 0 at output. The core knows no currency, so
/// this is in the plan's own unit.
pub const AT_ZERO_BELOW: f64 = 0.5;

/// The most paths each half of the sample takes: the paths spread evenly by rank, and the ones that ran short.
pub const SAMPLE_HALF: usize = 100;

/// Nearest-rank 10th, 50th and 90th percentiles of one per-path statistic over a group of paths.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// The 10th percentile.
    pub p10: f64,
    /// The median.
    pub p50: f64,
    /// The 90th percentile.
    pub p90: f64,
}

/// Per-path statistics summarised over one group of paths, the failed ones or the successful ones.
/// Every figure describes the paths in the group; none says why they ended up in it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PathGroupStats {
    /// Paths in the group; at least 1, since an empty group is `None` where it is reported.
    pub n: u32,
    /// Net worth at the last period, nominal.
    pub end_net_worth: Spread,
    /// The lowest net worth at any period end, nominal.
    pub min_net_worth: Spread,
    /// Cumulative return over the early-retirement window, as a fraction (0.31 is 31% over the
    /// whole window). Compounded from each period's applied rate, `growth / (net_worth − growth)`,
    /// so a path that ran dry inside the window is not read as one with bad returns; a period with
    /// nothing to grow counts as a factor of one. `None` when the plan has no full period at or
    /// after the first retirement.
    pub early_retirement_return: Option<Spread>,
    /// Gross withdrawals in the first full retirement period over net worth at its start. `None`
    /// when there is no such period or net worth was zero at its start.
    pub withdrawal_rate_at_retirement: Option<Spread>,
}

/// What the failed paths had in common: a description of what the return model produced, not a
/// cause. Everything is anchored on the first retirement, from the first full period at or after
/// it.
///
/// The return model draws each year independently, which under-produces the clustered bad decade
/// that sequence-of-returns risk is, so sequence-shaped failure here is a floor, not an estimate;
/// a back-test is the check on that (§7.5).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MonteCarloDiagnostics {
    /// [`EARLY_RETIREMENT_WINDOW_YEARS`], carried so the interface can name the window.
    pub early_window_years: u32,
    /// The anchor period; `None` when nobody retires within the plan.
    pub retirement_period: Option<usize>,
    /// Failed paths by the period they first ran short, one bucket for each period. It sums to
    /// the number of failed paths.
    pub depletion_histogram: Vec<u32>,
    /// Failures before `retirement_period + early_window_years`, a path that ran short before
    /// retirement included.
    pub early_failures: u32,
    /// Failures after the early window.
    pub late_failures: u32,
    /// Statistics over the paths that ran short; `None` when none did.
    pub failed: Option<PathGroupStats>,
    /// Statistics over the paths that did not; `None` when none did.
    pub succeeded: Option<PathGroupStats>,
    /// The median withdrawal rate at retirement across all paths.
    pub median_withdrawal_rate_at_retirement: Option<f64>,
}

/// The result of a Monte Carlo run (§7.5, §7.7, §7.9).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MonteCarloResult {
    /// The paths that ran: the request, held to `1..=MAX_PATHS`.
    pub n_paths: u32,
    /// The share of paths in which every period paid its tax and its spending in full (§7.7).
    pub success_rate: f64,
    /// The paths that succeeded.
    pub succeeded: u32,
    /// Of the successful paths, how many had spending cut at least once by the scenario's spending
    /// rule. A cut is not a failure (§7.7).
    pub succeeded_with_cut: u32,
    /// `succeeded_with_cut` over `succeeded`; `None` when no path succeeded.
    pub cut_share: Option<f64>,
    /// For the successful paths with a cut, the number of periods in which spending was cut
    /// (§7.9): periods, a stub counts as one; successful paths only. `None` when there were none.
    pub periods_cut: Option<Spread>,
    /// Net-worth percentiles for each period, with the share of paths cut in it.
    pub percentiles: Vec<PeriodPercentiles>,
    /// The shape of the failures.
    pub diagnostics: MonteCarloDiagnostics,
    /// A sample of whole paths, ordered by `rank` (#662). With [`SAMPLE_HALF`] paths or fewer, every path. Otherwise
    /// [`SAMPLE_HALF`] paths spread evenly by rank, at ranks `round(i × (n − 1) / 99) + 1` for `i` in `0..100`, the
    /// lowest and the highest included; then every path that ran short and is not in it, up to [`SAMPLE_HALF`],
    /// spread evenly by rank by the same formula when there are more. It depends only on the paths, so the same run
    /// gives the same sample.
    pub sample: Vec<SampledPath>,
}

/// The plan-level facts every path's summary is measured against, worked out once per run.
struct Anchor {
    /// The first full period at or after the first retirement.
    retirement_period: Option<usize>,
    /// The portfolio at plan start: the net worth "at the start" of period 0.
    opening: f64,
}

impl Anchor {
    fn of(run: &PreparedRun) -> Self {
        let retirement_period = run
            .retirements
            .values()
            .min()
            .and_then(|month| run.periods.iter().find(|p| p.start >= *month && p.fraction >= 1.0).map(|p| p.index));
        Self { retirement_period, opening: run.accounts.iter().map(|a| a.balance).sum() }
    }
}

/// What one path adds to the aggregate; the rest of its projection is dropped at once, since
/// 10,000 paths of snapshots would be gigabytes.
struct PathSummary {
    net_worth: Vec<f64>,
    /// The accounts' balance at each period's end; dropped once the sample is taken.
    accounts: Vec<f64>,
    /// Gross withdrawals in each period; dropped once the sample is taken.
    withdrawals: Vec<f64>,
    depleted_period: Option<usize>,
    min_net_worth: f64,
    end_net_worth: f64,
    periods_cut: usize,
    /// Whether the spending rule cut spending, for each period.
    cut: Vec<bool>,
    early_retirement_return: Option<f64>,
    withdrawal_rate_at_retirement: Option<f64>,
    /// The period timeline, kept from path 0 only: it is the same on every path.
    timeline: Option<Vec<(YearMonth, f64, f64)>>,
}

impl PathSummary {
    fn succeeded(&self) -> bool {
        self.depleted_period.is_none()
    }

    fn of(projection: &Projection, anchor: &Anchor, path: u64) -> Self {
        let periods = &projection.periods;
        let min_net_worth = periods.iter().map(|s| s.net_worth).fold(f64::INFINITY, f64::min);
        let early_retirement_return = anchor.retirement_period.map(|r| {
            periods.iter().skip(r).take(EARLY_RETIREMENT_WINDOW_YEARS as usize).fold(1.0, |factor, s| {
                let before_growth = s.net_worth - s.growth;
                if before_growth > 0.0 { factor * (1.0 + s.growth / before_growth) } else { factor }
            }) - 1.0
        });
        let withdrawal_rate_at_retirement = anchor.retirement_period.and_then(|r| {
            let start = match r.checked_sub(1) {
                None => anchor.opening,
                Some(before) => periods.get(before)?.net_worth,
            };
            let gross: f64 = periods.get(r)?.withdrawals.values().sum();
            (start > 0.0).then(|| gross / start)
        });
        Self {
            net_worth: periods.iter().map(|s| s.net_worth).collect(),
            accounts: periods.iter().map(|s| s.balances.values().sum()).collect(),
            withdrawals: periods.iter().map(|s| s.withdrawals.values().sum()).collect(),
            depleted_period: projection.depleted_period(),
            min_net_worth: if min_net_worth.is_finite() { min_net_worth } else { 0.0 },
            end_net_worth: periods.last().map_or(0.0, |s| s.net_worth),
            periods_cut: projection.periods_cut(),
            cut: periods.iter().map(|s| s.spending_cut > 0.0).collect(),
            early_retirement_return,
            withdrawal_rate_at_retirement,
            timeline: (path == 0).then(|| periods.iter().map(|s| (s.start, s.deflator, s.deflator_end)).collect()),
        }
    }
}

/// Nearest-rank percentile of an already sorted slice; zero for an empty one.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let index = (sorted.len().saturating_sub(1) as f64 * p).round();
    sorted.get(index as usize).copied().unwrap_or(0.0)
}

/// `None` for an empty sample: a spread of zeros would read as a finding.
fn spread(values: impl Iterator<Item = f64>) -> Option<Spread> {
    let mut values: Vec<f64> = values.collect();
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(Spread { p10: percentile(&values, 0.10), p50: percentile(&values, 0.50), p90: percentile(&values, 0.90) })
}

/// The `i`th of `count` ranks (0-based) spread evenly over `total` ranks, 0-based: `round(i × (total − 1) / (count − 1))`.
/// Worked in integers, so the round is half up and exact.
fn spread_rank(i: usize, count: usize, total: usize) -> usize {
    let span = count.saturating_sub(1).max(1);
    (2 * i * total.saturating_sub(1) + span) / (2 * span)
}

/// `count` of `items`, spread evenly from the first to the last, or all of them when there are no more than `count`.
fn spread_evenly<T: Copy>(items: &[T], count: usize) -> Vec<T> {
    if items.len() <= count {
        return items.to_vec();
    }
    (0..count).filter_map(|i| items.get(spread_rank(i, count, items.len())).copied()).collect()
}

/// The sample of whole paths (#662), ordered by rank; see [`MonteCarloResult::sample`].
fn sample(summaries: &[PathSummary]) -> Vec<SampledPath> {
    let ends: Vec<f64> = summaries.iter().map(|s| s.accounts.last().copied().unwrap_or(0.0)).collect();
    // Path indices, lowest end balance first; the sort is stable, so a tie goes to the lower path index.
    let mut by_rank: Vec<usize> = (0..summaries.len()).collect();
    by_rank.sort_by(|a, b| {
        let at = |i: &usize| ends.get(*i).copied().unwrap_or(0.0);
        at(a).total_cmp(&at(b))
    });
    // `chosen[rank]` is whether the path at that 0-based rank is in the sample.
    let mut chosen = vec![false; by_rank.len()];
    for rank in spread_evenly(&(0..by_rank.len()).collect::<Vec<_>>(), SAMPLE_HALF) {
        if let Some(c) = chosen.get_mut(rank) {
            *c = true;
        }
    }
    let short_ranks: Vec<usize> = by_rank
        .iter()
        .enumerate()
        .filter(|(rank, path)| {
            !chosen.get(*rank).copied().unwrap_or(false) && summaries.get(**path).is_some_and(|s| !s.succeeded())
        })
        .map(|(rank, _)| rank)
        .collect();
    for rank in spread_evenly(&short_ranks, SAMPLE_HALF) {
        if let Some(c) = chosen.get_mut(rank) {
            *c = true;
        }
    }
    by_rank
        .iter()
        .enumerate()
        .filter(|(rank, _)| chosen.get(*rank).copied().unwrap_or(false))
        .filter_map(|(rank, path)| {
            let s = summaries.get(*path)?;
            Some(SampledPath {
                rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
                accounts: s.accounts.clone(),
                withdrawals: s.withdrawals.clone(),
                first_short: s.depleted_period,
            })
        })
        .collect()
}

fn group_stats(paths: &[&PathSummary]) -> Option<PathGroupStats> {
    Some(PathGroupStats {
        n: u32::try_from(paths.len()).unwrap_or(u32::MAX),
        end_net_worth: spread(paths.iter().map(|s| s.end_net_worth))?,
        min_net_worth: spread(paths.iter().map(|s| s.min_net_worth))?,
        early_retirement_return: spread(paths.iter().filter_map(|s| s.early_retirement_return)),
        withdrawal_rate_at_retirement: spread(paths.iter().filter_map(|s| s.withdrawal_rate_at_retirement)),
    })
}

fn diagnostics(summaries: &[PathSummary], anchor: &Anchor, n_periods: usize) -> MonteCarloDiagnostics {
    let mut depletion_histogram = vec![0u32; n_periods];
    let (mut early_failures, mut late_failures) = (0u32, 0u32);
    for period in summaries.iter().filter_map(|s| s.depleted_period) {
        if let Some(bucket) = depletion_histogram.get_mut(period) {
            *bucket += 1;
        }
        if let Some(r) = anchor.retirement_period {
            if period < r + EARLY_RETIREMENT_WINDOW_YEARS as usize {
                early_failures += 1;
            } else {
                late_failures += 1;
            }
        }
    }
    let (failed, succeeded): (Vec<&PathSummary>, Vec<&PathSummary>) = summaries.iter().partition(|s| !s.succeeded());
    MonteCarloDiagnostics {
        early_window_years: EARLY_RETIREMENT_WINDOW_YEARS,
        retirement_period: anchor.retirement_period,
        depletion_histogram,
        early_failures,
        late_failures,
        failed: group_stats(&failed),
        succeeded: group_stats(&succeeded),
        median_withdrawal_rate_at_retirement: spread(summaries.iter().filter_map(|s| s.withdrawal_rate_at_retirement))
            .map(|s| s.p50),
    }
}

/// Runs `paths` paths of `run` under `returns` (§7.5), in parallel, and summarises them.
///
/// `paths` is held to `1..=`[`MAX_PATHS`]; [`MonteCarloResult::n_paths`] says how many ran. Path
/// `i` draws from `returns.returns_for(period, i)`, and this function holds no random state, so
/// the result depends on the run, the return model and the path count and on nothing else: it is
/// the same whatever the thread count and the order paths finish in. The paths are collected in
/// index order, counts are integers and percentiles are taken over sorted values, so no floating
/// sum depends on a reduction order.
///
/// With a `control`, each finished path adds one to its progress, and a run whose `cancel` is set
/// returns [`Cancelled`] within a few paths' work rather than after the rest have run.
///
/// # Errors
/// [`Cancelled`] when the control's `cancel` is set before the run finishes.
pub fn monte_carlo(
    run: &PreparedRun,
    returns: &dyn ReturnModel,
    paths: u32,
    control: Option<&RunControl>,
) -> Result<MonteCarloResult, Cancelled> {
    let n_paths = paths.clamp(1, MAX_PATHS);
    if is_cancelled(control) {
        return Err(Cancelled);
    }
    let anchor = Anchor::of(run);
    // `map` and `collect`, not `fold` and `reduce`: the index order is kept, so path `i` is
    // `summaries[i]`. Collecting into a `Result` stops scheduling at the first `Err`.
    let summaries: Vec<PathSummary> = (0..u64::from(n_paths))
        .into_par_iter()
        .map(|path| {
            if is_cancelled(control) {
                return Err(Cancelled);
            }
            let projection = simulate(run, returns, path);
            let summary = PathSummary::of(&projection, &anchor, path);
            advance(control);
            Ok(summary)
        })
        .collect::<Result<_, _>>()?;

    let n_periods = run.periods.len();
    let timeline = summaries.first().and_then(|s| s.timeline.as_deref()).unwrap_or_default();
    // An integer count, deliberately: a floating accumulation would make the rate depend on the
    // order of the sum.
    let succeeded = summaries.iter().filter(|s| s.succeeded()).count();
    let cut: Vec<&PathSummary> = summaries.iter().filter(|s| s.succeeded() && s.periods_cut > 0).collect();
    let has_rule = run.guardrail.is_some();
    let percentiles = timeline
        .iter()
        .enumerate()
        .map(|(period, (start, deflator, deflator_end))| {
            let mut net_worths: Vec<f64> =
                summaries.iter().map(|s| s.net_worth.get(period).copied().unwrap_or(0.0)).collect();
            net_worths.sort_by(f64::total_cmp);
            let mut balances: Vec<f64> =
                summaries.iter().map(|s| s.accounts.get(period).copied().unwrap_or(0.0)).collect();
            balances.sort_by(f64::total_cmp);
            let at_zero = balances.iter().filter(|b| **b < AT_ZERO_BELOW).count();
            // An integer count over every path, as for the success rate.
            let cut_share = has_rule.then(|| {
                let n = summaries.iter().filter(|s| s.cut.get(period).copied().unwrap_or(false)).count();
                n as f64 / f64::from(n_paths)
            });
            PeriodPercentiles {
                period,
                start: *start,
                deflator: *deflator,
                deflator_end: *deflator_end,
                p10: percentile(&net_worths, 0.10),
                p25: percentile(&net_worths, 0.25),
                p50: percentile(&net_worths, 0.50),
                p75: percentile(&net_worths, 0.75),
                p90: percentile(&net_worths, 0.90),
                accounts: AccountBands {
                    p2: percentile(&balances, 0.02),
                    p10: percentile(&balances, 0.10),
                    p25: percentile(&balances, 0.25),
                    p50: percentile(&balances, 0.50),
                    p75: percentile(&balances, 0.75),
                    p90: percentile(&balances, 0.90),
                    p98: percentile(&balances, 0.98),
                },
                at_zero: u32::try_from(at_zero).unwrap_or(u32::MAX),
                cut_share,
            }
        })
        .collect();
    Ok(MonteCarloResult {
        n_paths,
        success_rate: succeeded as f64 / f64::from(n_paths),
        succeeded: u32::try_from(succeeded).unwrap_or(u32::MAX),
        succeeded_with_cut: u32::try_from(cut.len()).unwrap_or(u32::MAX),
        cut_share: (succeeded > 0).then(|| cut.len() as f64 / succeeded as f64),
        periods_cut: spread(cut.iter().map(|s| s.periods_cut as f64)),
        percentiles,
        diagnostics: diagnostics(&summaries, &anchor, n_periods),
        sample: sample(&summaries),
    })
}
