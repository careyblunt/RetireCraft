// Type shape ported from `crates/engine/src/sim/monte_carlo.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Monte Carlo (docs/07 §7.5). The ported rayon loop keeps paths in order, so results are
//! identical bit for bit whatever the thread count. Issue #33 owns this file and adds:
//!
//! ```text
//! pub fn monte_carlo(
//!     run: &PreparedRun,
//!     returns: &dyn ReturnModel,
//!     paths: u32,
//!     control: Option<&RunControl>,
//! ) -> Result<MonteCarloResult, Cancelled>;
//! ```
//!
//! The default is 1,000 paths and the cap is 10,000.

use std::sync::atomic::{AtomicBool, AtomicU32};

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
