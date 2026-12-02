// Type shape ported from `crates/engine/src/model/year_month.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Months and fiscal years (docs/07 §5.1). Behaviour (month arithmetic, the fiscal year a month
//! belongs to) arrives with issue #24, which owns this file.

use serde::{Deserialize, Serialize};

/// A calendar month: the engine's unit of time (§5.1). The model has no day-level dates except a
/// person's or dependant's date of birth.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YearMonth {
    /// The calendar year.
    pub year: i32,
    /// The month, 1 (January) to 12 (December).
    pub month: u8,
}

/// A calendar date, for a date of birth or a source's date read (§5.1). Data only: the engine
/// steps in months and does no day-level calendar maths; a pack that needs the day reads it in
/// `prepare`, and checking that a date exists is the store's (#27). Defined in the seam PR (#23)
/// in place of `chrono::NaiveDate`, which RUSTSEC-2026-0543 marks unmaintained.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
pub struct FiscalYear {
    /// The calendar month, 1–12, in which the fiscal year starts.
    pub start_month: u8,
}
