//! The UK fill targets (uk.md §19; docs/07 §7.4): their ids and labels, and the level each one
//! sets on a person's taxable non-savings, non-dividend income, where pension withdrawals land.

use retirecraft_core::{TargetScope, TargetSpec};

/// Income up to the personal allowance, after any taper and any Marriage Allowance given up.
pub const PERSONAL_ALLOWANCE: &str = "uk.personal_allowance";
/// The top of the basic-rate band: the rest of the UK's basic rate limit, or the Scottish basic
/// band for a Scottish taxpayer.
pub const BASIC_RATE_TOP: &str = "uk.basic_rate_top";
/// The top of the higher-rate band: where the additional rate (rest of the UK) or the top rate
/// (Scotland) starts.
pub const HIGHER_RATE_TOP: &str = "uk.higher_rate_top";
/// Adjusted net income of £100,000, where the personal allowance taper starts.
pub const TAPER_START: &str = "uk.taper_start";
/// The tax-free cash left: draw only what comes out tax-free (uk.md §3.4).
pub const TAX_FREE_ONLY: &str = "uk.tax_free_only";
/// The top of the Scottish basic-rate band, where the intermediate rate starts.
pub const SCOTTISH_BASIC_TOP: &str = "uk.scottish_basic_top";
/// The top of the Scottish intermediate-rate band, where the Scottish higher rate starts.
pub const SCOTTISH_INTERMEDIATE_TOP: &str = "uk.scottish_intermediate_top";
/// The UK basic rate limit, which governs savings, dividends and gains for every taxpayer.
pub const UK_BASIC_RATE_LIMIT: &str = "uk.uk_basic_rate_limit";
/// The top of the Scottish higher-rate band, where the advanced rate starts.
pub const SCOTTISH_HIGHER_TOP: &str = "uk.scottish_higher_top";

/// Every target, each belonging to a person (uk.md §19: `TargetSpec` per person).
pub fn specs() -> Vec<TargetSpec> {
    let target = |id: &str, label_key| TargetSpec { id: id.to_owned(), scope: TargetScope::Person, label_key };
    vec![
        target(PERSONAL_ALLOWANCE, "Personal allowance"),
        target(BASIC_RATE_TOP, "Top of the basic-rate band"),
        target(HIGHER_RATE_TOP, "Top of the higher-rate band"),
        target(TAPER_START, "Where the personal allowance starts to be withdrawn"),
        target(TAX_FREE_ONLY, "Tax-free cash only"),
        target(SCOTTISH_BASIC_TOP, "Top of the Scottish basic-rate band"),
        target(SCOTTISH_INTERMEDIATE_TOP, "Top of the Scottish intermediate-rate band"),
        target(UK_BASIC_RATE_LIMIT, "UK basic rate limit"),
        target(SCOTTISH_HIGHER_TOP, "Top of the Scottish higher-rate band"),
    ]
}

/// What a target measures a person's NSND income against (uk.md §19).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    /// The personal allowance itself.
    Allowance,
    /// The personal allowance plus this limit on taxable income, which relief-at-source
    /// contributions extend (§5.2).
    AboveAllowance(f64),
    /// Adjusted net income of this amount (§2.5).
    AdjustedNetIncome(f64),
}
