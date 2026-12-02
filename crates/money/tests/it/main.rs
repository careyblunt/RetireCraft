//! One integration test binary for `retirecraft-money` (AGENTS.md rule 27).
//!
//! Strings from CLDR are asserted only in `cldr.rs`, each with the CLDR version it comes from.

mod cldr;
mod hostile;
mod parse;
mod relations;

use craft::i18n::Region;
use retirecraft_money::Currency;

/// Regions with every pattern family CLDR has: symbol before and after the number, with and
/// without a space, Indian grouping, Arabic digits and right-to-left marks, a space as grouping,
/// and the Swiss `¤-#` negative.
pub const REGIONS: &[&str] = &[
    "en-US", "en-GB", "en-IN", "de-DE", "de-CH", "fr-FR", "es-MX", "pt-BR", "sv-SE", "pl-PL", "ru-RU", "tr-TR",
    "ja-JP", "zh-CN", "ko-KR", "ar-EG", "fa-IR", "he-IL", "hi-IN",
];

/// Currencies with 2, 0 and 3 minor digits, and ones that are a symbol in one region and a code
/// in another.
pub fn currencies() -> Vec<Currency> {
    ["USD", "GBP", "EUR", "JPY", "CHF", "KWD", "CAD"].iter().filter_map(|c| Currency::from_code(c).ok()).collect()
}

/// Amounts from a cent to billions, with fractions that round up and down.
pub const AMOUNTS: &[f64] =
    &[0.0, 0.004, 0.5, 1.0, 12.345, 999.99, 1_234.5, 85_000.0, 1_234_567.891, 98_765_432_100.12];

pub fn regions() -> impl Iterator<Item = Region> {
    REGIONS.iter().map(|tag| Region::from_tag(tag))
}
