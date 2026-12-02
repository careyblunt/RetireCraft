// Type shape ported from `crates/engine/src/strategies/returns.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the seed is hashed on its own before the path and period (nearby seeds shared paths);
// the generator is the named `ChaCha12Rng`, not `StdRng`; the seed is `u64` (the engine already
// took one; the TypeScript limit is gone);
// `LogNormal` beside the ported arithmetic normal; a correlation matrix applied through its
// Cholesky factor, where eelozano drew one shock for every tier; `deterministic_rate`; no
// `months_per_period` (periods are fiscal years and the loop takes a stub's share, §5.1); stress
// sequences, `ScriptedReturns` and the stress price level are added (§7.5).
//
//! Return models and stress tests (docs/07 §7.5). Issue #28 owns this file: [`FixedReturns`],
//! [`StochasticReturns`] (with `LogNormal` and correlation) and [`ScriptedReturns`], each
//! implementing [`ReturnModel`], and [`stress_price_level`], which `prepare_run` calls. Every
//! rate a model returns is a yearly rate: a stub period takes its share of the year in the loop.

use rand::SeedableRng;
use rand::rngs::ChaCha12Rng;
use rand_distr::{Distribution, StandardNormal};
use serde::{Deserialize, Serialize};

use crate::issue::Issue;
use crate::model::assumptions::{Correlation, DeterministicRate, ReturnShape, StrategyRates};
use crate::model::price_level::{PriceLevel, PricePath};
use crate::model::stream::StreamBoundary;
use crate::time::{FiscalYear, YearMonth};

/// Each tier's return for one period of one path (§7.5). Stateless: the same period and path
/// always give the same returns, whatever the thread count.
pub trait ReturnModel: Send + Sync {
    /// The returns of `period` on `path`, as rates for the period.
    fn returns_for(&self, period: usize, path: u64) -> StrategyRates;
}

/// Where a stress sequence starts (§7.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StressStart {
    /// At a boundary.
    Boundary(StreamBoundary),
    /// A number of years after the plan's start.
    Offset(u32),
}

/// The returns a stress sequence scripts (§7.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum StressReturns {
    /// One yearly rate for every tier.
    AllTiers(f64),
    /// A yearly rate for each tier.
    PerTier(StrategyRates),
}

/// Whether scripted returns are before or after inflation (§7.5).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum ReturnBasis {
    /// After inflation.
    Real,
    /// Before inflation.
    Nominal,
}

/// A stress test: returns, and optionally inflation, the user wrote for chosen years (§7.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StressSequence {
    /// Its name, shown on every chart it affects.
    pub name: String,
    /// Whether it is switched on.
    pub enabled: bool,
    /// Where it starts.
    pub start: StressStart,
    /// How many years it lasts.
    pub years: u32,
    /// The returns.
    pub returns: StressReturns,
    /// Real or nominal.
    pub basis: ReturnBasis,
    /// Yearly inflation for those years, replacing the scenario's; `None` leaves it.
    pub inflation: Option<f64>,
}

/// The most periods one stress sequence is laid over, so a hostile `years` cannot ask for an
/// enormous price path.
const MAX_STRESS_YEARS: u32 = 200;

/// How far a value may sit outside its bound and still count as on it: rounding in a matrix a
/// person typed or a tool wrote.
const TOLERANCE: f64 = 1e-9;

fn tiers(rates: &StrategyRates) -> [f64; 5] {
    [rates.very_aggressive, rates.aggressive, rates.moderate, rates.conservative, rates.very_conservative]
}

fn from_tiers([very_aggressive, aggressive, moderate, conservative, very_conservative]: [f64; 5]) -> StrategyRates {
    StrategyRates { very_aggressive, aggressive, moderate, conservative, very_conservative }
}

/// The yearly rate the deterministic projection compounds at, for one tier (§7.5). `Arithmetic`
/// is `mean`; `Median` is `exp(E[ln(1+r)]) − 1` under the log-normal matched to `mean` and
/// `stddev`, which is below `mean` whenever `stddev` is above zero.
pub fn deterministic_rate(mean: f64, stddev: f64, rule: DeterministicRate) -> f64 {
    match rule {
        DeterministicRate::Arithmetic => mean,
        DeterministicRate::Median => match log_moments(mean, stddev) {
            (Some(log_mean), _) => log_mean.exp_m1(),
            (None, _) => -1.0,
        },
    }
}

/// [`deterministic_rate`] for every tier.
pub fn deterministic_rates(mean: &StrategyRates, stddev: &StrategyRates, rule: DeterministicRate) -> StrategyRates {
    let mut out = [0.0; 5];
    for ((slot, m), s) in out.iter_mut().zip(tiers(mean)).zip(tiers(stddev)) {
        *slot = deterministic_rate(m, s, rule);
    }
    from_tiers(out)
}

