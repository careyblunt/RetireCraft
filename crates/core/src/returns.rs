// Type shape ported from `crates/engine/src/strategies/returns.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the seed is `u64`; stress sequences are added (§7.5).
//
//! Return models and stress tests (docs/07 §7.5). Issue #28 owns this file and adds
//! `FixedReturns`, `StochasticReturns` (with `LogNormal` and correlation), `HistoricalReturns` and
//! `ScriptedReturns`, each implementing [`ReturnModel`].

use serde::{Deserialize, Serialize};

use crate::model::assumptions::StrategyRates;
use crate::model::stream::StreamBoundary;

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
