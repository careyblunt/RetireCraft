// Type shape ported from `crates/engine/src/sim/historical.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: no embedded data; the series comes from the user's file, parsed by `ops` (M2).
//
//! The back-test mechanism (docs/07 §7.5). No historical data ships at 1.0: the core takes a
//! series already parsed from the user's file. Issue #33 owns this file.

use serde::{Deserialize, Serialize};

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