/// The mean and standard deviation of `ln(1+r)` for a yearly return with arithmetic mean `mean`
/// and spread `stddev` (§7.5): `s² = ln(1 + σ²/(1+μ)²)`, `m = ln(1+μ) − s²/2`. The mean is
/// `None` when `1 + mean` is not positive, where no log-normal exists and a draw is a total loss.
fn log_moments(mean: f64, stddev: f64) -> (Option<f64>, f64) {
    let growth = 1.0 + mean;
    if growth <= 0.0 {
        return (None, 0.0);
    }
    let variance = (1.0 + (stddev / growth).powi(2)).ln();
    (Some(growth.ln() - variance / 2.0), variance.sqrt())
}

/// The same return every period (ported `FixedReturns`).
#[derive(Clone, Debug, PartialEq)]
pub struct FixedReturns {
    rates: StrategyRates,
}

impl FixedReturns {
    /// A model that answers `yearly` for every period and path. A deterministic projection passes
    /// [`deterministic_rates`] here.
    pub fn new(yearly: StrategyRates) -> Self {
        Self { rates: yearly }
    }
}

impl ReturnModel for FixedReturns {
    fn returns_for(&self, _period: usize, _path: u64) -> StrategyRates {
        self.rates
    }
}

/// Monte Carlo returns (ported `StochasticReturns`). Stateless: each call seeds a fresh generator
/// from (seed, path, period) through SplitMix64 (R26), so paths can run on any thread in any
/// order and give the same draws.
///
/// Correlation is applied to the standard normals, so under `LogNormal` it is the correlation of
/// the tiers' log returns `ln(1+r)`, not of the returns: a value of 1.0 makes the tiers move
/// together exactly in log terms, and their return correlation is slightly below 1 when spreads
/// differ a lot (under 1% for spreads up to 0.2). Under `Normal` the two are the same.
///
/// Each (path, period) draws one standard normal per tier, in [`StrategyRates`] order, and mixes
/// them through the Cholesky factor of the correlation matrix. With every correlation 1.0 the
/// factor is the first column of ones, so every tier moves on the first draw, which is what
/// eelozano's single shared shock did.
#[derive(Clone, Debug, PartialEq)]
pub struct StochasticReturns {
    mean: [f64; 5],
    stddev: [f64; 5],
    shape: ReturnShape,
    factor: Matrix,
    seed: u64,
}

impl StochasticReturns {
    /// A model with each tier's arithmetic mean and spread, the distribution's shape, the
    /// correlation between tiers and the run's seed. A matrix that is not 5 by 5, symmetric, with
    /// a unit diagonal and entries within [−1, 1], or that is not positive semi-definite, is an
    /// [`Issue`] (code `correlation_invalid`, path `assumptions.correlation`).
    pub fn new(
        mean: &StrategyRates,
        stddev: &StrategyRates,
        shape: ReturnShape,
        correlation: &Correlation,
        seed: u64,
    ) -> Result<Self, Issue> {
        Ok(Self { mean: tiers(mean), stddev: tiers(stddev), shape, factor: cholesky(correlation)?, seed })
    }
}

impl ReturnModel for StochasticReturns {
    fn returns_for(&self, period: usize, path: u64) -> StrategyRates {
        let mut rng = ChaCha12Rng::seed_from_u64(mix_seed(self.seed, path, period as u64));
        let draws: [f64; 5] = std::array::from_fn(|_| StandardNormal.sample(&mut rng));
        let mut out = [0.0; 5];
        for (((slot, row), mean), stddev) in out.iter_mut().zip(&self.factor).zip(self.mean).zip(self.stddev) {
            let shock: f64 = row.iter().zip(&draws).map(|(l, z)| l * z).sum();
            *slot = match self.shape {
                ReturnShape::Normal => mean + stddev * shock,
                ReturnShape::LogNormal => match log_moments(mean, stddev) {
                    (Some(log_mean), log_stddev) => (log_mean + log_stddev * shock).exp_m1(),
                    (None, _) => -1.0,
                },
            };
        }
        from_tiers(out)
    }
}

fn invalid_correlation(message: &str) -> Issue {
    Issue {
        code: "correlation_invalid".to_owned(),
        path: "assumptions.correlation".to_owned(),
        message: message.to_owned(),
        citation: None,
    }
}

type Matrix = [[f64; 5]; 5];

fn at(m: &Matrix, i: usize, j: usize) -> f64 {
    m.get(i).and_then(|row| row.get(j)).copied().unwrap_or(f64::NAN)
}

