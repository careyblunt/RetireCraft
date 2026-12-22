//! The US pack's figures (docs/07 §6.4, R4): the built-in 2026 year, the scheduled changes in law,
//! the reader for a user's figures file and how later years are filled.
//!
//! **2026 is the latest built-in year.** 2027's figures are published, but the lead decided that
//! 2027 becomes a built-in year only once the US Verifier has read the 2027 tables in the IRB
//! 2026-48 text itself (us.md §9 Q4).
//!
//! **What a year holds.** The federal income tax figures (us.md §3.2–§3.7) and the contribution
//! limits (§11.1–§11.6). State figures (§17), Medicare and IRMAA (§16) and the poverty guidelines
//! for the ACA warning (§15) come with the issues that use them.
//!
//! **Later years.** The pack indexes (`LaterYears::Indexed`, §6.4): each indexed figure is the last
//! known year's, raised by the scenario's price level and rounded down to its statutory step; a
//! figure the statute fixes is held; then every scheduled change that has taken effect applies.
//! [`FIGURES`] says, for each figure, which it is and why.

use std::collections::BTreeMap;

use retirecraft_core::model::price_level::{PriceCurve, index_to};
use retirecraft_core::{
    Citation, DefaultAssumptions, FigureIndexing, FigureInfo, FigureOverrides, FigureUnit, FigureValue, Figures,
    FiguresSource, FiguresTimeline, Issue, LaterYears, LifeExpectancyDefault, PackData, ScheduledChange, Warning,
};
use serde_json::{Map, Value, json};

use crate::schema::{child, issue};
use crate::sources;
use crate::state_figures::{self, STATE_FIGURES};

/// The pack's id, on its figures.
pub const PACK_ID: &str = "us";

/// The tax years with built-in figures (us.md §9 Q4).
pub const BUILT_IN_YEARS: [i32; 1] = [2026];

/// The revision of the built-in 2026 year (R4). Raised to correct an error or to add figures, with a
/// release note: 2 adds the state figures of #83 (us.md §17); 3 adds those of Pennsylvania, Illinois,
/// Georgia, North Carolina, New Jersey and Virginia (§17.6, §17.7, §17.10, §17.11, §17.13, §17.14);
/// 4 adds the amounts the statute fixes: the §121 exclusions, the §1211(b) capital-loss limit, the
/// §86 base and adjusted base amounts and the §219(g)(2)(B) phase-out floor (§11.4, §12.7, §13.1,
/// §13.2).
pub const REVISION_2026: u32 = 4;

/// How a figure is carried into a year past the last known one (§6.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Indexing {
    /// Indexed by prices and rounded down to a multiple of this step.
    Step(f64),
    /// Indexed by prices, with no rounding: the statute's rounding rule for it was not read
    /// (us.md §19, §9 Q20; the Verifier confirms).
    Unrounded,
    /// Fixed in the statute: never indexed.
    Fixed,
    /// Set by the statute as a multiple of another figure, so a later year takes that figure,
    /// once indexed, times `by`.
    Scaled {
        /// The figure it follows.
        of: &'static str,
        /// The multiple.
        by: f64,
    },
}

/// The code [`FigureInfo`] gives for the index the pack's indexed figures follow: prices, as the
/// scenario's price level gives them (us.md §3.3, §19; docs/07 §6.4).
pub const PRICES_INDEX: &str = "prices";

impl FigureSpec {
    /// What [`FigureInfo`] says of this figure (#117, #224): its [`label`], its [`unit`](Self::unit),
    /// and how it moves. A rate is never indexed, whatever its indexing says; a fixed figure is
    /// held. Every figure the pack holds may be changed by the user, a scaled one included: the
    /// multiple sets it only in later years. How it moves and whether it is editable never depend
    /// on the label: a figure with no label is shown by its name, which the ops label test refuses.
    pub fn info(&self) -> FigureInfo {
        let indexing = match self.indexing {
            _ if self.kind == Kind::Rate => FigureIndexing::Held,
            Indexing::Step(_) | Indexing::Unrounded => FigureIndexing::Indexed { by: PRICES_INDEX.to_owned() },
            Indexing::Fixed => FigureIndexing::Held,
            Indexing::Scaled { of, by } => FigureIndexing::Scaled { of: of.to_owned(), factor: by },
        };
        let label = label(self.name).unwrap_or(self.name).to_owned();
        FigureInfo { label, unit: self.unit(), indexing, editable: true }
    }

    /// What its value measures (#224): an amount is money, except the tax year California's
    /// published phase-out starts are for, which the pack reads as a plain amount; a rate is a rate;
    /// a rate schedule is one.
    pub fn unit(&self) -> FigureUnit {
        match self.kind {
            Kind::Amount if self.name == state_figures::CA_PHASEOUT_PUBLISHED_YEAR => FigureUnit::TaxYear,
            Kind::Amount => FigureUnit::Money,
            Kind::Rate => FigureUnit::Rate,
            Kind::Brackets => FigureUnit::RateSchedule,
        }
    }
}

