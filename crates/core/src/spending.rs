//! Spending rules (guardrails) and sustainable spending (docs/07 §7.9, §7.10). Issue #33 owns this
//! file.
//!
//! **The rule in the pipeline.** `prepare_run` calls [`attach`], which runs the scenario's
//! deterministic projection once (without the rule) and keeps, for each period, the portfolio at
//! its start and the withdrawals it made. Every path then asks [`GuardrailRun::level`] at the start
//! of each period, where the measure compares the path's portfolio with that plan, and the period
//! loop cuts the discretionary expense lines by the level it answers (step 8). A cut is a spending
//! reduction, not a failure (§7.7). Essential expenses are never in the set that is cut, and
//! neither are debt payments, one-time outflows or an event's lump sums.
//!
//! **Hysteresis.** A path is *cutting* from the period in which the measure passes `trigger` until
//! the one in which it passes `release`. `Restore::AtOnce` returns spending to its full level in
//! that period; `Restore::InSteps(s)` gives back `s` of the cut each period.
//!
//! **Sustainable spending** ([`sustainable_spending`]) answers "what level of spending reaches a
//! success rate of N%?" by bisection on a common factor over the plan's expense streams, each step a
//! Monte Carlo run on the same paths' returns (§7.10).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::figures::FiguresTimeline;
use crate::issue::Issue;
use crate::juris::Jurisdiction;
use crate::model::assumptions::{RunKind, StrategyRates};
use crate::model::event::Effect;
use crate::model::plan::Plan;
use crate::model::price_level::PriceLevel;
use crate::model::stream::{SpendingClass, StreamBoundary, StreamDirection};
use crate::monte_carlo::{RunControl, RunError, monte_carlo};
use crate::returns::{FixedReturns, ReturnModel, deterministic_rates};
use crate::sim::period::run_path;
use crate::sim::{ItemKind, PreparedRun, issue_warning, prepare_run, push_warning, warning};
use crate::time::YearMonth;

/// What a guardrail measures (§7.9). Both start at the reference point: the first retirement, or
/// the plan start if everyone has already retired.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub enum GuardrailMeasure {
    /// The portfolio at the period's start over the same period's portfolio in the deterministic
    /// projection.
    #[default]
    PlannedPath,
    /// The period's planned withdrawal over the portfolio at its start, as a multiple of the same
    /// ratio at the reference point.
    WithdrawalRate {
        /// A boundary after which the rule stops applying.
        until: Option<StreamBoundary>,
    },
}

/// How cut spending returns (§7.9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub enum Restore {
    /// At once.
    #[default]
    AtOnce,
    /// In steps of this share of the cut each period.
    InSteps(f64),
}

/// A scenario's spending rule (§7.9). Essential expenses are never cut.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub enum SpendingRule {
    /// No rule.
    #[default]
    None,
    /// Cut discretionary spending while the measure is past `trigger`, until it passes `release`.
    Guardrail {
        /// What it measures.
        measure: GuardrailMeasure,
        /// The value past which spending is cut.
        trigger: f64,
        /// The value past which it is restored.
        release: f64,
        /// The cut, as a fraction of discretionary spending.
        cut: f64,
        /// How it is restored.
        restore: Restore,
    },
}

/// Whether the measure is the one that falls (a low `PlannedPath` ratio) or the one that rises (a
/// high `WithdrawalRate` multiple) when things go badly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    PlannedPath,
    WithdrawalRate,
}

/// What one period of the deterministic projection holds, which a path is compared with.
#[derive(Clone, Copy, Debug)]
struct Planned {
    /// The portfolio at the period's start.
    portfolio: f64,
    /// The gross withdrawals the period makes.
    withdrawal: f64,
}

/// A guardrail ready to run: the rule, the periods it covers and the plan it measures against.
/// Built once for a run by [`attach`]; shared by every path (§7.9).
#[derive(Clone, Debug)]
pub(crate) struct GuardrailRun {
    kind: Kind,
    trigger: f64,
    release: f64,
    cut: f64,
    /// The share of the cut given back each period, for `Restore::InSteps`.
    step: Option<f64>,
    /// The period holding the reference point; the rule does nothing before it.
    reference: usize,
    /// The first period the rule no longer covers (`WithdrawalRate`'s `until`).
    stop: Option<usize>,
    planned: Vec<Planned>,
}

