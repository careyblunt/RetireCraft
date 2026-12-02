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

/// The period grid (§5.1): one period per fiscal year from `start`, the first a stub that runs to
/// the month before the next fiscal-year start (a full year when `start` is itself a start), the
/// last ending at the end of the fiscal year containing `last_death`. A `last_death` before
/// `start` gives the stub alone, so a run always has a period.
pub fn grid(start: YearMonth, last_death: YearMonth, fiscal: FiscalYear) -> Vec<Period> {
    let last_end = fiscal.next_start_after(last_death.max(start));
    let mut periods = Vec::new();
    let mut period_start = start;
    while period_start < last_end {
        let end = fiscal.next_start_after(period_start);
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