/// The label of the federal figure `name`, else of the state figure: its English, which is its
/// translation key (rule 16), in us.md's words (#224).
pub fn label(name: &str) -> Option<&'static str> {
    Some(match name {
        // us.md §3.2–§3.7.
        BRACKETS_JOINT => "Tax brackets, joint",
        BRACKETS_SINGLE => "Tax brackets, single",
        STANDARD_DEDUCTION_JOINT => "Standard deduction, joint",
        STANDARD_DEDUCTION_SINGLE => "Standard deduction, single",
        AGE_ADDITION_MARRIED => "Additional standard deduction for age, married",
        AGE_ADDITION_UNMARRIED => "Additional standard deduction for age, unmarried",
        GAINS_ZERO_TOP_JOINT => "Top of the 0% capital gains rate, joint",
        GAINS_ZERO_TOP_SINGLE => "Top of the 0% capital gains rate, single",
        GAINS_FIFTEEN_TOP_JOINT => "Top of the 15% capital gains rate, joint",
        GAINS_FIFTEEN_TOP_SINGLE => "Top of the 15% capital gains rate, single",
        SENIOR_DEDUCTION => "Deduction for seniors",
        SENIOR_PHASEOUT_RATE => "Deduction for seniors, phase-out rate",
        SENIOR_PHASEOUT_SINGLE => "Deduction for seniors, phase-out start, single",
        SENIOR_PHASEOUT_JOINT => "Deduction for seniors, phase-out start, joint",
        NIIT_RATE => "Net investment income tax rate",
        NIIT_THRESHOLD_JOINT => "Net investment income tax threshold, joint",
        NIIT_THRESHOLD_SINGLE => "Net investment income tax threshold, single",
        // us.md §11.4, §12.7, §13.1, §13.2.
        HOME_EXCLUSION_SINGLE => "Home sale gain exclusion, single",
        HOME_EXCLUSION_JOINT => "Home sale gain exclusion, joint",
        CAPITAL_LOSS_LIMIT => "Capital loss allowed against other income",
        SS_BASE_SINGLE => "Social Security base amount, single",
        SS_ADJUSTED_BASE_SINGLE => "Social Security adjusted base amount, single",
        SS_BASE_JOINT => "Social Security base amount, joint",
        SS_ADJUSTED_BASE_JOINT => "Social Security adjusted base amount, joint",
        IRA_PHASEOUT_FLOOR => "Smallest IRA limit after a phase-out",
        // us.md §11.1, §11.2.
        "elective_deferral_limit" => "Elective deferral limit",
        "deferral_limit_457b" => "Governmental 457(b) deferral limit",
        "catch_up_50" => "Catch-up, age 50 or over",
        "catch_up_60_63" => "Catch-up, reaching 60 to 63 in the year",
        "roth_catch_up_wage_threshold" => "Roth catch-up wage threshold",
        "compensation_limit" => "Compensation a plan may count",
        "annual_additions_limit" => "Annual additions limit",
        // us.md §11.4.
        "ira_limit" => "IRA contribution limit",
        "ira_catch_up" => "IRA catch-up, age 50 or over",
        "ira_deduction_phaseout_single_from" => "IRA deduction phase-out start, single",
        "ira_deduction_phaseout_single_to" => "IRA deduction phase-out end, single",
        "ira_deduction_phaseout_joint_from" => "IRA deduction phase-out start, joint",
        "ira_deduction_phaseout_joint_to" => "IRA deduction phase-out end, joint",
        "ira_deduction_phaseout_spouse_from" => "IRA deduction phase-out start, spouse in a plan",
        "ira_deduction_phaseout_spouse_to" => "IRA deduction phase-out end, spouse in a plan",
        "roth_ira_phaseout_single_from" => "Roth IRA phase-out start, single",
        "roth_ira_phaseout_single_to" => "Roth IRA phase-out end, single",
        "roth_ira_phaseout_joint_from" => "Roth IRA phase-out start, joint",
        "roth_ira_phaseout_joint_to" => "Roth IRA phase-out end, joint",
        // us.md §11.5.
        "simple_deferral_limit" => "SIMPLE IRA deferral limit",
        "simple_deferral_limit_higher" => "SIMPLE IRA deferral limit, higher-limit plans",
        "simple_catch_up_50" => "SIMPLE IRA catch-up, age 50 or over",
        "simple_catch_up_60_63" => "SIMPLE IRA catch-up, reaching 60 to 63 in the year",
        "simple_catch_up_higher" => "SIMPLE IRA catch-up, higher-limit plans",
        // us.md §11.6.
        "hsa_self_only" => "HSA limit, self-only coverage",
        "hsa_family" => "HSA limit, family coverage",
        "hsa_catch_up_55" => "HSA catch-up, age 55 or over",
        "hdhp_min_deductible_self_only" => "High-deductible plan minimum deductible, self-only",
        "hdhp_min_deductible_family" => "High-deductible plan minimum deductible, family",
        "hdhp_out_of_pocket_self_only" => "High-deductible plan out-of-pocket maximum, self-only",
        "hdhp_out_of_pocket_family" => "High-deductible plan out-of-pocket maximum, family",
        _ => return state_figures::label(name),
    })
}

/// What kind of value a figure is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// An amount of money, zero or more.
    Amount,
    /// A rate, from 0 to 1.
    Rate,
    /// A rate schedule: rows of `{ "over": <amount>, "rate": <rate> }`, the first over 0, each
    /// higher than the last. The thresholds index; the rates never do.
    Brackets,
}

/// One figure the pack holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigureSpec {
    /// Its name in the figures and in a user's file; its `FigureId` is `us.<name>`.
    pub name: &'static str,
    /// What it is.
    pub kind: Kind,
    /// How it is carried into later years.
    pub indexing: Indexing,
}

pub(crate) const fn amount(name: &'static str, indexing: Indexing) -> FigureSpec {
    FigureSpec { name, kind: Kind::Amount, indexing }
}

pub(crate) const fn rate(name: &'static str) -> FigureSpec {
    FigureSpec { name, kind: Kind::Rate, indexing: Indexing::Fixed }
}