/// What a path remembers between periods about its rule.
#[derive(Clone, Debug, Default)]
pub(crate) struct GuardState {
    cutting: bool,
    level: f64,
    /// The `WithdrawalRate` ratio at the reference point, which later periods are a multiple of.
    base: Option<f64>,
}

/// The ratio of a period's planned withdrawal to a portfolio. An empty portfolio with money still
/// to withdraw is an unbounded ratio; with nothing planned to withdraw there is no ratio, and the
/// period leaves the rule as it was (neither cutting nor releasing). A planned portfolio of zero
/// is treated the same way by the planned-path measure.
fn withdrawal_ratio(withdrawal: f64, portfolio: f64) -> Option<f64> {
    if !(withdrawal.is_finite() && portfolio.is_finite()) || withdrawal <= 0.0 {
        return None;
    }
    if portfolio > 0.0 { Some(withdrawal / portfolio) } else { Some(f64::INFINITY) }
}

impl GuardrailRun {
    /// The share of discretionary spending to cut in `period`, for a path whose portfolio at the
    /// period's start is `portfolio`. Call it once for each period, in order.
    pub(crate) fn level(&self, state: &mut GuardState, period: usize, portfolio: f64) -> f64 {
        if period < self.reference {
            return 0.0;
        }
        if self.stop.is_some_and(|stop| period >= stop) {
            *state = GuardState::default();
            return 0.0;
        }
        let Some(planned) = self.planned.get(period) else { return 0.0 };
        let measure = match self.kind {
            Kind::PlannedPath => (planned.portfolio > 0.0 && planned.portfolio.is_finite() && portfolio.is_finite())
                .then(|| portfolio / planned.portfolio),
            Kind::WithdrawalRate => {
                let ratio = withdrawal_ratio(planned.withdrawal, portfolio);
                if period == self.reference {
                    state.base = ratio.filter(|r| r.is_finite() && *r > 0.0);
                }
                match (ratio, state.base) {
                    (Some(r), Some(base)) => Some(r / base),
                    _ => None,
                }
            }
        };
        if let Some(m) = measure {
            let (past_trigger, past_release) = match self.kind {
                Kind::PlannedPath => (m < self.trigger, m > self.release),
                Kind::WithdrawalRate => (m > self.trigger, m < self.release),
            };
            if !state.cutting && past_trigger {
                state.cutting = true;
            } else if state.cutting && past_release {
                state.cutting = false;
            }
        }
        state.level = if state.cutting {
            self.cut
        } else {
            match self.step {
                None => 0.0,
                Some(step) => (state.level - step * self.cut).max(0.0),
            }
        };
        state.level
    }
}

/// Notes that the rule cannot act, with why, and leaves the run without it.
fn skip(run: &mut PreparedRun, code: &'static str, reason: &str) {
    push_warning(&mut run.warnings, warning(code, None, json!({ "reason": reason })));
}

/// What the one-time items of `period` take out: lump sums out, overpayments and purchases.
fn one_time_out(run: &PreparedRun, period: usize) -> f64 {
    let Some(p) = run.periods.get(period) else { return 0.0 };
    run.items
        .iter()
        .filter(|item| p.contains(item.when))
        .map(|item| match &item.kind {
            ItemKind::LumpOut { amount, .. } | ItemKind::Overpay { amount, .. } => *amount,
            ItemKind::Buy { cash_out, .. } => *cash_out,
            ItemKind::LumpIn { .. } | ItemKind::Sale { .. } => 0.0,
        })
        .filter(|a| a.is_finite() && *a > 0.0)
        .sum()
}

