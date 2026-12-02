// Ported from `period_count` and `calendar_period` in `crates/engine/src/sim/mod.rs` in
// eelozano/retirement at 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique
// Lozano. MIT licence.
// Changes: periods are fiscal years with a stub first period, not calendar years; `last_death` is
// the month of the last death and is inclusive (eelozano's `end` is the first month after the
// plan); the grid is bounded at `MAX_PERIODS`.
//! The fiscal-year period grid (docs/07 §5.1). Each period is one fiscal year of the household's
//! pack; period 0 is a stub from the plan's first month to the month before the next fiscal-year
//! start; the last period ends at the end of the fiscal year in which the last person dies.
//!
//! This replaces eelozano's calendar-year grid (eelozano `docs/ARCHITECTURE.md` §4): [`grid`]
//! cuts the same span at fiscal-year starts instead of at January.

use serde::Serialize;

use crate::time::{FiscalYear, YearMonth};

/// One period of the grid (§5.1).
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Period {
    /// Its index; 0 is the first.
    pub index: usize,
    /// The year its fiscal year starts in.
    pub tax_year: i32,
    /// Its first month.
    pub start: YearMonth,
    /// The month after it: `[start, end)`.
    pub end: YearMonth,
    /// Its share of a full fiscal year; below 1 only for a stub.
    pub fraction: f64,
}

impl Period {
    /// How many months it covers.
    pub fn months(&self) -> i64 {
        self.start.months_until(self.end)
    }

    /// Whether `month` falls in it.
    pub fn contains(&self, month: YearMonth) -> bool {
        self.start <= month && month < self.end
    }
}

/// The most periods a grid holds: 150 fiscal years. A date past that is hostile or mistaken input
/// (§14.5), and the grid stops there rather than allocate for it; validation (#26) refuses it.
pub const MAX_PERIODS: usize = 150;

/// The period grid (§5.1): one period per fiscal year from `start`, the first a stub that runs to
/// the month before the next fiscal-year start (a full year when `start` is itself a start), the
/// last ending at the end of the fiscal year containing `last_death`.
///
/// `last_death` is the month of the last death and is **inclusive**: the person is alive in that
/// month, so a death in the first month of a fiscal year still opens that year's period. eelozano
/// treats its plan end as the first month nobody is alive, and so has no such period; this is a
/// documented difference from eelozano (§14.2).
///
/// The grid is empty when `last_death` is before `start`, as in eelozano, and holds at most
/// [`MAX_PERIODS`] periods. A `start` within a year of the top of the `i32` year range also gives
/// an empty grid, since its first period would have no end.
pub fn grid(start: YearMonth, last_death: YearMonth, fiscal: FiscalYear) -> Vec<Period> {
    let mut periods = Vec::new();
    let mut period_start = start;
    while period_start <= last_death && periods.len() < MAX_PERIODS {
        let end = fiscal.next_start_after(period_start);
        if end <= period_start {
            break;
        }
        periods.push(Period {
            index: periods.len(),
            tax_year: fiscal.tax_year_of(period_start),
            start: period_start,
            end,
            fraction: period_start.months_until(end) as f64 / 12.0,
        });
        period_start = end;
    }
    periods
}

/// The index of the period containing `month`, or `None` outside the grid.
pub fn period_index(periods: &[Period], month: YearMonth) -> Option<usize> {
    periods.iter().position(|p| p.contains(month))
}
