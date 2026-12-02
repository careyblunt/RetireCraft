// Ported from `crates/engine/src/model/year_month.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Months, fiscal years and the calendar helpers on `Date` (docs/07 §5.1, §6.6). No `chrono`:
//! RUSTSEC-2026-0543 marks it unmaintained, and `cargo deny` refuses it as a direct dependency.
//!
//! Changes against `year_month.rs` in eelozano: a month outside 1–12 is a [`TimeError`] where
//! eelozano panicked (R19), and a month index past the range of `i32` years saturates.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why a month or a date was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeError {
    /// A month outside 1–12.
    InvalidMonth {
        /// The month given.
        month: u8,
    },
    /// A date that is not on the calendar, such as 31 April or 29 February in a common year.
    InvalidDate {
        /// The year given.
        year: i32,
        /// The month given.
        month: u8,
        /// The day given.
        day: u8,
    },
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeError::InvalidMonth { month } => write!(f, "month {month} is not in 1..=12"),
            TimeError::InvalidDate { year, month, day } => {
                write!(f, "{year:04}-{month:02}-{day:02} is not a date on the calendar")
            }
        }
    }
}

impl std::error::Error for TimeError {}

/// Whether `year` has a 29 February (proleptic Gregorian).
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days in a month, or `None` for a month outside 1–12.
pub fn days_in_month(year: i32, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 if is_leap_year(year) => Some(29),
        2 => Some(28),
        _ => None,
    }
}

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

impl YearMonth {
    /// A month, refusing one outside 1–12.
    pub fn new(year: i32, month: u8) -> Result<Self, TimeError> {
        if (1..=12).contains(&month) { Ok(Self { year, month }) } else { Err(TimeError::InvalidMonth { month }) }
    }

    /// Months since year 0, for ordering and duration arithmetic.
    pub fn month_index(self) -> i64 {
        i64::from(self.year) * 12 + (i64::from(self.month) - 1)
    }

    /// The month at a [`YearMonth::month_index`]. A year past the range of `i32` saturates.
    pub fn from_month_index(index: i64) -> Self {
        match i32::try_from(index.div_euclid(12)) {
            Ok(year) => Self { year, month: u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1) },
            Err(_) if index < 0 => Self { year: i32::MIN, month: 1 },
            Err(_) => Self { year: i32::MAX, month: 12 },
        }
    }

    /// This month moved by `months`, which may be negative.
    pub fn add_months(self, months: i64) -> Self {
        Self::from_month_index(self.month_index().saturating_add(months))
    }

    /// This month moved by `years`, which may be negative.
    pub fn add_years(self, years: i32) -> Self {
        self.add_months(i64::from(years) * 12)
    }

    /// Whole months from `self` to `other` (negative if `other` is earlier).
    pub fn months_until(self, other: Self) -> i64 {
        other.month_index() - self.month_index()
    }
}

impl fmt::Display for YearMonth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl Date {
    /// A date, refusing one that is not on the calendar.
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self, TimeError> {
        let date = Self { year, month, day };
        if date.exists() { Ok(date) } else { Err(TimeError::InvalidDate { year, month, day }) }
    }

    /// Whether this date is on the calendar. A `Date` built by hand or read from a file may not
    /// be, so validation (#26) asks this of every date in a household.
    pub fn exists(self) -> bool {
        days_in_month(self.year, self.month).is_some_and(|last| (1..=last).contains(&self.day))
    }

    /// The month this date falls in.
    pub fn year_month(self) -> YearMonth {
        YearMonth { year: self.year, month: self.month }
    }

    /// The date's anniversary in `year`: the same month and day. A 29 February falls on 28
    /// February in a year that is not a leap year (the rule both packs share). `None` if this
    /// date does not exist.
    pub fn anniversary(self, year: i32) -> Option<Date> {
        if !self.exists() {
            return None;
        }
        let day = if self.month == 2 && self.day == 29 && !is_leap_year(year) { 28 } else { self.day };
        Some(Date { year, month: self.month, day })
    }

    /// The month in which someone born on this date reaches `age` whole years: the month of
    /// their `age`th birthday. `None` if this date does not exist, or the year overflows. A pack
    /// whose rules turn on the day (a birthday on the 1st or the 6th) reads `day` itself.
    pub fn month_reaching_age(self, age: u8) -> Option<YearMonth> {
        let birthday = self.anniversary(self.year.checked_add(i32::from(age))?)?;
        Some(birthday.year_month())
    }
}

impl FiscalYear {
    /// The start month, held to 1–12 (validation, #26, reports one outside it).
    fn start(self) -> u8 {
        self.start_month.clamp(1, 12)
    }

    /// The year in which the fiscal year containing `month` starts. For a fiscal year starting
    /// in April, February 2027 is in the year that started in 2026.
    pub fn tax_year_of(self, month: YearMonth) -> i32 {
        if month.month >= self.start() { month.year } else { month.year.saturating_sub(1) }
    }

    /// The first month of the fiscal year that starts in `tax_year`.
    pub fn start_of(self, tax_year: i32) -> YearMonth {
        YearMonth { year: tax_year, month: self.start() }
    }

    /// The first fiscal-year start strictly after `month`. A month that is itself a start gives
    /// the next one, a year on.
    pub fn next_start_after(self, month: YearMonth) -> YearMonth {
        self.start_of(self.tax_year_of(month).saturating_add(1))
    }
}