/// The joint rate schedule (us.md §3.2). Thresholds step by $50 (§3.3).
pub const BRACKETS_JOINT: &str = "brackets_joint";
/// The single rate schedule (us.md §3.2). Thresholds step by $25 (§3.3).
pub const BRACKETS_SINGLE: &str = "brackets_single";
/// The basic standard deduction, joint (us.md §3.4).
pub const STANDARD_DEDUCTION_JOINT: &str = "standard_deduction_joint";
/// The basic standard deduction, single (us.md §3.4).
pub const STANDARD_DEDUCTION_SINGLE: &str = "standard_deduction_single";
/// The additional amount for age, each, married (us.md §3.4).
pub const AGE_ADDITION_MARRIED: &str = "age_addition_married";
/// The additional amount for age, unmarried (us.md §3.4).
pub const AGE_ADDITION_UNMARRIED: &str = "age_addition_unmarried";
/// The maximum zero rate amount for gains, joint (us.md §3.5).
pub const GAINS_ZERO_TOP_JOINT: &str = "gains_zero_top_joint";
/// The maximum zero rate amount for gains, single (us.md §3.5).
pub const GAINS_ZERO_TOP_SINGLE: &str = "gains_zero_top_single";
/// The maximum 15% rate amount, joint (us.md §3.5).
pub const GAINS_FIFTEEN_TOP_JOINT: &str = "gains_fifteen_top_joint";
/// The maximum 15% rate amount, single (us.md §3.5).
pub const GAINS_FIFTEEN_TOP_SINGLE: &str = "gains_fifteen_top_single";
/// The deduction for seniors, per qualified person (us.md §3.6).
pub const SENIOR_DEDUCTION: &str = "senior_deduction";
/// The rate at which it phases out (us.md §3.6).
pub const SENIOR_PHASEOUT_RATE: &str = "senior_phaseout_rate";
/// Where its phase-out starts, single (us.md §3.6).
pub const SENIOR_PHASEOUT_SINGLE: &str = "senior_phaseout_single";
/// Where its phase-out starts, joint (us.md §3.6).
pub const SENIOR_PHASEOUT_JOINT: &str = "senior_phaseout_joint";
/// The net investment income tax rate (us.md §3.7).
pub const NIIT_RATE: &str = "niit_rate";
/// The NIIT threshold, joint (us.md §3.7).
pub const NIIT_THRESHOLD_JOINT: &str = "niit_threshold_joint";
/// The NIIT threshold, single (us.md §3.7).
pub const NIIT_THRESHOLD_SINGLE: &str = "niit_threshold_single";

/// The most gain on selling a main home that is left out of income, for one person (us.md §13.2
/// [S48 §121(b)(1)]).
pub const HOME_EXCLUSION_SINGLE: &str = "home_exclusion_single";
/// The most on a joint return, or for a surviving spouse who sells within 2 years of the death
/// (us.md §13.2 [S48 §121(b)(2), (b)(4)]).
pub const HOME_EXCLUSION_JOINT: &str = "home_exclusion_joint";
/// The most of a net capital loss allowed against other income in a year (us.md §3.8 step 4, §13.1
/// [S49 §1211(b)]).
pub const CAPITAL_LOSS_LIMIT: &str = "capital_loss_limit";
/// The Social Security base amount, single (us.md §12.7 [S47 §86(c)(1)(A)]).
pub const SS_BASE_SINGLE: &str = "ss_base_single";
/// The Social Security adjusted base amount, single (us.md §12.7 [S47 §86(c)(2)(A)]).
pub const SS_ADJUSTED_BASE_SINGLE: &str = "ss_adjusted_base_single";
/// The Social Security base amount, joint (us.md §12.7 [S47 §86(c)(1)(B)]).
pub const SS_BASE_JOINT: &str = "ss_base_joint";
/// The Social Security adjusted base amount, joint (us.md §12.7 [S47 §86(c)(2)(B)]).
pub const SS_ADJUSTED_BASE_JOINT: &str = "ss_adjusted_base_joint";
/// The least an IRA phase-out leaves unless it reaches zero (us.md §11.4 [S42 §219(g)(2)(B)]).
pub const IRA_PHASEOUT_FLOOR: &str = "ira_phaseout_floor";

