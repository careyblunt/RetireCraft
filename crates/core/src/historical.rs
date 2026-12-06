// Ported from `crates/engine/src/sim/historical.rs` and `HistoricalReturns` in
// `strategies/returns.rs` in eelozano/retirement at 9fa123d47e57d1d917932e8ee9ee00bbceecff3b.
// Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: no embedded data and no parser (the series is already parsed from the user's file by
// `ops`, M2, and checked by `History::new`, which says why a series is refused where eelozano
// asserted); each cohort prepares its own run, since the price level is part of a `PreparedRun`;
// tier mixes are given as `stock_share`, as eelozano's strategies are; the source of the series is
// carried on the result (§7.5); a cohort records whether the spending rule cut (§7.9); progress and
// cancel go through `RunControl`; nothing panics.
//
//! The back-test mechanism (docs/07 §7.5). No historical data ships at 1.0: the core takes a
//! series already parsed from the user's file.
//!
//! Monte Carlo draws each year independently, so it under-produces the clustered bad decade that
//! sequence-of-returns risk is. A back-test replays the decades that happened: the cohort starting
//! in year *Y* runs the plan with period *n* earning year *Y + n*'s returns under year *Y + n*'s
//! inflation. It is the same `simulate`, run once for each start year in the record.
//!
//! A start year too recent for the plan's whole horizon runs out of history before it runs out of
//! plan. If it has already run short by then it has failed: no later year brings a spent portfolio
//! back. If it has not, its outcome is unknown, so it is `InProgress`: counted and shown, and left
//! out of the success rate. The mechanism states what happened in the record, not what will.

use std::sync::atomic::Ordering;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::figures::FiguresTimeline;
use crate::issue::Issue;
use crate::juris::Jurisdiction;
use crate::model::assumptions::{RunKind, StrategyRates};
use crate::model::plan::Plan;
use crate::model::price_level::{PriceLevel, PricePath};
use crate::monte_carlo::{RunControl, RunError};
use crate::returns::ReturnModel;
use crate::sim::projection::Projection;
use crate::sim::{prepare_run, simulate};

/// One year of a user's history file (§7.5).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HistoricalYear {
    /// The calendar year.
    pub year: i32,
    /// The total return on stocks, as a fraction.
    pub stocks: f64,
    /// The total return on bonds, as a fraction.
    pub bonds: f64,
    /// Inflation, as a fraction.
    pub inflation: f64,
}

/// A user's history series, checked: not empty, consecutive years in order, every value a finite
/// fraction above -1 (§7.5). It keeps its source so every back-test result can show it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct History {
    source: String,
    years: Vec<HistoricalYear>,
}

fn refused(path: String, message: &str) -> Issue {
    Issue { code: "history_invalid".to_owned(), path, message: message.to_owned(), citation: None }
}

impl History {
    /// Checks `years` and keeps it with `source`, a description of where it came from, such as the
    /// file's name.
    ///
    /// # Errors
    /// An [`Issue`] (code `history_invalid`) with the path of the first year at fault: the series
    /// is empty, a year does not follow the one before it, or a value is not finite or is -100% or
    /// less.
    pub fn new(source: impl Into<String>, years: Vec<HistoricalYear>) -> Result<Self, Issue> {
        if years.is_empty() {
            return Err(refused("years".to_owned(), "The history has no years."));
        }
        for (i, y) in years.iter().enumerate() {
            let at = |field: &str| format!("years[{i}].{field}");
            for (field, value) in [("stocks", y.stocks), ("bonds", y.bonds), ("inflation", y.inflation)] {
                if !(value.is_finite() && value > -1.0) {
                    return Err(refused(at(field), "A yearly figure must be a number above -100%."));
                }
            }
            let follows = match i.checked_sub(1).and_then(|before| years.get(before)) {
                None => true,
                Some(before) => before.year.checked_add(1) == Some(y.year),
            };
            if !follows {
                return Err(refused(at("year"), "Each year must follow the one before it, with none missing."));
            }
        }
        Ok(Self { source: source.into(), years })
    }

    /// Where the series came from.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The years, oldest first and consecutive.
    pub fn years(&self) -> &[HistoricalYear] {
        &self.years
    }
}