fn put(m: &mut Matrix, i: usize, j: usize, value: f64) {
    if let Some(cell) = m.get_mut(i).and_then(|row| row.get_mut(j)) {
        *cell = value;
    }
}

/// The correlation matrix of `correlation` as a lower-triangular factor `L` with `L·Lᵀ` equal to
/// it. A matrix that is only positive semi-definite (every correlation 1.0) is accepted: a column
/// whose pivot is zero is left zero.
fn cholesky(correlation: &Correlation) -> Result<Matrix, Issue> {
    let mut matrix: Matrix = [[0.0; 5]; 5];
    match correlation {
        Correlation::Uniform(rho) => {
            if !(rho.is_finite() && (-1.0..=1.0).contains(rho)) {
                return Err(invalid_correlation("A correlation must be between -1 and 1."));
            }
            for (i, row) in matrix.iter_mut().enumerate() {
                for (j, cell) in row.iter_mut().enumerate() {
                    *cell = if i == j { 1.0 } else { *rho };
                }
            }
        }
        Correlation::Matrix(rows) => {
            if rows.len() != 5 || rows.iter().any(|row| row.len() != 5) {
                return Err(invalid_correlation("The correlation matrix must have five rows of five values."));
            }
            for (i, row) in matrix.iter_mut().enumerate() {
                for (j, cell) in row.iter_mut().enumerate() {
                    *cell = rows.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN);
                }
            }
            let sound = |i: usize, j: usize| {
                let (a, b) = (at(&matrix, i, j), at(&matrix, j, i));
                a.is_finite() && (a - b).abs() <= TOLERANCE && a.abs() <= 1.0 + TOLERANCE
            };
            if (0..5).any(|i| (0..5).any(|j| !sound(i, j))) {
                return Err(invalid_correlation(
                    "The correlation matrix must be symmetric with values between -1 and 1.",
                ));
            }
            if (0..5).any(|i| (at(&matrix, i, i) - 1.0).abs() > TOLERANCE) {
                return Err(invalid_correlation("The correlation matrix must have 1 on its diagonal."));
            }
        }
    }
    let not_psd = || {
        invalid_correlation(
            "The correlation matrix is not positive semi-definite: its correlations cannot all hold at once.",
        )
    };
    let mut l: Matrix = [[0.0; 5]; 5];
    for j in 0..5 {
        // What column `j` of row `i` still has to supply after the columns before it.
        let rest = |l: &Matrix, i: usize| at(&matrix, i, j) - (0..j).map(|k| at(l, i, k) * at(l, j, k)).sum::<f64>();
        let pivot = rest(&l, j);
        if pivot < -TOLERANCE {
            return Err(not_psd());
        }
        if pivot <= TOLERANCE {
            // A zero pivot is allowed only if the rest of its column is zero too.
            if ((j + 1)..5).any(|i| rest(&l, i).abs() > TOLERANCE) {
                return Err(not_psd());
            }
            continue;
        }
        let root = pivot.sqrt();
        put(&mut l, j, j, root);
        for i in (j + 1)..5 {
            let value = rest(&l, i) / root;
            put(&mut l, i, j, value);
        }
    }
    Ok(l)
}

/// SplitMix64 finaliser (ported), which combines the three identifiers into one well-spread seed.
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The generator's seed for one (seed, path, period). The seed is hashed on its own first:
/// eelozano's `splitmix64(splitmix64(seed ^ path) ^ period)` makes path `p` under seed `a` the same
/// stream as path `p ^ a ^ b` under seed `b`, so nearby seeds would share most of their paths.
fn mix_seed(seed: u64, path: u64, period: u64) -> u64 {
    splitmix64(splitmix64(splitmix64(seed) ^ path) ^ period)
}

/// A stress sequence whose start has been resolved to a month (§6.6): `Timeline::resolve` turns
/// the sequence's [`StressStart`] into one.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStress {
    /// The sequence.
    pub sequence: StressSequence,
    /// The month it starts, which falls in its first scripted period.
    pub start: YearMonth,
}

impl ResolvedStress {
    /// The periods it covers on a grid whose period 0 holds `plan_start`: `years` periods from the
    /// one holding its start, as `(first, last_exclusive)`. A sequence is a run of whole periods,
    /// so a start part-way through a fiscal year scripts that whole period. Periods before the
    /// plan start are dropped; a switched-off sequence covers none.
    fn periods(&self, plan_start: YearMonth, fiscal: FiscalYear) -> (usize, usize) {
        if !self.sequence.enabled {
            return (0, 0);
        }
        let first = i64::from(fiscal.tax_year_of(self.start)) - i64::from(fiscal.tax_year_of(plan_start));
        let last = first.saturating_add(i64::from(self.sequence.years.min(MAX_STRESS_YEARS)));
        let clamp = |n: i64| usize::try_from(n.max(0)).unwrap_or(0);
        (clamp(first), clamp(last))
    }
}