/// Every figure, with how it carries into later years. Each row cites the us.md section that sets
/// its step; where a step was not read, it is unrounded until the Verifier confirms it (§9 Q20).
pub const FIGURES: &[FigureSpec] = &[
    // §3.2–§3.3: brackets step by $50, single by $25 [S5 §1(f)(7), (j)(3)(B)(ii)].
    FigureSpec { name: BRACKETS_JOINT, kind: Kind::Brackets, indexing: Indexing::Step(50.0) },
    FigureSpec { name: BRACKETS_SINGLE, kind: Kind::Brackets, indexing: Indexing::Step(25.0) },
    // §3.4: the standard deduction and the age addition step by $50 [S7 §63(c)(7); S5 §1(f)(7)(A)].
    // The joint amount is 200% of the single one [S7 §63(c)(2)(A)].
    amount(STANDARD_DEDUCTION_JOINT, Indexing::Scaled { of: STANDARD_DEDUCTION_SINGLE, by: 2.0 }),
    amount(STANDARD_DEDUCTION_SINGLE, Indexing::Step(50.0)),
    amount(AGE_ADDITION_MARRIED, Indexing::Step(50.0)),
    amount(AGE_ADDITION_UNMARRIED, Indexing::Step(50.0)),
    // §3.5: the gains limits step by $50 [S5 §1(j)(5)(C)].
    amount(GAINS_ZERO_TOP_JOINT, Indexing::Step(50.0)),
    // The single zero-rate limit is half the joint one [S5 §1(j)(5)(B)(i)(III)].
    amount(GAINS_ZERO_TOP_SINGLE, Indexing::Scaled { of: GAINS_ZERO_TOP_JOINT, by: 0.5 }),
    amount(GAINS_FIFTEEN_TOP_JOINT, Indexing::Step(50.0)),
    amount(GAINS_FIFTEEN_TOP_SINGLE, Indexing::Step(50.0)),
    // §3.6: fixed in the statute, not indexed [S8]; ends from 2029 by a scheduled change.
    amount(SENIOR_DEDUCTION, Indexing::Fixed),
    rate(SENIOR_PHASEOUT_RATE),
    amount(SENIOR_PHASEOUT_SINGLE, Indexing::Fixed),
    amount(SENIOR_PHASEOUT_JOINT, Indexing::Fixed),
    // §3.7: §1411 has no adjustment [S11].
    rate(NIIT_RATE),
    amount(NIIT_THRESHOLD_JOINT, Indexing::Fixed),
    amount(NIIT_THRESHOLD_SINGLE, Indexing::Fixed),
    // §12.7, §13.1, §13.2, §11.4: amounts the statute fixes, never indexed [S47 §86(c); S48 §121(b);
    // S49 §1211(b); S42 §219(g)(2)(B)].
    amount(HOME_EXCLUSION_SINGLE, Indexing::Fixed),
    amount(HOME_EXCLUSION_JOINT, Indexing::Fixed),
    amount(CAPITAL_LOSS_LIMIT, Indexing::Fixed),
    amount(SS_BASE_SINGLE, Indexing::Fixed),
    amount(SS_ADJUSTED_BASE_SINGLE, Indexing::Fixed),
    amount(SS_BASE_JOINT, Indexing::Fixed),
    amount(SS_ADJUSTED_BASE_JOINT, Indexing::Fixed),
    amount(IRA_PHASEOUT_FLOOR, Indexing::Fixed),
    // §11.1: plan limits. Their rounding steps were not read (§19, §9 Q20).
    amount("elective_deferral_limit", Indexing::Unrounded),
    amount("deferral_limit_457b", Indexing::Unrounded),
    amount("catch_up_50", Indexing::Unrounded),
    amount("catch_up_60_63", Indexing::Unrounded),
    // §11.1: the Roth catch-up wage threshold rounds down to $5,000 [S40 §414(v)(7)(E)].
    amount("roth_catch_up_wage_threshold", Indexing::Step(5_000.0)),
    amount("compensation_limit", Indexing::Unrounded),
    // §11.2.
    amount("annual_additions_limit", Indexing::Unrounded),
    // §11.4: IRAs.
    amount("ira_limit", Indexing::Unrounded),
    amount("ira_catch_up", Indexing::Unrounded),
    amount("ira_deduction_phaseout_single_from", Indexing::Unrounded),
    amount("ira_deduction_phaseout_single_to", Indexing::Unrounded),
    amount("ira_deduction_phaseout_joint_from", Indexing::Unrounded),
    amount("ira_deduction_phaseout_joint_to", Indexing::Unrounded),
    amount("ira_deduction_phaseout_spouse_from", Indexing::Unrounded),
    amount("ira_deduction_phaseout_spouse_to", Indexing::Unrounded),
    amount("roth_ira_phaseout_single_from", Indexing::Unrounded),
    amount("roth_ira_phaseout_single_to", Indexing::Unrounded),
    amount("roth_ira_phaseout_joint_from", Indexing::Unrounded),
    amount("roth_ira_phaseout_joint_to", Indexing::Unrounded),
    // §11.5: SIMPLE IRAs.
    amount("simple_deferral_limit", Indexing::Unrounded),
    amount("simple_deferral_limit_higher", Indexing::Unrounded),
    amount("simple_catch_up_50", Indexing::Unrounded),
    amount("simple_catch_up_60_63", Indexing::Unrounded),
    amount("simple_catch_up_higher", Indexing::Unrounded),
    // §11.6: HSAs. The $1,000 at 55 is fixed in the statute [S44 §223(b)(3)(B)].
    amount("hsa_self_only", Indexing::Unrounded),
    amount("hsa_family", Indexing::Unrounded),
    amount("hsa_catch_up_55", Indexing::Fixed),
    amount("hdhp_min_deductible_self_only", Indexing::Unrounded),
    amount("hdhp_min_deductible_family", Indexing::Unrounded),
    amount("hdhp_out_of_pocket_self_only", Indexing::Unrounded),
    amount("hdhp_out_of_pocket_family", Indexing::Unrounded),
];

/// The spec of the figure named `name`.
pub fn spec(name: &str) -> Option<&'static FigureSpec> {
    specs().find(|f| f.name == name)
}

/// Every figure the pack holds: [`FIGURES`] and the state figures of us.md §17
/// ([`crate::state_figures::STATE_FIGURES`]).
pub fn specs() -> impl Iterator<Item = &'static FigureSpec> {
    FIGURES.iter().chain(STATE_FIGURES.iter())
}

