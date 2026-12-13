// Type shape ported from `crates/engine/src/model/assumptions.rs` and `model/strategy.rs` in
// eelozano/retirement at 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique
// Lozano. MIT licence. Changes: the filing, regional, benefit and dividend fields go to the
// pack's scenario data; the return shape, the deterministic rate and correlation are added
// (§7.5); the drawdown policy moves to the scenario.
//
//! The economic assumptions on a scenario (docs/07 §5.3, §7.5). Issue #26 owns this file.
//!
//! Inflation, each tier's return and volatility, the correlation and the survivor expense factor may be "not entered"
//! (`None`), and each records where its value came from (§11.8, #401, #431). A run that needs one that is not entered is
//! refused before it starts ([`Assumptions::resolve`], [`crate::model::plan::Plan::resolve_assumptions`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::issue::Issue;
use crate::model::ids::AccountId;
use crate::model::stream::StreamBoundary;

/// One value for each risk tier (ported `StrategyRates`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StrategyRates {
    /// The most aggressive tier.
    pub very_aggressive: f64,
    /// The aggressive tier.
    pub aggressive: f64,
    /// The moderate tier.
    pub moderate: f64,
    /// The conservative tier.
    pub conservative: f64,
    /// The most conservative tier.
    pub very_conservative: f64,
}

/// The distribution of a year's return in Monte Carlo (§7.5).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum ReturnShape {
    /// Arithmetic normal, as eelozano.
    Normal,
    /// `ln(1+r)` normal, matched to the same mean and spread; the default for new plans.
    #[default]
    LogNormal,
}

/// The rate the deterministic projection compounds at (§7.5).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum DeterministicRate {
    /// `exp(mean of ln(1+r)) − 1`; the default for new plans.
    #[default]
    Median,
    /// The arithmetic mean, as eelozano.
    Arithmetic,
}

/// Correlation between the tiers' yearly returns (§7.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Correlation {
    /// One value for every pair of tiers; 1.0 reproduces eelozano.
    Uniform(f64),
    /// A full matrix across the five tiers, in [`StrategyRates`] field order.
    Matrix(Vec<Vec<f64>>),
}

/// One of the five risk tiers, in [`StrategyRates`] field order.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// The most aggressive tier.
    VeryAggressive,
    /// The aggressive tier.
    Aggressive,
    /// The moderate tier.
    Moderate,
    /// The conservative tier.
    Conservative,
    /// The most conservative tier.
    VeryConservative,
}

impl Tier {
    /// Every tier, in field order.
    pub const ALL: [Tier; 5] =
        [Tier::VeryAggressive, Tier::Aggressive, Tier::Moderate, Tier::Conservative, Tier::VeryConservative];

    /// The tier's field name, as the file and a path name it (`very_aggressive`).
    pub fn name(self) -> &'static str {
        match self {
            Tier::VeryAggressive => "very_aggressive",
            Tier::Aggressive => "aggressive",
            Tier::Moderate => "moderate",
            Tier::Conservative => "conservative",
            Tier::VeryConservative => "very_conservative",
        }
    }
}

/// One value of any kind for each risk tier: [`TierRates`], a rate that may be not entered, and [`TierSources`].
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PerTier<T> {
    /// The most aggressive tier.
    pub very_aggressive: T,
    /// The aggressive tier.
    pub aggressive: T,
    /// The moderate tier.
    pub moderate: T,
    /// The conservative tier.
    pub conservative: T,
    /// The most conservative tier.
    pub very_conservative: T,
}

impl<T> PerTier<T> {
    /// The same value for every tier.
    pub fn all(value: T) -> Self
    where
        T: Clone,
    {
        PerTier {
            very_aggressive: value.clone(),
            aggressive: value.clone(),
            moderate: value.clone(),
            conservative: value.clone(),
            very_conservative: value,
        }
    }

    /// The value of `tier`.
    pub fn get(&self, tier: Tier) -> &T {
        match tier {
            Tier::VeryAggressive => &self.very_aggressive,
            Tier::Aggressive => &self.aggressive,
            Tier::Moderate => &self.moderate,
            Tier::Conservative => &self.conservative,
            Tier::VeryConservative => &self.very_conservative,
        }
    }