/// A wrapper that replaces the returns of scripted periods with the sequences a user wrote and
/// leaves every other period to the wrapped model (§7.5). Every path gets the same scripted
/// periods. It carries returns only: [`stress_price_level`] handles the inflation.
#[derive(Clone, Debug)]
pub struct ScriptedReturns<M> {
    inner: M,
    plan_start: YearMonth,
    fiscal: FiscalYear,
    stresses: Vec<ResolvedStress>,
    prices: PriceLevel,
}

impl<M: ReturnModel> ScriptedReturns<M> {
    /// Wraps `inner`. `plan_start` is the first month of period 0 on a grid of `fiscal` years.
    /// `prices` is the price level the run uses, stress inflation included
    /// ([`stress_price_level`]): a `Real` sequence becomes nominal returns with the inflation of
    /// its period. Where sequences overlap, the later one in `stresses` wins.
    pub fn new(
        inner: M,
        plan_start: YearMonth,
        fiscal: FiscalYear,
        stresses: Vec<ResolvedStress>,
        prices: PriceLevel,
    ) -> Self {
        Self { inner, plan_start, fiscal, stresses, prices }
    }

    /// The yearly inflation in `period`. A path indexes its rates from its own start, which may
    /// be before the plan's, so the period is offset by the fiscal years between the two.
    fn inflation_in(&self, period: usize) -> f64 {
        match &self.prices {
            PriceLevel::Constant(rate) => *rate,
            PriceLevel::Path(path) => {
                let offset = i64::from(self.fiscal.tax_year_of(self.plan_start))
                    - i64::from(self.fiscal.tax_year_of(path.start));
                let index = i64::try_from(period).unwrap_or(i64::MAX).saturating_add(offset);
                usize::try_from(index).ok().and_then(|i| path.rates.get(i)).copied().unwrap_or(path.assumed)
            }
        }
    }
}

impl<M: ReturnModel> ReturnModel for ScriptedReturns<M> {
    fn returns_for(&self, period: usize, path: u64) -> StrategyRates {
        let scripted = self.stresses.iter().rev().find(|stress| {
            let (first, last) = stress.periods(self.plan_start, self.fiscal);
            (first..last).contains(&period)
        });
        let Some(stress) = scripted else {
            return self.inner.returns_for(period, path);
        };
        let written = match stress.sequence.returns {
            StressReturns::AllTiers(rate) => from_tiers([rate; 5]),
            StressReturns::PerTier(rates) => rates,
        };
        match stress.sequence.basis {
            ReturnBasis::Nominal => written,
            ReturnBasis::Real => {
                let inflation = self.inflation_in(period);
                from_tiers(tiers(&written).map(|real| (1.0 + real) * (1.0 + inflation) - 1.0))
            }
        }
    }
}

impl<T: ReturnModel + ?Sized> ReturnModel for Box<T> {
    fn returns_for(&self, period: usize, path: u64) -> StrategyRates {
        (**self).returns_for(period, path)
    }
}

/// `base` with the scripted inflation of each enabled sequence laid over its periods (§7.5): a
/// [`PriceLevel::Path`] built from the scenario's own inflation with the scripted years swapped
/// in. A later sequence wins where two overlap. With no sequence that scripts inflation, `base`
/// comes back unchanged. `plan_start` is the first month of period 0; a base path keeps its own
/// start. `prepare_run` calls this after resolving the timeline and hands the result to
/// [`ScriptedReturns::new`].
pub fn stress_price_level(
    base: &PriceLevel,
    plan_start: YearMonth,
    fiscal: FiscalYear,
    stresses: &[ResolvedStress],
) -> PriceLevel {
    let scripted: Vec<(&ResolvedStress, f64)> =
        stresses.iter().filter(|s| s.sequence.enabled).filter_map(|s| s.sequence.inflation.map(|i| (s, i))).collect();
    if scripted.is_empty() {
        return base.clone();
    }
    let (start, assumed, mut rates) = match base {
        PriceLevel::Constant(rate) => (plan_start, *rate, Vec::new()),
        PriceLevel::Path(path) => (path.start, path.assumed, path.rates.clone()),
    };
    for (stress, inflation) in scripted {
        let (first, last) = stress.periods(start, fiscal);
        if last > rates.len() {
            rates.resize(last, assumed);
        }
        for slot in rates.iter_mut().take(last).skip(first) {
            *slot = inflation;
        }
    }
    PriceLevel::Path(PricePath { start, assumed, rates })
}