/// The 2026 figures. Every value is from us.md, with the section and source in the comment.
fn data_2026() -> Value {
    let rows = |rows: &[(f64, f64)]| -> Value {
        Value::Array(rows.iter().map(|(over, rate)| json!({ "over": over, "rate": rate })).collect())
    };
    let figures: Vec<(&str, Value)> = vec![
        // us.md §3.2 [S1 §4.01 Table 1]: married filing jointly.
        (
            BRACKETS_JOINT,
            rows(&[
                (0.0, 0.10),
                (24_800.0, 0.12),
                (100_800.0, 0.22),
                (211_400.0, 0.24),
                (403_550.0, 0.32),
                (512_450.0, 0.35),
                (768_700.0, 0.37),
            ]),
        ),
        // us.md §3.2 [S1 §4.01 Table 3]: single.
        (
            BRACKETS_SINGLE,
            rows(&[
                (0.0, 0.10),
                (12_400.0, 0.12),
                (50_400.0, 0.22),
                (105_700.0, 0.24),
                (201_775.0, 0.32),
                (256_225.0, 0.35),
                (640_600.0, 0.37),
            ]),
        ),
        // us.md §3.4 [S1 §4.14(1), (3)].
        (STANDARD_DEDUCTION_JOINT, json!(32_200.0)),
        (STANDARD_DEDUCTION_SINGLE, json!(16_100.0)),
        (AGE_ADDITION_MARRIED, json!(1_650.0)),
        (AGE_ADDITION_UNMARRIED, json!(2_050.0)),
        // us.md §3.5 [S1 §4.03].
        (GAINS_ZERO_TOP_JOINT, json!(98_900.0)),
        (GAINS_ZERO_TOP_SINGLE, json!(49_450.0)),
        (GAINS_FIFTEEN_TOP_JOINT, json!(613_700.0)),
        (GAINS_FIFTEEN_TOP_SINGLE, json!(545_500.0)),
        // us.md §3.6 [S8 §151(d)(5)(C)(i), (iii)(I)].
        (SENIOR_DEDUCTION, json!(6_000.0)),
        (SENIOR_PHASEOUT_RATE, json!(0.06)),
        (SENIOR_PHASEOUT_SINGLE, json!(75_000.0)),
        (SENIOR_PHASEOUT_JOINT, json!(150_000.0)),
        // us.md §3.7 [S11 §1411(a)(1), (b)].
        (NIIT_RATE, json!(0.038)),
        (NIIT_THRESHOLD_JOINT, json!(250_000.0)),
        (NIIT_THRESHOLD_SINGLE, json!(200_000.0)),
        // us.md §12.7 [S47 §86(c)], §13.2 [S48 §121(b)], §13.1 [S49 §1211(b)], §11.4 [S42 §219(g)(2)(B)].
        (HOME_EXCLUSION_SINGLE, json!(250_000.0)),
        (HOME_EXCLUSION_JOINT, json!(500_000.0)),
        (CAPITAL_LOSS_LIMIT, json!(3_000.0)),
        (SS_BASE_SINGLE, json!(25_000.0)),
        (SS_ADJUSTED_BASE_SINGLE, json!(34_000.0)),
        (SS_BASE_JOINT, json!(32_000.0)),
        (SS_ADJUSTED_BASE_JOINT, json!(44_000.0)),
        (IRA_PHASEOUT_FLOOR, json!(200.0)),
        // us.md §11.1 [S34].
        ("elective_deferral_limit", json!(24_500.0)),
        ("deferral_limit_457b", json!(24_500.0)),
        ("catch_up_50", json!(8_000.0)),
        ("catch_up_60_63", json!(11_250.0)),
        ("roth_catch_up_wage_threshold", json!(150_000.0)),
        ("compensation_limit", json!(360_000.0)),
        // us.md §11.2 [S34].
        ("annual_additions_limit", json!(72_000.0)),
        // us.md §11.4 [S34].
        ("ira_limit", json!(7_500.0)),
        ("ira_catch_up", json!(1_100.0)),
        ("ira_deduction_phaseout_single_from", json!(81_000.0)),
        ("ira_deduction_phaseout_single_to", json!(91_000.0)),
        ("ira_deduction_phaseout_joint_from", json!(129_000.0)),
        ("ira_deduction_phaseout_joint_to", json!(149_000.0)),
        ("ira_deduction_phaseout_spouse_from", json!(242_000.0)),
        ("ira_deduction_phaseout_spouse_to", json!(252_000.0)),
        ("roth_ira_phaseout_single_from", json!(153_000.0)),
        ("roth_ira_phaseout_single_to", json!(168_000.0)),
        ("roth_ira_phaseout_joint_from", json!(242_000.0)),
        ("roth_ira_phaseout_joint_to", json!(252_000.0)),
        // us.md §11.5 [S34].
        ("simple_deferral_limit", json!(17_000.0)),
        ("simple_deferral_limit_higher", json!(18_100.0)),
        ("simple_catch_up_50", json!(4_000.0)),
        ("simple_catch_up_60_63", json!(5_250.0)),
        ("simple_catch_up_higher", json!(3_850.0)),
        // us.md §11.6 [S36 §2.01; S44 §223(b)(3)].
        ("hsa_self_only", json!(4_400.0)),
        ("hsa_family", json!(8_750.0)),
        ("hsa_catch_up_55", json!(1_000.0)),
        ("hdhp_min_deductible_self_only", json!(1_700.0)),
        ("hdhp_min_deductible_family", json!(3_400.0)),
        ("hdhp_out_of_pocket_self_only", json!(8_500.0)),
        ("hdhp_out_of_pocket_family", json!(17_000.0)),
    ];
    Value::Object(
        figures.into_iter().chain(state_figures::data_2026()).map(|(name, value)| (name.to_owned(), value)).collect(),
    )
}

fn sources_2026() -> Vec<Citation> {
    let mut sources = vec![
        sources::s1("§4.01 Tables 1 and 3, §4.03, §4.14"),
        sources::s5("§1(f)(7), (j)(3)(B), (j)(5)(C)"),
        sources::s7("§63(c)(7)"),
        sources::s8("§151(d)(5)(C)"),
        sources::s11("§1411(a)(1), (b)"),
        sources::s34("2026 limits"),
        sources::s36("§2.01"),
        sources::s40("§414(v)(7)(E)"),
        sources::s42("§219(g)(2)(B)"),
        sources::s44("§223(b)(3)"),
        sources::s47("§86(c)"),
        sources::s48("§121(b)"),
        sources::s49("§1211(b)"),
    ];
    sources.extend(state_figures::sources_2026());
    sources
}

/// The scheduled changes in law (us.md §19 and part 1's list): the deduction for seniors ends from
/// 2029 [S8 §151(d)(5)(C)(i)] (§3.6, §9 Q2). State changes (§19's #73 table) come with the state
/// figures.
fn scheduled_changes() -> Vec<ScheduledChange> {
    let mut changes = vec![ScheduledChange {
        from_tax_year: 2029,
        figure: format!("{PACK_ID}.{SENIOR_DEDUCTION}"),
        value: FigureValue::Amount(0.0),
        source: sources::s8("§151(d)(5)(C)(i): taxable years beginning before 1 January 2029"),
    }];
    changes.extend(state_figures::scheduled_changes());
    changes.sort_by_key(|c| c.from_tax_year);
    changes
}

/// One figure's value.
#[derive(Clone, Debug, PartialEq)]
pub enum FigureVal {
    /// An amount or a rate.
    Scalar(f64),
    /// A rate schedule: (over, rate) rows.
    Brackets(Vec<(f64, f64)>),
}

/// One tax year's figures, checked: every figure in [`FIGURES`], each in range.
#[derive(Clone, Debug, PartialEq)]
pub struct YearFigures {
    values: BTreeMap<&'static str, FigureVal>,
    derived: Vec<Derived>,
}

/// A figure the run derived because the source has published none for the year (us.md §17.4, §9
/// Q29): `us.figure_derived` says so, since the figures show the published value and the run uses
/// another.
#[derive(Clone, Debug, PartialEq)]
pub struct Derived {
    /// The figure, by name.
    pub figure: &'static str,
    /// The state it belongs to, by region code.
    pub region: &'static str,
    /// The value the source published.
    pub published: f64,
    /// The year it published it for.
    pub published_year: i32,
    /// Whether later years are held, so nothing was indexed.
    pub held: bool,
}

impl YearFigures {
    /// An amount or a rate, by name; 0 for a name the pack doesn't hold or a schedule.
    pub fn get(&self, name: &str) -> f64 {
        match self.values.get(name) {
            Some(FigureVal::Scalar(v)) => *v,
            _ => 0.0,
        }
    }