/// Builds the run's guardrail, if its scenario has one and the rule can act (§7.9). Called by
/// `prepare_run` once the rest of the run is built. A rule that cannot act is a warning and the
/// run goes on without it, so nobody reads a missing cut as the rule's verdict (rule 15).
pub(crate) fn attach(run: &mut PreparedRun) {
    let SpendingRule::Guardrail { measure, trigger, release, cut, restore } = run.plan.spending_rule.clone() else {
        return;
    };
    let kind = match measure {
        GuardrailMeasure::PlannedPath => Kind::PlannedPath,
        GuardrailMeasure::WithdrawalRate { .. } => Kind::WithdrawalRate,
    };
    let step = match restore {
        Restore::AtOnce => None,
        Restore::InSteps(share) => Some(share),
    };
    let positive = |x: f64| x.is_finite() && x > 0.0;
    if !(positive(trigger) && positive(release) && cut.is_finite() && (0.0..=1.0).contains(&cut)) {
        return skip(run, "spending_rule_invalid", "values");
    }
    if let Some(share) = step
        && !(share.is_finite() && share > 0.0 && share <= 1.0)
    {
        return skip(run, "spending_rule_invalid", "restore");
    }
    let ordered = match kind {
        Kind::PlannedPath => release >= trigger,
        Kind::WithdrawalRate => release <= trigger,
    };
    if !ordered {
        return skip(run, "spending_rule_invalid", "release_on_the_wrong_side");
    }
    let any_discretionary = run
        .streams
        .iter()
        .any(|rs| rs.stream.direction == StreamDirection::Expense && rs.stream.class == SpendingClass::Discretionary);
    if !any_discretionary {
        return skip(run, "spending_rule_nothing_to_cut", "no_discretionary_expenses");
    }
    // The reference point: the first full period at or after the first retirement (or the plan
    // start, if everyone has retired), the anchor Monte Carlo's diagnostics use. A stub or a part
    // year of spending would make the withdrawal rate at the reference too small a base.
    let month = run.retirements.values().min().copied().unwrap_or(run.plan.start).max(run.plan.start);
    let Some(reference) = run.periods.iter().position(|p| p.start >= month && p.fraction >= 1.0) else {
        return skip(run, "spending_rule_not_reached", "reference_after_plan_end");
    };
    let mut stop = None;
    if let GuardrailMeasure::WithdrawalRate { until: Some(boundary) } = &measure {
        match run.timeline.resolve(&run.plan, boundary) {
            Ok(until) => stop = run.periods.iter().position(|p| p.start >= until),
            Err(issue) => {
                push_warning(&mut run.warnings, issue_warning("spending_rule_until_unresolved", None, &issue))
            }
        }
    }
    if stop.is_some_and(|s| s <= reference) {
        push_warning(
            &mut run.warnings,
            warning("spending_rule_until_before_reference", None, json!({ "reason": "until_before_reference" })),
        );
    }
    // The scenario's deterministic projection, run without the rule and without any stress test's
    // scripted returns, so a stress is a departure from the plan on every path (§7.5, §7.9).
    // A caller refuses a run whose assumptions are not entered before it prepares it (§11.8); one that does not still
    // gets no rule, and is told so, rather than a rule measured against made-up rates.
    // The reference path needs what a back-test with a rule needs: each used tier's return, and at `Median` its spread;
    // its prices are the run's own.
    let Ok(a) = run.plan.assumptions.resolve(&run.plan.tiers_used(), RunKind::Backtest) else {
        return skip(run, "spending_rule_invalid", "assumption_not_entered");
    };
    let rates = deterministic_rates(&a.returns, &a.volatility, a.deterministic_rate);
    let deterministic = run_path(run, &FixedReturns::new(rates), 0);
    let opening: f64 = run.accounts.iter().map(|a| a.balance).sum();
    let planned: Vec<Planned> = deterministic
        .periods
        .iter()
        .enumerate()
        .map(|(i, p)| Planned {
            portfolio: match i.checked_sub(1).and_then(|before| deterministic.periods.get(before)) {
                Some(before) => before.balances.values().sum(),
                None => opening,
            },
            // What the plan draws for living costs: a one-time outflow (a purchase, an overpayment
            // or a lump sum out) is not part of the rate, so one does not make every path cut that year.
            withdrawal: (p.withdrawals.values().sum::<f64>() - one_time_out(run, i)).max(0.0),
        })
        .collect();
    if kind == Kind::WithdrawalRate
        && !planned.get(reference).is_some_and(|p| p.withdrawal > 0.0 && p.withdrawal.is_finite())
    {
        return skip(run, "spending_rule_invalid", "no_planned_withdrawal_at_reference");
    }
    run.guardrail = Some(GuardrailRun { kind, trigger, release, cut, step, reference, stop, planned });
}

// ---------------------------------------------------------------------------------------------
// Sustainable spending (§7.10)
// ---------------------------------------------------------------------------------------------

/// The largest factor the search tries: a plan that still reaches its target when every scaled
/// expense is this many times what it is has no level the search can name.
const MAX_FACTOR: f64 = 4096.0;

/// The most bisection steps for one target, which ends the search however tight the bracket.
const MAX_STEPS: u32 = 48;

