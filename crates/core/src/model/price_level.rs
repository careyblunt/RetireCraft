// Type shape ported from `crates/engine/src/model/price_level.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the path is laid on the fiscal-year grid; its cached levels are left to issue #24.
//
//! The price level a run is measured against (docs/07 §7.2): nominal figures plus deflators.
//! Behaviour (growth over a span, the deflator) arrives with issue #24, which owns this file.

use crate::time::YearMonth;

/// How prices move through a run (§7.2, ported).
#[derive(Clone, Debug, PartialEq)]
pub enum PriceLevel {
    /// One yearly rate, every year.
    Constant(f64),
    /// One rate per period, then `assumed` past the end: a stress test's inflation (§7.5) or a
    /// history file's.
    Path(PricePath),
}

/// A sequence of yearly inflation rates laid on the projection's periods (§7.2).
#[derive(Clone, Debug, PartialEq)]
pub struct PricePath {
    /// The plan's first month, where period 0 starts.
    pub start: YearMonth,
    /// The rate before the sequence and past its end: the scenario's own inflation.
    pub assumed: f64,
    /// `rates[n]` is the yearly inflation in period `n`.
    pub rates: Vec<f64>,
}