    /// A rate schedule, by name; empty for a name the pack doesn't hold or a scalar.
    pub fn brackets(&self, name: &str) -> &[(f64, f64)] {
        match self.values.get(name) {
            Some(FigureVal::Brackets(rows)) => rows,
            _ => &[],
        }
    }

    /// Reads one year's figures, found at `path`.
    ///
    /// # Errors
    /// A figure missing, unknown or out of range, each with its path.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let Some(map) = data.0.as_object() else {
            return Err(vec![issue("not_an_object", path, "Expected a set of named figures".to_owned())]);
        };
        for key in map.keys().filter(|k| spec(k).is_none()) {
            issues.push(issue("unknown_figure", &child(path, key), format!("Unknown figure `{key}`")));
        }
        let mut values = BTreeMap::new();
        for spec in specs() {
            let at = child(path, spec.name);
            match map.get(spec.name) {
                None => issues.push(issue("missing_figure", &at, format!("Missing figure `{}`", spec.name))),
                Some(value) => {
                    if let Some(v) = read_figure(spec, value, &at, &mut issues) {
                        values.insert(spec.name, v);
                    }
                }
            }
        }
        if issues.is_empty() { Ok(Self { values, derived: Vec::new() }) } else { Err(issues) }
    }

    /// These figures carried `factor` of price rises on (§6.4): each indexed figure raised and
    /// rounded down to its step, each fixed figure and every rate held, and each scaled figure
    /// set from the figure it follows once that is indexed.
    pub fn indexed(&self, factor: f64) -> Self {
        let index = |v: f64, indexing: Indexing| match indexing {
            Indexing::Step(step) => index_to(v, step, factor),
            Indexing::Unrounded => index_to(v, 0.0, factor),
            Indexing::Fixed | Indexing::Scaled { .. } => v,
        };
        let mut values: BTreeMap<&'static str, FigureVal> = specs()
            .filter_map(|spec| {
                let value = match self.values.get(spec.name)? {
                    FigureVal::Scalar(v) if spec.kind == Kind::Amount => FigureVal::Scalar(index(*v, spec.indexing)),
                    FigureVal::Scalar(v) => FigureVal::Scalar(*v),
                    FigureVal::Brackets(rows) => FigureVal::Brackets(
                        rows.iter().map(|(over, rate)| (index(*over, spec.indexing), *rate)).collect(),
                    ),
                };
                Some((spec.name, value))
            })
            .collect();
        for spec in specs() {
            if let Indexing::Scaled { of, by } = spec.indexing
                && let Some(FigureVal::Scalar(source)) = values.get(of).cloned()
            {
                values.insert(spec.name, FigureVal::Scalar(source * by));
            }
        }
        Self { values, derived: self.derived.clone() }
    }

    /// The figures the run derived rather than read (us.md §17.4).
    pub fn derived(&self) -> &[Derived] {
        &self.derived
    }

    /// Fills in a figure the source has published for an earlier year only (us.md §17.4, §9 Q29):
    /// California's exemption credit phase-out starts. A year's start of 0 says none is published for
    /// it, so it takes the published start (`ca_credit_phaseout_published_*`, of
    /// `ca_credit_phaseout_published_year`) indexed by the pack's rule to this year, or held as it is
    /// under `LaterYears::Held`. A start the user entered for the year, or the source later
    /// publishes, is not 0 and is used as it stands.
    fn derive_unpublished(&mut self, tax_year: i32, later_years: LaterYears, prices: &PriceCurve) {
        let published_year = self.get(state_figures::CA_PHASEOUT_PUBLISHED_YEAR);
        let factor = match later_years {
            LaterYears::Indexed if published_year.is_finite() && published_year >= 1.0 => {
                prices.over_fiscal_years(published_year.round() as i32, tax_year)
            }
            _ => 1.0,
        };
        for (start, published) in [
            (state_figures::CA_PHASEOUT_SINGLE, state_figures::CA_PHASEOUT_PUBLISHED_SINGLE),
            (state_figures::CA_PHASEOUT_JOINT, state_figures::CA_PHASEOUT_PUBLISHED_JOINT),
        ] {
            if let Some(spec) = spec(start)
                && self.get(start) == 0.0
            {
                let value = self.get(published);
                self.values.insert(spec.name, FigureVal::Scalar(index_to(value, 0.0, factor)));
                self.derived.push(Derived {
                    figure: spec.name,
                    region: "ca",
                    published: value,
                    published_year: published_year.round() as i32,
                    held: matches!(later_years, LaterYears::Held),
                });
            }
        }
    }

    /// These figures with a scheduled change applied, if it names a scalar figure the pack holds.
    fn with_change(mut self, change: &ScheduledChange) -> Self {
        let name = change.figure.strip_prefix(&format!("{PACK_ID}.")).unwrap_or(&change.figure);
        let value = match change.value {
            FigureValue::Amount(v) | FigureValue::Rate(v) => v,
            FigureValue::Age { .. } | FigureValue::Date(_) => return self,
        };
        if let Some(spec) = spec(name)
            && spec.kind != Kind::Brackets
        {
            self.values.insert(spec.name, FigureVal::Scalar(value));
        }
        self
    }

    /// The figures for `tax_year` from `figs`: a known year's own; for a later year, the last
    /// known year's indexed by `prices` (or held, if the timeline says so) with every scheduled
    /// change since applied; for an earlier year, the first known year's (§6.4).
    ///
    /// # Errors
    /// No known year, or a known year whose figures don't read.
    pub fn for_year(figs: &FiguresTimeline, tax_year: i32, prices: &PriceCurve) -> Result<Self, Vec<Issue>> {
        let parse = |year: i32, f: &Figures| {
            let mut parsed = Self::parse(&f.data, &format!("figures.{year}"))?;
            parsed.derive_unpublished(year, figs.later_years, prices);
            Ok(parsed)
        };
        if let Some(f) = figs.known.get(&tax_year) {
            return parse(tax_year, f);
        }
        let Some((last, f)) = figs.known.range(..tax_year).next_back() else {
            return match figs.known.iter().next() {
                Some((first, f)) => parse(*first, f),
                None => Err(vec![issue(
                    "no_figures",
                    "figures",
                    "The US pack needs figures for at least one tax year".to_owned(),
                )]),
            };
        };
        let known = parse(*last, f)?;
        let factor = match figs.later_years {
            LaterYears::Indexed => prices.over_fiscal_years(*last, tax_year),
            LaterYears::Held => 1.0,
        };
        let mut year = known.indexed(factor);
        for change in figs.scheduled.iter().filter(|c| c.from_tax_year > *last && c.from_tax_year <= tax_year) {
            year = year.with_change(change);
        }
        Ok(year)
    }
}