/// The most Monte Carlo runs one target can take: a step up for each doubling to [`MAX_FACTOR`]
/// (12), then the bisection. It is an upper bound; a search usually takes ten to fifteen.
pub const MAX_RUNS_PER_TARGET: u32 = 12 + MAX_STEPS;

/// Which expense streams the common factor scales (§7.10).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub enum SpendingScope {
    /// Every expense stream of the plan and every recurring expense of its events.
    #[default]
    All,
    /// The discretionary expense streams and event flows only; essential ones stay as they are
    /// (the same lines a guardrail cuts).
    DiscretionaryOnly,
}

/// What a sustainable-spending search is asked (§7.10). The defaults are settings, not
/// recommendations.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SustainableConfig {
    /// The success rate to reach, as a fraction (default 0.80).
    pub target: f64,
    /// Other rates to show beside it (default 0.70 and 0.95).
    pub band: Vec<f64>,
    /// Paths in each Monte Carlo run (default 1,000; capped as [`monte_carlo`] caps).
    pub paths: u32,
    /// Which streams the factor scales.
    pub scope: SpendingScope,
    /// How near above the target a success rate must be to end a search (default 0.0025).
    pub tolerance: f64,
}

impl SustainableConfig {
    /// The most Monte Carlo runs a search with this config can make: one at the plan as it stands
    /// and [`MAX_RUNS_PER_TARGET`] for each target. A caller that shows progress as a fraction
    /// divides the [`RunControl`] progress (paths finished across all runs) by this times
    /// `paths`; a search usually ends well short of it.
    pub fn max_runs(&self) -> u32 {
        let targets = u32::try_from(1 + self.band.len()).unwrap_or(u32::MAX);
        targets.saturating_mul(MAX_RUNS_PER_TARGET).saturating_add(1)
    }
}

impl Default for SustainableConfig {
    fn default() -> Self {
        Self {
            target: 0.80,
            band: vec![0.70, 0.95],
            paths: crate::monte_carlo::DEFAULT_PATHS,
            scope: SpendingScope::All,
            tolerance: 0.0025,
        }
    }
}

/// How a search for one target ended.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchOutcome {
    /// A level whose success rate is at the target, within the tolerance.
    Found,
    /// The plan does not reach the target even with the scaled spending at zero.
    TargetUnreachable,
    /// The plan still reaches the target at the largest level the search tries.
    AboveSearchRange,
}

/// The spending at one target success rate (§7.10).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SpendingLevel {
    /// The target, as a fraction.
    pub target: f64,
    /// How the search ended.
    pub outcome: SearchOutcome,
    /// The factor on the scaled expense streams.
    pub factor: f64,
    /// The yearly spending in today's money (plan-start money) at that factor: see
    /// [`SustainableSpending::first_month`].
    pub annual_spending: f64,
    /// The share of the paths that last to the end of the plan at that spending.
    pub success_rate: f64,
}

/// The answer to "what level of spending reaches a success rate of N%?" (§7.10).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SustainableSpending {
    /// The chosen target's level.
    pub chosen: SpendingLevel,
    /// The levels at the band of other targets, in the order the config gave them.
    pub band: Vec<SpendingLevel>,
    /// The plan's own yearly spending in today's money.
    pub current_spending: f64,
    /// The plan's own success rate.
    pub current_success_rate: f64,
    /// The month the yearly figures are for: the earliest month in which an expense stream of the
    /// plan runs. The figures add only the plan's own streams running in that month, so a stream
    /// that starts later, a debt payment and an event's flow are not in them, though the search
    /// scales the plan's streams, the discretionary event flows (or all of them under
    /// [`SpendingScope::All`]) as the factor moves. Debt payments and one-time items are never
    /// scaled.
    pub first_month: Option<YearMonth>,
    /// Paths in each run.
    pub paths: u32,
    /// Monte Carlo runs the search made.
    pub runs: u32,
}

/// Returns computed once for each path and period and read back by every step of a search, so each
/// step compares spending levels on the same paths (§7.10).
struct CachedReturns<'a> {
    inner: &'a dyn ReturnModel,
    periods: usize,
    table: Vec<StrategyRates>,
}

impl<'a> CachedReturns<'a> {
    fn new(inner: &'a dyn ReturnModel, periods: usize, paths: u32) -> Self {
        let table = (0..u64::from(paths))
            .flat_map(|path| (0..periods).map(move |period| (period, path)))
            .map(|(period, path)| inner.returns_for(period, path))
            .collect();
        Self { inner, periods, table }
    }
}

