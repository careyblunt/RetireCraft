//! Currencies, and writing and reading money amounts for a formatting region (docs/07 §12.4).
//!
//! `craft-i18n` writes numbers for a region but has no currency data, so this crate takes the
//! symbol, its position and spacing, the minor-unit digits and the compact forms from CLDR
//! through ICU4X (`icu_experimental`). No ICU type appears in this crate's API, so the source can
//! change, and the crate can move to craft-libs as `craft-money`.
//!
//! Amounts are `f64`, as everywhere in RetireCraft. Rounding to the currency's minor unit (or to
//! whole units) happens once, in [`Money::format`] for what is shown, and in [`Money::entry`] for what is typed
//! (P8). Reading text back goes through [`craft::i18n::Format::parse`], so it accepts what people type and paste.
//!
//! The decimal and grouping marks a system sets (`Region::decimal`, `Region::grouping`) apply to
//! plain numbers in `craft-i18n`; money follows the number locale's CLDR patterns, which is what
//! CLDR defines a currency pattern for.

mod currency;
mod error;
mod money;

pub use currency::Currency;
pub use error::MoneyError;
pub use money::{Money, Style};
