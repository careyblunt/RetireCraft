// Type shape ported from `crates/engine/src/model/year_month.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Months and fiscal years (docs/07 §5.1). Behaviour (month arithmetic, the fiscal year a month
//! belongs to) arrives with issue #24, which owns this file.

use serde::{Deserialize, Serialize};

/// A calendar month: the engine's unit of time (§5.1). The model has no day-level dates except a
/// person's or dependant's date of birth.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(deny_unknown_fields)]
pub struct YearMonth {
    /// The calendar year.
    pub year: i32,
    /// The month, 1 (January) to 12 (December).
    pub month: u8,
}

/// A calendar date, for a date of birth or a source's date read (§5.1). The engine steps in
/// months; a pack that needs the day reads it in `prepare`. Defined in the seam PR (#23) in place
/// of `chrono::NaiveDate`, which RUSTSEC-2026-0543 marks unmaintained. Issue #24 adds the shared,
/// tested helpers both packs use: whether a date exists, the month an age is reached, and an
/// anniversary with an explicit rule for 29 February. The core's validation (#26) checks every
/// date and month in a plan, however it arrived.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(deny_unknown_fields)]
pub struct Date {
    /// The calendar year.
    pub year: i32,
    /// The month, 1–12.
    pub month: u8,
    /// The day of the month, 1–31.
    pub day: u8,
}

/// When a pack's fiscal year starts (§5.1). Each period of the grid is one fiscal year.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FiscalYear {
    /// The calendar month, 1–12, in which the fiscal year starts.
    pub start_month: u8,
}