    /// The value of `tier`, to change.
    pub fn get_mut(&mut self, tier: Tier) -> &mut T {
        match tier {
            Tier::VeryAggressive => &mut self.very_aggressive,
            Tier::Aggressive => &mut self.aggressive,
            Tier::Moderate => &mut self.moderate,
            Tier::Conservative => &mut self.conservative,
            Tier::VeryConservative => &mut self.very_conservative,
        }
    }
}

/// Each tier's rate, or `None` where it is not entered.
pub type TierRates = PerTier<Option<f64>>;

/// Where each tier's rate came from.
pub type TierSources = PerTier<AssumptionSource>;

impl From<StrategyRates> for TierRates {
    /// Every tier entered.
    fn from(r: StrategyRates) -> Self {
        PerTier {
            very_aggressive: Some(r.very_aggressive),
            aggressive: Some(r.aggressive),
            moderate: Some(r.moderate),
            conservative: Some(r.conservative),
            very_conservative: Some(r.very_conservative),
        }
    }
}

impl TierRates {
    /// The rates when every tier is entered; `None` when any is not.
    pub fn complete(&self) -> Option<StrategyRates> {
        Some(StrategyRates {
            very_aggressive: self.very_aggressive?,
            aggressive: self.aggressive?,
            moderate: self.moderate?,
            conservative: self.conservative?,
            very_conservative: self.very_conservative?,
        })
    }
}

/// Where an assumption's value came from (§11.8). The core knows a pack and a source only by their ids (P2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum AssumptionSource {
    /// A pack's cited default, as the pack gave it for a figures year.
    Cited {
        /// The pack's id.
        pack: String,
        /// The pack's id for the source, as its rules document lists it.
        source: String,
        /// The figures year the default was taken from.
        figures_year: i32,
    },
    /// The user's own figure.
    Entered,
    /// No value: the assumption is not entered.
    NotEntered,
}

impl AssumptionSource {
    /// The source a value has when nothing else says: `Entered` for a value, `NotEntered` for none.
    pub fn of<T>(value: &Option<T>) -> Self {
        if value.is_some() { AssumptionSource::Entered } else { AssumptionSource::NotEntered }
    }
}

/// The source of each assumption that may be not entered.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AssumptionSources {
    /// Inflation's.
    pub inflation: AssumptionSource,
    /// Each tier's return's.
    pub returns: TierSources,
    /// Each tier's volatility's.
    pub volatility: TierSources,
    /// The correlation's.
    pub correlation: AssumptionSource,
    /// The survivor expense factor's (#431). Left out when read, it is `Entered`: a file from before it is migrated to
    /// give it, and a caller that leaves it out has given the factor or has it set for them (`create_household`).
    #[serde(default = "entered")]
    pub survivor_expense_factor: AssumptionSource,
}

/// `Entered`, a source's default when it is left out.
fn entered() -> AssumptionSource {
    AssumptionSource::Entered
}

impl AssumptionSources {
    /// Every assumption the user's own figure: what a file from before sources were recorded holds.
    pub fn entered() -> Self {
        AssumptionSources {
            inflation: AssumptionSource::Entered,
            returns: PerTier::all(AssumptionSource::Entered),
            volatility: PerTier::all(AssumptionSource::Entered),
            correlation: AssumptionSource::Entered,
            survivor_expense_factor: AssumptionSource::Entered,
        }
    }
}

/// One assumption that may be not entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Assumption {
    /// Inflation.
    Inflation,
    /// A tier's mean return.
    Return(Tier),
    /// A tier's volatility.
    Volatility(Tier),
    /// The correlation between tiers.
    Correlation,
    /// The share of a couple's spending that continues after the first death.
    SurvivorExpenseFactor,
}

impl Assumption {
    /// Every one, in the order the file gives them.
    pub fn all() -> impl Iterator<Item = Assumption> {
        std::iter::once(Assumption::Inflation)
            .chain(Tier::ALL.map(Assumption::Return))
            .chain(Tier::ALL.map(Assumption::Volatility))
            .chain([Assumption::Correlation, Assumption::SurvivorExpenseFactor])
    }