fn read_number(value: &Value, kind: Kind, at: &str, issues: &mut Vec<Issue>) -> Option<f64> {
    let Some(n) = value.as_f64().filter(|n| n.is_finite()) else {
        issues.push(issue("wrong_type", at, "Expected a number".to_owned()));
        return None;
    };
    let ok = match kind {
        Kind::Rate => (0.0..=1.0).contains(&n),
        Kind::Amount | Kind::Brackets => n >= 0.0,
    };
    if ok {
        Some(n)
    } else {
        let message = if kind == Kind::Rate { "A rate must be from 0 to 1" } else { "An amount must be zero or more" };
        issues.push(issue("out_of_range", at, message.to_owned()));
        None
    }
}

fn read_figure(spec: &FigureSpec, value: &Value, at: &str, issues: &mut Vec<Issue>) -> Option<FigureVal> {
    if spec.kind != Kind::Brackets {
        return read_number(value, spec.kind, at, issues).map(FigureVal::Scalar);
    }
    let Some(rows) = value.as_array().filter(|rows| !rows.is_empty()) else {
        issues.push(issue("wrong_type", at, "A rate schedule must be a list of rows".to_owned()));
        return None;
    };
    let before = issues.len();
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let at = format!("{at}[{i}]");
        let Some(map) = row.as_object() else {
            issues.push(issue("wrong_type", &at, "A row must have `over` and `rate`".to_owned()));
            continue;
        };
        for key in map.keys().filter(|k| *k != "over" && *k != "rate") {
            issues.push(issue("unknown_field", &child(&at, key), format!("Unknown field `{key}`")));
        }
        let over = map.get("over").and_then(|v| read_number(v, Kind::Amount, &child(&at, "over"), issues));
        let rate = map.get("rate").and_then(|v| read_number(v, Kind::Rate, &child(&at, "rate"), issues));
        match (over, rate) {
            (Some(over), Some(rate)) => out.push((over, rate)),
            (over, rate) => {
                if over.is_none() && !map.contains_key("over") {
                    issues.push(issue("missing_field", &child(&at, "over"), "Missing field `over`".to_owned()));
                }
                if rate.is_none() && !map.contains_key("rate") {
                    issues.push(issue("missing_field", &child(&at, "rate"), "Missing field `rate`".to_owned()));
                }
            }
        }
    }
    if issues.len() > before {
        return None;
    }
    let starts_at_zero = out.first().is_some_and(|(over, _)| *over == 0.0);
    let rising = out.windows(2).all(|w| matches!(w, [a, b] if b.0 > a.0));
    if !starts_at_zero || !rising {
        issues.push(issue(
            "bad_schedule",
            at,
            "A rate schedule's first row must be over 0, and each row over more than the one before".to_owned(),
        ));
        return None;
    }
    Some(FigureVal::Brackets(out))
}

/// The US pack's figures.
#[derive(Clone, Debug)]
pub struct UsFigures {
    years: [i32; 1],
    scheduled: Vec<ScheduledChange>,
}

impl Default for UsFigures {
    fn default() -> Self {
        Self::new()
    }
}

impl UsFigures {
    /// The pack's figures.
    pub fn new() -> Self {
        Self { years: BUILT_IN_YEARS, scheduled: scheduled_changes() }
    }
}