impl ReturnModel for CachedReturns<'_> {
    fn returns_for(&self, period: usize, path: u64) -> StrategyRates {
        usize::try_from(path)
            .ok()
            .filter(|_| period < self.periods)
            .and_then(|p| p.checked_mul(self.periods))
            .and_then(|base| self.table.get(base + period))
            .copied()
            .unwrap_or_else(|| self.inner.returns_for(period, path))
    }
}

fn scaled(plan: &Plan, scope: SpendingScope, factor: f64) -> Plan {
    let mut plan = plan.clone();
    for stream in &mut plan.streams {
        if scales(stream.direction, stream.class, scope) {
            stream.annual_amount *= factor;
        }
    }
    // An event's recurring expense is a stream once lowered (§7.1), so it scales like one.
    for event in &mut plan.events {
        for effect in &mut event.effects {
            if let Effect::Flow { direction, annual_amount, class, .. } = effect
                && scales(*direction, *class, scope)
            {
                *annual_amount *= factor;
            }
        }
    }
    plan
}

fn scales(direction: StreamDirection, class: SpendingClass, scope: SpendingScope) -> bool {
    direction == StreamDirection::Expense && (scope == SpendingScope::All || class == SpendingClass::Discretionary)
}

/// The plan's yearly spending in today's money when the scaled streams are `factor` times their
/// amounts, and the month it is measured in (§7.10). The month is the earliest in which any expense
/// stream of the plan runs; the figure adds every such stream running then, each in plan-start
/// money as the stream convention has it. Debt payments and event flows are not streams of the
/// plan, so they are not in it.
fn yearly_spending(run: &PreparedRun, scope: SpendingScope, factor: f64) -> (f64, Option<YearMonth>) {
    let own: Vec<_> = run
        .streams
        .iter()
        .filter(|rs| {
            rs.continues.is_none()
                && rs.stream.direction == StreamDirection::Expense
                && run.plan.streams.iter().any(|s| s.id == rs.stream.id)
        })
        .collect();
    let first = own
        .iter()
        .filter(|rs| rs.start < rs.end && rs.end > run.plan.start)
        .map(|rs| rs.start.max(run.plan.start))
        .min();
    let Some(month) = first else { return (0.0, None) };
    let total = own
        .iter()
        .filter(|rs| rs.start <= month && month < rs.end)
        .map(|rs| {
            let by = if scales(rs.stream.direction, rs.stream.class, scope) { factor } else { 1.0 };
            rs.stream.annual_amount * by
        })
        .sum();
    (total, Some(month))
}

/// One search: the plan, the paths' returns and every success rate worked out so far.
struct Search<'a> {
    plan: &'a Plan,
    pack: &'a dyn Jurisdiction,
    figures: &'a FiguresTimeline,
    prices: &'a PriceLevel,
    returns: CachedReturns<'a>,
    paths: u32,
    scope: SpendingScope,
    control: Option<&'a RunControl>,
    known: BTreeMap<u64, f64>,
    runs: u32,
}

impl Search<'_> {
    /// The share of paths that last to the end of the plan with the scaled streams at `factor`.
    fn rate(&mut self, factor: f64) -> Result<f64, RunError> {
        if let Some(rate) = self.known.get(&factor.to_bits()) {
            return Ok(*rate);
        }
        let run = prepare_run(&scaled(self.plan, self.scope, factor), self.pack, self.figures, self.prices)
            .map_err(RunError::Invalid)?;
        let result = monte_carlo(&run, &self.returns, self.paths, self.control)?;
        self.runs += 1;
        self.known.insert(factor.to_bits(), result.success_rate);
        Ok(result.success_rate)
    }

    /// The largest factor found whose success rate is at least `target` (and within `tolerance` of
    /// it unless the bracket closes first), by bisection. `current` is the rate at factor 1.
    fn find(&mut self, target: f64, tolerance: f64, current: f64) -> Result<(SearchOutcome, f64, f64), RunError> {
        // The bracket: `lo` reaches the target and `hi` does not.
        let (mut lo, mut lo_rate, mut hi);
        if current >= target {
            lo = 1.0;
            lo_rate = current;
            hi = 2.0;
            loop {
                let rate = self.rate(hi)?;
                if rate < target {
                    break;
                }
                lo = hi;
                lo_rate = rate;
                if hi >= MAX_FACTOR {
                    return Ok((SearchOutcome::AboveSearchRange, lo, lo_rate));
                }
                hi *= 2.0;
            }
        } else {
            hi = 1.0;
            lo = 0.0;
            lo_rate = self.rate(0.0)?;
            if lo_rate < target {
                return Ok((SearchOutcome::TargetUnreachable, 0.0, lo_rate));
            }
        }
        for _ in 0..MAX_STEPS {
            if lo_rate - target <= tolerance || hi - lo <= 1e-6 * hi.max(1.0) {
                break;
            }
            let mid = lo + (hi - lo) / 2.0;
            let rate = self.rate(mid)?;
            if rate >= target {
                lo = mid;
                lo_rate = rate;
            } else {
                hi = mid;
            }
        }
        Ok((SearchOutcome::Found, lo, lo_rate))
    }
}