/// Every tier's nominal return in `year`: its share in stocks and the rest in bonds, rebalanced
/// to that mix each year (ported `blend`).
pub fn blend(year: &HistoricalYear, stock_share: &StrategyRates) -> StrategyRates {
    let mix = |share: f64| share * year.stocks + (1.0 - share) * year.bonds;
    StrategyRates {
        very_aggressive: mix(stock_share.very_aggressive),
        aggressive: mix(stock_share.aggressive),
        moderate: mix(stock_share.moderate),
        conservative: mix(stock_share.conservative),
        very_conservative: mix(stock_share.very_conservative),
    }
}

/// Real history, one year for each period: period *n* earns the returns of `years[n]`. Past the end
/// of `years` it answers `fallback`, so a run to the plan's horizon is defined; a cohort reads only
/// the periods history covers. The same on every path (ported `HistoricalReturns`).
#[derive(Clone, Debug)]
pub struct HistoricalReturns<'a> {
    years: &'a [HistoricalYear],
    stock_share: StrategyRates,
    fallback: StrategyRates,
}

impl<'a> HistoricalReturns<'a> {
    /// A model over `years`, each tier holding its `stock_share` in stocks.
    pub fn new(years: &'a [HistoricalYear], stock_share: StrategyRates, fallback: StrategyRates) -> Self {
        Self { years, stock_share, fallback }
    }
}

impl ReturnModel for HistoricalReturns<'_> {
    fn returns_for(&self, period: usize, _path: u64) -> StrategyRates {
        self.years.get(period).map_or(self.fallback, |year| blend(year, &self.stock_share))
    }
}

/// How one start year turned out.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CohortStatus {
    /// Paid its spending in full for the plan's whole horizon.
    Succeeded,
    /// Ran short within the years history covers.
    Depleted,
    /// Still paying in full when history ran out, short of the horizon.
    InProgress,
}

/// One start year, as the overview shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CohortSummary {
    /// The calendar year of the history that period 0 earns.
    pub start_year: i32,
    /// How it turned out.
    pub status: CohortStatus,
    /// The periods history covers: the plan's horizon, or fewer for a recent start year.
    pub periods_covered: u32,
    /// The first period it ran short in, within the covered periods.
    pub depleted_period: Option<u32>,
    /// In how many covered periods the spending rule cut spending (§7.9).
    pub periods_cut: u32,
    /// Net worth at the end of each covered period in plan-start money, deflated by this cohort's
    /// own history: two cohorts' figures are both in today's money, by different roads.
    pub net_worth_real: Vec<f64>,
    /// The last of them.
    pub end_net_worth_real: f64,
    /// The lowest of them.
    pub min_net_worth_real: f64,
}

/// Every start year in the record (§7.5).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BacktestResult {
    /// Where the history came from, shown on every result.
    pub source: String,
    /// The first year of the history.
    pub data_first_year: i32,
    /// The last year of the history.
    pub data_last_year: i32,
    /// The plan's horizon in periods.
    pub n_periods: u32,
    /// Oldest start year first.
    pub cohorts: Vec<CohortSummary>,
    /// How many cohorts succeeded.
    pub succeeded: u32,
    /// How many ran short.
    pub depleted: u32,
    /// How many have no outcome yet.
    pub in_progress: u32,
    /// `succeeded / (succeeded + depleted)`: a recent start year that has already run short counts
    /// against it, and one still going is left out. `None` when no cohort has an outcome.
    pub success_rate: Option<f64>,
    /// What each tier's mix compounded at over the whole record, after inflation: the figure to
    /// hold against the plan's own typed return when the two disagree.
    pub historical_real_return: StrategyRates,
}

/// One period of a cohort's market history.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MarketYear {
    /// The calendar year of the history.
    pub historical_year: i32,
    /// The stock return.
    pub stocks: f64,
    /// The bond return.
    pub bonds: f64,
    /// Inflation.
    pub inflation: f64,
    /// Each tier's nominal return that year, before a stub period's share is taken.
    pub tier_returns: StrategyRates,
}

/// One start year in full, for the ledger.
#[derive(Serialize, Clone, Debug)]
pub struct CohortDetail {
    /// The start year.
    pub start_year: i32,
    /// How it turned out.
    pub status: CohortStatus,
    /// The periods history covers.
    pub periods_covered: u32,
    /// The first period it ran short in.
    pub depleted_period: Option<u32>,
    /// The run, cut to the covered periods.
    pub projection: Projection,
    /// Parallel to `projection.periods`.
    pub market: Vec<MarketYear>,
}

