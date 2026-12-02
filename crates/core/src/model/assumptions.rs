// Type shape ported from `crates/engine/src/model/assumptions.rs` and `model/strategy.rs` in
// eelozano/retirement at 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique
// Lozano. MIT licence. Changes: the filing, regional, benefit and dividend fields go to the
// pack's scenario data; the return shape, the deterministic rate and correlation are added
// (§7.5); the drawdown policy moves to the scenario.
//
//! The economic assumptions on a scenario (docs/07 §5.3, §7.5). Issue #26 owns this file.

use serde::{Deserialize, Serialize};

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

/// Inflation, returns and the other assumptions a scenario makes (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Assumptions {
    /// Yearly inflation, as a fraction.
    pub inflation: f64,
    /// Each tier's nominal arithmetic mean yearly return.
    pub returns: StrategyRates,
    /// Each tier's standard deviation of the yearly return.
    pub volatility: StrategyRates,
    /// The Monte Carlo distribution.
    pub shape: ReturnShape,
    /// The deterministic projection's rate.
    pub deterministic_rate: DeterministicRate,
    /// Correlation between tiers.
    pub correlation: Correlation,
    /// From when leftover income is reinvested; before it, it counts as spent (§7.7).
    pub sweep_surplus_from: Option<StreamBoundary>,
    /// The account leftover income is reinvested in.
    pub reinvest_into: Option<AccountId>,
    /// The share of expenses that continues after the first death (ported step-down).
    pub survivor_expense_factor: f64,
}