/// One year's changes in a user's file: each figure changed, with its value and the built-in
/// revision it was changed against (#118).
type Changes = Vec<(&'static FigureSpec, FigureVal, u32)>;

/// The built-in revision each figure of a year was changed against (§8.2, #118): `revisions` names
/// every figure the year changes, and no other.
fn read_revisions(map: &Map<String, Value>, path: &str, issues: &mut Vec<Issue>) -> BTreeMap<String, u32> {
    let at = child(path, "revisions");
    let mut out = BTreeMap::new();
    let entries = match map.get("revisions") {
        None => {
            issues.push(issue("missing_field", &at, "Missing field `revisions`".to_owned()));
            return out;
        }
        Some(Value::Object(entries)) => entries,
        Some(_) => {
            issues.push(issue("wrong_type", &at, "`revisions` must be a set of named figures".to_owned()));
            return out;
        }
    };
    for (id, revision) in entries {
        let here = child(&at, id);
        if id == "revisions" || !map.contains_key(id) {
            let message = format!("`revisions` names `{id}`, which this year does not change");
            issues.push(issue("unknown_field", &here, message));
        } else if let Some(r) = revision.as_u64().and_then(|r| u32::try_from(r).ok()) {
            out.insert(id.clone(), r);
        } else {
            issues.push(issue("wrong_type", &here, format!("The revision of `{id}` must be a whole number")));
        }
    }
    for id in map.keys().filter(|k| k.as_str() != "revisions" && !entries.contains_key(k.as_str())) {
        issues.push(issue("missing_field", &child(&at, id), format!("Missing the revision of `{id}`")));
    }
    out
}

/// Reads one year's changes from a user's file, found at `path`.
fn read_changes(data: &PackData, path: &str) -> Result<Changes, Vec<Issue>> {
    let mut issues = Vec::new();
    let Some(map) = data.0.as_object() else {
        return Err(vec![issue("not_an_object", path, "Expected a set of named figures".to_owned())]);
    };
    let revisions = read_revisions(map, path, &mut issues);
    let mut changes = Vec::new();
    for (key, value) in map.iter().filter(|(k, _)| k.as_str() != "revisions") {
        let at = child(path, key);
        match spec(key) {
            None => issues.push(issue("unknown_figure", &at, format!("Unknown figure `{key}`"))),
            Some(spec) => {
                // A missing or malformed revision is already an issue.
                if let Some(v) = read_figure(spec, value, &at, &mut issues)
                    && let Some(r) = revisions.get(key)
                {
                    changes.push((spec, v, *r));
                }
            }
        }
    }
    if issues.is_empty() { Ok(changes) } else { Err(issues) }
}

/// A figure's value as it is written in the figures.
fn written(value: &FigureVal) -> Value {
    match value {
        FigureVal::Scalar(v) => json!(v),
        FigureVal::Brackets(rows) => {
            Value::Array(rows.iter().map(|(over, rate)| json!({ "over": over, "rate": rate })).collect())
        }
    }
}

impl FiguresSource for UsFigures {
    fn built_in_years(&self) -> &[i32] {
        &self.years
    }

    fn built_in(&self, tax_year: i32) -> Option<Figures> {
        (tax_year == 2026).then(|| Figures {
            pack: PACK_ID,
            tax_year,
            revision: REVISION_2026,
            sources: sources_2026(),
            data: PackData(data_2026()),
        })
    }

    fn scheduled(&self) -> &[ScheduledChange] {
        &self.scheduled
    }

    /// Reads `{"years": {"2026": {"revisions": {"standard_deduction_single": 4},
    /// "standard_deduction_single": 16500}}}`: each year names the figures changed, by the names in
    /// [`FIGURES`], and in `revisions` the built-in revision each was changed from (docs/07 §8.2,
    /// #118).
    fn parse_overrides(&self, text: &str) -> Result<FigureOverrides, Vec<Issue>> {
        let root: Value = serde_json::from_str(text)
            .map_err(|e| vec![issue("figures_syntax", "", format!("The figures file is not valid JSON: {e}"))])?;
        let mut issues = Vec::new();
        let mut years = BTreeMap::new();
        let Some(top) = root.as_object() else {
            return Err(vec![issue("not_an_object", "", "Expected a set of named fields".to_owned())]);
        };
        for key in top.keys().filter(|k| k.as_str() != "years") {
            issues.push(issue("unknown_field", key, format!("Unknown field `{key}`")));
        }
        match top.get("years") {
            None => issues.push(issue("missing_field", "years", "Missing field `years`".to_owned())),
            Some(Value::Object(by_year)) => {
                for (key, value) in by_year {
                    let path = format!("years.{key}");
                    let data = PackData(value.clone());
                    match (key.parse::<i32>(), read_changes(&data, &path)) {
                        (Ok(year), Ok(_)) => {
                            years.insert(year, data);
                        }
                        (Err(_), parsed) => {
                            issues.push(issue("bad_year", &path, format!("`{key}` is not a tax year")));
                            issues.extend(parsed.err().into_iter().flatten());
                        }
                        (Ok(_), Err(found)) => issues.extend(found),
                    }
                }
            }
            Some(_) => issues.push(issue("wrong_type", "years", "`years` must be a set of named years".to_owned())),
        }
        if issues.is_empty() { Ok(FigureOverrides { years }) } else { Err(issues) }
    }

    /// The built-in year with the user's figures in place of its own. A figure the user set to its
    /// built-in value keeps the built-in JSON, so `edited` stays false for it. A figure changed
    /// against another revision keeps the user's value with a `us.figures_revised` warning for that
    /// figure that carries both values (docs/07 §8.2, #118).
    fn apply_overrides(&self, built: &Figures, changes: &PackData) -> Result<(Figures, Vec<Warning>), Vec<Issue>> {
        let path = format!("years.{}", built.tax_year);
        let own = YearFigures::parse(&built.data, "figures");
        let change = read_changes(changes, &path);
        let (own, changes) = match (own, change) {
            (Ok(own), Ok(change)) => (own, change),
            (own, change) => {
                return Err(own.err().into_iter().flatten().chain(change.err().into_iter().flatten()).collect());
            }
        };
        let mut data = built.data.0.as_object().cloned().unwrap_or_else(Map::new);
        let mut warnings = Vec::new();
        for (spec, value, revision) in changes {
            if own.values.get(spec.name) == Some(&value) {
                continue;
            }
            let yours = written(&value);
            if revision != built.revision {
                warnings.push(Warning {
                    code: "us.figures_revised",
                    period: None,
                    person: None,
                    account: None,
                    data: json!({
                        "tax_year": built.tax_year,
                        "figure": spec.name,
                        "built_in": own.values.get(spec.name).map(written),
                        "yours": yours,
                        "changed_from_revision": revision,
                        "revision": built.revision,
                    }),
                });
            }
            data.insert(spec.name.to_owned(), yours);
        }
        Ok((Figures { data: PackData(Value::Object(data)), ..built.clone() }, warnings))
    }

    /// The pack indexes later years from the last known one (us.md §3.3, §19; docs/07 §6.4).
    fn later_years(&self) -> LaterYears {
        LaterYears::Indexed
    }

    /// From [`FIGURES`] and the state figures: each figure's spec, as [`FigureSpec::info`] reads it
    /// (#117, #224). A scheduled change names its figure with the pack's prefix (`us.ny_rate_1`), a
    /// year's data without it: either form is the same figure (#612).
    fn figure_info(&self, id: &str) -> Option<FigureInfo> {
        let name = id.strip_prefix(&format!("{PACK_ID}.")).unwrap_or(id);
        spec(name).map(FigureSpec::info)
    }

    /// us.md §20's cited defaults ([`crate::defaults`]).
    fn default_assumptions(&self, figures_year: i32) -> DefaultAssumptions {
        crate::defaults::default_assumptions(figures_year)
    }

    /// us.md §21's life expectancy default ([`crate::defaults`]).
    fn life_expectancy(&self, figures_year: i32, birth_year: i32) -> Option<LifeExpectancyDefault> {
        crate::defaults::life_expectancy(figures_year, birth_year)
    }
}