    /// Its path within the assumptions: `inflation`, `returns.moderate`, `volatility.moderate`, `correlation` or
    /// `survivor_expense_factor`.
    pub fn path(self) -> String {
        match self {
            Assumption::Inflation => "inflation".to_owned(),
            Assumption::Return(t) => format!("returns.{}", t.name()),
            Assumption::Volatility(t) => format!("volatility.{}", t.name()),
            Assumption::Correlation => "correlation".to_owned(),
            Assumption::SurvivorExpenseFactor => "survivor_expense_factor".to_owned(),
        }
    }
}

/// A kind of run, as a refusal names it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    /// The single (deterministic) projection.
    Projection,
    /// Monte Carlo, which runs the single projection too.
    MonteCarlo,
    /// The back-test on the user's history, whose spending rule measures against a deterministic reference path.
    Backtest,
}

impl RunKind {
    /// Its stable code: `projection`, `monte_carlo` or `backtest`.
    pub fn code(self) -> &'static str {
        match self {
            RunKind::Projection => "projection",
            RunKind::MonteCarlo => "monte_carlo",
            RunKind::Backtest => "backtest",
        }
    }
}

/// A run was refused because an assumption it needs is not entered (§11.8, AGENTS rule 15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotEntered {
    /// The first assumption the run needs that is not entered.
    pub assumption: Assumption,
    /// The run that needs it.
    pub run: RunKind,
}

impl NotEntered {
    /// The refusal as an [`Issue`] (code `assumption_not_entered`, path `assumptions.<assumption>`), for a run that
    /// reports its refusals as issues.
    pub fn issue(&self) -> Issue {
        Issue {
            code: "assumption_not_entered".to_owned(),
            path: format!("assumptions.{}", self.assumption.path()),
            message: "The run needs this assumption, and it is not entered.".to_owned(),
            citation: None,
        }
    }
}

/// The assumptions a run uses, every one it needs entered (from [`Assumptions::resolve`]). A tier no account uses, and
/// what the run does not need, hold a stand-in that never reaches a result: 0 for a rate and a spread, and a correlation
/// of 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// Yearly inflation.
    pub inflation: f64,
    /// Each tier's mean return.
    pub returns: StrategyRates,
    /// Each tier's volatility.
    pub volatility: StrategyRates,
    /// The Monte Carlo distribution.
    pub shape: ReturnShape,
    /// The deterministic projection's rate.
    pub deterministic_rate: DeterministicRate,
    /// Correlation between tiers.
    pub correlation: Correlation,
}

/// Inflation, returns and the other assumptions a scenario makes (§5.3).
///
/// `sources` may be left out when it is read, as a file from before #401 has none: each value given is then `Entered`
/// and each `null` `NotEntered`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(from = "AssumptionsIn")]
pub struct Assumptions {
    /// Yearly inflation, as a fraction; `None` when not entered.
    pub inflation: Option<f64>,
    /// Each tier's nominal arithmetic mean yearly return.
    pub returns: TierRates,
    /// Each tier's standard deviation of the yearly return.
    pub volatility: TierRates,
    /// The Monte Carlo distribution.
    pub shape: ReturnShape,
    /// The deterministic projection's rate.
    pub deterministic_rate: DeterministicRate,
    /// Correlation between tiers; `None` when not entered.
    pub correlation: Option<Correlation>,
    /// From when leftover income is reinvested; before it, it counts as spent (§7.7).
    pub sweep_surplus_from: Option<StreamBoundary>,
    /// The account leftover income is reinvested in.
    pub reinvest_into: Option<AccountId>,
    /// The share of a couple's expenses that continues after the first death (ported step-down), as a fraction; `None`
    /// when not entered. A one-person plan stores 1, which the projection never uses (§11.8).
    pub survivor_expense_factor: Option<f64>,
    /// Where each of inflation, the returns, the volatility, the correlation and the survivor expense factor came from.
    pub sources: AssumptionSources,
}

