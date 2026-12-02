//! The fiscal-year period grid (docs/07 §5.1). Each period is one fiscal year of the household's
//! pack; period 0 is a stub from the plan's first month to the month before the next fiscal-year
//! start; the last period ends at the end of the fiscal year in which the last person dies.
//!
//! Issue #24 owns this file and adds the grid:
//!
//! ```text
//! pub fn grid(start: YearMonth, last_death: YearMonth, fiscal: FiscalYear) -> Vec<Period>;
//! ```

use serde::Serialize;

use crate::time::YearMonth;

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