/// The run of the cohort whose period 0 earns `years[0]`: the plan on that history's prices, and
/// how many of its periods history covers.
fn replay(
    plan: &Plan,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    years: &[HistoricalYear],
    stock_share: StrategyRates,
) -> Result<(Projection, usize), Vec<Issue>> {
    let assumed = plan.resolve_assumptions(RunKind::Backtest).map_err(|refused| vec![refused.issue()])?;
    let prices = PriceLevel::Path(PricePath {
        start: plan.start,
        assumed: assumed.inflation,
        rates: years.iter().map(|y| y.inflation).collect(),
    });
    let run = prepare_run(plan, pack, figures, &prices)?;
    let returns = HistoricalReturns::new(years, stock_share, assumed.returns);
    let projection = simulate(&run, &returns, 0);
    let covered = projection.periods.len().min(years.len());
    Ok((projection, covered))
}

fn status(projection: &Projection, covered: usize) -> (CohortStatus, Option<usize>) {
    let depleted = projection.depleted_period().filter(|p| *p < covered);
    let status = match depleted {
        Some(_) => CohortStatus::Depleted,
        None if covered < projection.periods.len() => CohortStatus::InProgress,
        None => CohortStatus::Succeeded,
    };
    (status, depleted)
}

/// Refuses a stock share that is not a fraction from 0 to 1: a share of -1 would turn a crash into a
/// gain (`stock_share_invalid`).
fn check_shares(stock_share: &StrategyRates) -> Result<(), RunError> {
    let tiers = [
        ("very_aggressive", stock_share.very_aggressive),
        ("aggressive", stock_share.aggressive),
        ("moderate", stock_share.moderate),
        ("conservative", stock_share.conservative),
        ("very_conservative", stock_share.very_conservative),
    ];
    let issues: Vec<Issue> = tiers
        .iter()
        .filter(|(_, share)| !(share.is_finite() && (0.0..=1.0).contains(share)))
        .map(|(tier, _)| Issue {
            code: "stock_share_invalid".to_owned(),
            path: format!("stock_share.{tier}"),
            message: "A share in stocks must be a number from 0 to 1.".to_owned(),
            citation: None,
        })
        .collect();
    if issues.is_empty() { Ok(()) } else { Err(RunError::Invalid(issues)) }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// What each tier's mix compounded at over `years`, after inflation: the geometric mean of
/// `(1 + nominal) / (1 + inflation)`, less one.
fn real_return(years: &[HistoricalYear], stock_share: &StrategyRates) -> StrategyRates {
    let n = years.len().max(1) as f64;
    let tier = |share: f64| {
        let log_sum: f64 =
            years.iter().map(|y| ((1.0 + share * y.stocks + (1.0 - share) * y.bonds) / (1.0 + y.inflation)).ln()).sum();
        (log_sum / n).exp() - 1.0
    };
    StrategyRates {
        very_aggressive: tier(stock_share.very_aggressive),
        aggressive: tier(stock_share.aggressive),
        moderate: tier(stock_share.moderate),
        conservative: tier(stock_share.conservative),
        very_conservative: tier(stock_share.very_conservative),
    }
}

/// Runs the plan from every start year in `history`, in parallel and in order (§7.5). Each cohort
/// runs the whole plan on its own years' returns and inflation (a stress test's inflation is laid
/// over them as it is over any price level), and is judged on the periods history covers.
///
/// `stock_share` is each tier's share in stocks, the rest in bonds. With a `control`, each finished
/// cohort adds one to its progress.
///
/// # Errors
/// [`RunError::Invalid`] with the issues `prepare_run` found, or with an `assumption_not_entered`
/// issue when the scenario has a spending rule and the return of a tier an account uses (at the
/// `Median` rate, or its volatility) is not entered (§11.8); or [`RunError::Cancelled`] when the
/// control's `cancel` is set.
pub fn backtest(
    plan: &Plan,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    history: &History,
    stock_share: StrategyRates,
    control: Option<&RunControl>,
) -> Result<BacktestResult, RunError> {
    check_shares(&stock_share)?;
    plan.resolve_assumptions(RunKind::Backtest).map_err(|refused| RunError::Invalid(vec![refused.issue()]))?;
    let years = history.years();
    let cancelled = || control.is_some_and(|c| c.cancel.load(Ordering::Relaxed));
    // Every cohort's outcome is kept, and the first refusal in order is the one reported, so which
    // error comes back does not depend on which thread got there first.
    let outcomes: Vec<Result<(CohortSummary, usize), RunError>> = (0..years.len())
        .into_par_iter()
        .map(|index| {
            if cancelled() {
                return Err(RunError::Cancelled);
            }
            let cohort = years.get(index..).unwrap_or_default();
            let (projection, covered) = replay(plan, pack, figures, cohort, stock_share).map_err(RunError::Invalid)?;
            let (status, depleted) = status(&projection, covered);
            let net_worth_real: Vec<f64> =
                projection.periods.iter().take(covered).map(|s| s.net_worth / s.deflator_end).collect();
            let summary = CohortSummary {
                start_year: cohort.first().map_or(0, |y| y.year),
                status,
                periods_covered: count(covered),
                depleted_period: depleted.map(count),
                periods_cut: count(projection.periods.iter().take(covered).filter(|s| s.spending_cut > 0.0).count()),
                end_net_worth_real: net_worth_real.last().copied().unwrap_or(0.0),
                min_net_worth_real: net_worth_real.iter().copied().reduce(f64::min).unwrap_or(0.0),
                net_worth_real,
            };
            if let Some(c) = control {
                c.progress.fetch_add(1, Ordering::Relaxed);
            }
            Ok((summary, projection.periods.len()))
        })
        .collect();
    if cancelled() {
        return Err(RunError::Cancelled);
    }
    let mut cohorts = Vec::with_capacity(outcomes.len());
    let mut n_periods = 0;
    for outcome in outcomes {
        let (summary, periods) = outcome?;
        n_periods = periods;
        cohorts.push(summary);
    }
    let tally = |wanted: CohortStatus| count(cohorts.iter().filter(|c| c.status == wanted).count());
    let (succeeded, depleted, in_progress) =
        (tally(CohortStatus::Succeeded), tally(CohortStatus::Depleted), tally(CohortStatus::InProgress));
    let decided = succeeded + depleted;
    Ok(BacktestResult {
        source: history.source().to_owned(),
        data_first_year: years.first().map_or(0, |y| y.year),
        data_last_year: years.last().map_or(0, |y| y.year),
        n_periods: count(n_periods),
        cohorts,
        succeeded,
        depleted,
        in_progress,
        success_rate: (decided > 0).then(|| f64::from(succeeded) / f64::from(decided)),
        historical_real_return: real_return(years, &stock_share),
    })
}

/// The cohort starting in `start_year` in full, or `Ok(None)` outside `history`.
///
/// # Errors
/// [`RunError::Invalid`] with the issues `prepare_run` found, or with an `assumption_not_entered`
/// issue as [`backtest`] gives.
pub fn backtest_cohort(
    plan: &Plan,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    history: &History,
    stock_share: StrategyRates,
    start_year: i32,
) -> Result<Option<CohortDetail>, RunError> {
    check_shares(&stock_share)?;
    let years = history.years();
    let Some(index) = years.iter().position(|y| y.year == start_year) else { return Ok(None) };
    let cohort = years.get(index..).unwrap_or_default();
    let (mut projection, covered) = replay(plan, pack, figures, cohort, stock_share).map_err(RunError::Invalid)?;
    let (status, depleted) = status(&projection, covered);
    projection.periods.truncate(covered);
    projection.warnings.retain(|w| w.period.is_none_or(|p| p < covered));
    projection.one_time.retain(|o| o.period < covered);
    projection.annuity_purchases.retain(|a| a.period < covered);
    let market = cohort
        .iter()
        .take(covered)
        .map(|y| MarketYear {
            historical_year: y.year,
            stocks: y.stocks,
            bonds: y.bonds,
            inflation: y.inflation,
            tier_returns: blend(y, &stock_share),
        })
        .collect();
    Ok(Some(CohortDetail {
        start_year,
        status,
        periods_covered: count(covered),
        depleted_period: depleted.map(count),
        projection,
        market,
    }))
}