/// [`Assumptions`] as read, `sources` optional.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssumptionsIn {
    inflation: Option<f64>,
    returns: TierRates,
    volatility: TierRates,
    shape: ReturnShape,
    deterministic_rate: DeterministicRate,
    correlation: Option<Correlation>,
    sweep_surplus_from: Option<StreamBoundary>,
    reinvest_into: Option<AccountId>,
    survivor_expense_factor: Option<f64>,
    #[serde(default)]
    sources: Option<AssumptionSources>,
}

impl From<AssumptionsIn> for Assumptions {
    fn from(a: AssumptionsIn) -> Self {
        let mut out = Assumptions {
            inflation: a.inflation,
            returns: a.returns,
            volatility: a.volatility,
            shape: a.shape,
            deterministic_rate: a.deterministic_rate,
            correlation: a.correlation,
            sweep_surplus_from: a.sweep_surplus_from,
            reinvest_into: a.reinvest_into,
            survivor_expense_factor: a.survivor_expense_factor,
            sources: AssumptionSources::entered(),
        };
        out.sources = a.sources.unwrap_or_else(|| out.sources_from_values());
        out
    }
}

impl Assumptions {
    /// Every value entered, each source `Entered`.
    pub fn entered(
        inflation: f64,
        returns: StrategyRates,
        volatility: StrategyRates,
        correlation: Correlation,
    ) -> Assumptions {
        Assumptions {
            inflation: Some(inflation),
            returns: returns.into(),
            volatility: volatility.into(),
            shape: ReturnShape::default(),
            deterministic_rate: DeterministicRate::default(),
            correlation: Some(correlation),
            sweep_surplus_from: None,
            reinvest_into: None,
            survivor_expense_factor: Some(1.0),
            sources: AssumptionSources::entered(),
        }
    }

    /// Whether `assumption` has a value.
    pub fn is_entered(&self, assumption: Assumption) -> bool {
        match assumption {
            Assumption::Inflation => self.inflation.is_some(),
            Assumption::Return(t) => self.returns.get(t).is_some(),
            Assumption::Volatility(t) => self.volatility.get(t).is_some(),
            Assumption::Correlation => self.correlation.is_some(),
            Assumption::SurvivorExpenseFactor => self.survivor_expense_factor.is_some(),
        }
    }

    /// Where `assumption` came from.
    pub fn source(&self, assumption: Assumption) -> &AssumptionSource {
        let s = &self.sources;
        match assumption {
            Assumption::Inflation => &s.inflation,
            Assumption::Return(t) => s.returns.get(t),
            Assumption::Volatility(t) => s.volatility.get(t),
            Assumption::Correlation => &s.correlation,
            Assumption::SurvivorExpenseFactor => &s.survivor_expense_factor,
        }
    }

    fn source_mut(&mut self, assumption: Assumption) -> &mut AssumptionSource {
        let s = &mut self.sources;
        match assumption {
            Assumption::Inflation => &mut s.inflation,
            Assumption::Return(t) => s.returns.get_mut(t),
            Assumption::Volatility(t) => s.volatility.get_mut(t),
            Assumption::Correlation => &mut s.correlation,
            Assumption::SurvivorExpenseFactor => &mut s.survivor_expense_factor,
        }
    }

    /// Whether `assumption` has the same value here as in `other` (`None` the same as `None`).
    fn same_value(&self, other: &Assumptions, assumption: Assumption) -> bool {
        match assumption {
            Assumption::Inflation => self.inflation == other.inflation,
            Assumption::Return(t) => self.returns.get(t) == other.returns.get(t),
            Assumption::Volatility(t) => self.volatility.get(t) == other.volatility.get(t),
            Assumption::Correlation => self.correlation == other.correlation,
            Assumption::SurvivorExpenseFactor => self.survivor_expense_factor == other.survivor_expense_factor,
        }
    }