fn invalid(path: &str, message: &str) -> RunError {
    RunError::Invalid(vec![Issue {
        code: "sustainable_config_invalid".to_owned(),
        path: path.to_owned(),
        message: message.to_owned(),
        citation: None,
    }])
}

/// The yearly spending at which `config.target` of simulated paths last to the end of the plan,
/// and at each rate in `config.band` (§7.10).
///
/// The scaled expense streams are multiplied by one factor, found by bisection. Each step is a
/// Monte Carlo run of `config.paths` paths on the returns `returns` gives for paths 0 and up,
/// worked out once and reused by every step, so the same plan always gives the same answer and a
/// higher target never gives higher spending. A run is about ten to fifteen of these per target; an
/// evaluation already made is not repeated. `control` shows progress, counted in paths across all
/// runs, and cancels.
///
/// Only the plan's own expense streams are scaled: debt payments and an event's flows are not, and
/// neither is a one-time expense. A scenario's guardrail is built afresh at each level, so it
/// measures against that level's own plan.
///
/// # Errors
/// [`RunError::Invalid`] with the pack's issues from `prepare_run`, or with an issue for a target
/// or tolerance that is not a fraction; [`RunError::Cancelled`] when `control` cancels.
pub fn sustainable_spending(
    plan: &Plan,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    prices: &PriceLevel,
    returns: &dyn ReturnModel,
    config: &SustainableConfig,
    control: Option<&RunControl>,
) -> Result<SustainableSpending, RunError> {
    for (i, t) in std::iter::once(&config.target).chain(&config.band).enumerate() {
        if !(t.is_finite() && *t > 0.0 && *t <= 1.0) {
            let path = if i == 0 { "target".to_owned() } else { format!("band[{}]", i - 1) };
            return Err(invalid(&path, "A target success rate must be more than zero and at most one."));
        }
    }
    if !(config.tolerance.is_finite() && config.tolerance > 0.0 && config.tolerance <= 0.1) {
        return Err(invalid("tolerance", "The tolerance must be more than zero and at most 0.1."));
    }
    let paths = config.paths.clamp(1, crate::monte_carlo::MAX_PATHS);
    let base = prepare_run(plan, pack, figures, prices).map_err(RunError::Invalid)?;
    let mut search = Search {
        plan,
        pack,
        figures,
        prices,
        returns: CachedReturns::new(returns, base.periods().len(), paths),
        paths,
        scope: config.scope,
        control,
        known: BTreeMap::new(),
        runs: 0,
    };
    let current = {
        let result = monte_carlo(&base, &search.returns, paths, control)?;
        search.runs += 1;
        search.known.insert(1.0_f64.to_bits(), result.success_rate);
        result.success_rate
    };
    let level = |search: &mut Search, target: f64| -> Result<SpendingLevel, RunError> {
        let (outcome, factor, success_rate) = search.find(target, config.tolerance, current)?;
        let (annual_spending, _) = yearly_spending(&base, config.scope, factor);
        Ok(SpendingLevel { target, outcome, factor, annual_spending, success_rate })
    };
    let chosen = level(&mut search, config.target)?;
    let mut band = Vec::with_capacity(config.band.len());
    for target in &config.band {
        band.push(level(&mut search, *target)?);
    }
    let (current_spending, first_month) = yearly_spending(&base, config.scope, 1.0);
    Ok(SustainableSpending {
        chosen,
        band,
        current_spending,
        current_success_rate: current,
        first_month,
        paths,
        runs: search.runs,
    })
}
