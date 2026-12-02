// Ported from `crates/engine/src/sim/mod.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! The simulation: the period pipeline over the fiscal-year grid (docs/07 §7.1, P1). Issue #32
//! owns this module and adds:
//!
//! ```text
//! pub fn prepare_run(
//!     plan: &Plan,
//!     pack: &dyn Jurisdiction,
//!     figures: &FiguresTimeline,
//!     prices: &PriceLevel,
//! ) -> Result<PreparedRun, Vec<Issue>>;
//!
//! pub fn simulate(run: &PreparedRun, returns: &dyn ReturnModel, path: u64) -> Projection;
//! ```
//!
//! `prepare_run` does the work that is once for a run, not once per path (§7.1 "Before the first
//! period"): `Jurisdiction::prepare`, the milestones, the debt schedules, the timeline and the
//! grid. `PreparedRun` is `Sync`, so Monte Carlo shares one across paths; each path keeps its own
//! copy of pack state. `simulate` is deterministic for a given run, return model and path (R26).

pub mod period;
pub mod projection;
pub mod survivor;