    /// The sources the values alone give: `Entered` for each value, `NotEntered` for each `None`.
    pub fn sources_from_values(&self) -> AssumptionSources {
        let mut out = AssumptionSources::entered();
        for assumption in Assumption::all() {
            let entered = self.is_entered(assumption);
            let slot = match assumption {
                Assumption::Inflation => &mut out.inflation,
                Assumption::Return(t) => out.returns.get_mut(t),
                Assumption::Volatility(t) => out.volatility.get_mut(t),
                Assumption::Correlation => &mut out.correlation,
                Assumption::SurvivorExpenseFactor => &mut out.survivor_expense_factor,
            };
            *slot = if entered { AssumptionSource::Entered } else { AssumptionSource::NotEntered };
        }
        out
    }

    /// Sets the sources after an edit from `before` (§11.8, #401): a value that changed becomes `Entered`, or
    /// `NotEntered` when it was taken away; one that did not change keeps the source it had before. The sources these
    /// assumptions carry themselves are not used.
    pub fn restamp_from(&mut self, before: &Assumptions) {
        for assumption in Assumption::all() {
            let source = if self.same_value(before, assumption) {
                before.source(assumption).clone()
            } else if self.is_entered(assumption) {
                AssumptionSource::Entered
            } else {
                AssumptionSource::NotEntered
            };
            *self.source_mut(assumption) = source;
        }
    }

    /// The assumptions `run` needs, for a plan whose accounts use `tiers`, in the order a refusal names them:
    /// inflation (the single projection and Monte Carlo), then each tier's return, then each tier's volatility (Monte
    /// Carlo, or a deterministic path at the `Median` rate, which is worked out from the spread), then the correlation
    /// (Monte Carlo).
    ///
    /// The back-test runs on its history's returns and inflation. What it needs is what its spending rule's reference
    /// path, a deterministic path, needs: each tier's return, and at `Median` its volatility. A plan with no spending
    /// rule passes no tiers ([`crate::model::plan::Plan::resolve_assumptions`]), so it needs nothing.
    ///
    /// The survivor expense factor is not listed: whether a run needs it turns on the plan's people, which the
    /// assumptions do not know, so [`crate::model::plan::Plan::resolve_assumptions`] asks for it for a couple.
    pub fn needed(&self, tiers: &BTreeSet<Tier>, run: RunKind) -> Vec<Assumption> {
        let median = self.deterministic_rate == DeterministicRate::Median;
        let (inflation, volatility) = match run {
            RunKind::Projection => (true, median),
            RunKind::MonteCarlo => (true, true),
            RunKind::Backtest => (false, median),
        };
        let mut out = Vec::new();
        if inflation {
            out.push(Assumption::Inflation);
        }
        out.extend(tiers.iter().map(|t| Assumption::Return(*t)));
        if volatility {
            out.extend(tiers.iter().map(|t| Assumption::Volatility(*t)));
        }
        if run == RunKind::MonteCarlo {
            out.push(Assumption::Correlation);
        }
        out
    }

    /// The values `run` uses, for a plan whose accounts use `tiers`.
    ///
    /// # Errors
    /// [`NotEntered`] naming the first assumption [`Assumptions::needed`] lists that is not entered.
    pub fn resolve(&self, tiers: &BTreeSet<Tier>, run: RunKind) -> Result<Resolved, NotEntered> {
        if let Some(assumption) = self.needed(tiers, run).into_iter().find(|a| !self.is_entered(*a)) {
            return Err(NotEntered { assumption, run });
        }
        let rates = |r: &TierRates| StrategyRates {
            very_aggressive: r.very_aggressive.unwrap_or(0.0),
            aggressive: r.aggressive.unwrap_or(0.0),
            moderate: r.moderate.unwrap_or(0.0),
            conservative: r.conservative.unwrap_or(0.0),
            very_conservative: r.very_conservative.unwrap_or(0.0),
        };
        Ok(Resolved {
            inflation: self.inflation.unwrap_or(0.0),
            returns: rates(&self.returns),
            volatility: rates(&self.volatility),
            shape: self.shape,
            deterministic_rate: self.deterministic_rate,
            correlation: self.correlation.clone().unwrap_or(Correlation::Uniform(1.0)),
        })
    }
}
