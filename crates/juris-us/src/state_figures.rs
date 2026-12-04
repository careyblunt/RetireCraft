//! The state income tax figures of the US pack (us.md §17; docs/07 §6.4, R4): the names, how each
//! carries into later years, the built-in 2026 values with their sources, and the scheduled changes
//! in New York's tables, Georgia's exclusion and Virginia's standard deduction (§17.5, §17.10,
//! §17.14, §19). The user-entered rate is a scenario decision, not a figure (§17.9).
//!
//! A state's figures are named with its postal code (`ca_`, `ny_`, `pa_`, …). New York's schedule is
//! held as one rate for each of its nine bands and the threshold each band starts at, because the
//! rates change in 2027 and 2033 and a scheduled change can set a rate or an amount but not a whole
//! schedule (§17.5, §19).

use std::sync::LazyLock;

use retirecraft_core::{Citation, FigureValue, ScheduledChange};
use serde_json::{Value, json};

use crate::figures::{FigureSpec, Indexing, Kind, PACK_ID, amount, rate};
use crate::sources;

/// California's rate schedule, single (us.md §17.4 [S65] Schedule X).
pub const CA_BRACKETS_SINGLE: &str = "ca_brackets_single";
/// California's rate schedule, joint (us.md §17.4 [S65] Schedule Y).
pub const CA_BRACKETS_JOINT: &str = "ca_brackets_joint";
/// California's standard deduction, single (us.md §17.4 [S66]).
pub const CA_STANDARD_SINGLE: &str = "ca_standard_deduction_single";
/// California's standard deduction, joint (us.md §17.4 [S66]).
pub const CA_STANDARD_JOINT: &str = "ca_standard_deduction_joint";
/// The Behavioral Health Services Tax rate (us.md §17.4 [S67 line 62]).
pub const CA_BHST_RATE: &str = "ca_bhst_rate";
/// Where the Behavioral Health Services Tax starts (us.md §17.4 [S67 line 62]).
pub const CA_BHST_THRESHOLD: &str = "ca_bhst_threshold";
/// The personal exemption credit on a single return (us.md §17.4 [S66]).
pub const CA_CREDIT_PERSONAL_SINGLE: &str = "ca_exemption_credit_single";
/// The personal exemption credits on a joint return (us.md §17.4 [S66]).
pub const CA_CREDIT_PERSONAL_JOINT: &str = "ca_exemption_credit_joint";
/// The senior exemption credit, for each person 65 or over (us.md §17.4, inferred; §9 Q39).
pub const CA_CREDIT_SENIOR: &str = "ca_senior_credit";
/// Where the exemption credits start to phase out, single (us.md §17.4 [S67]); 0 for a year the FTB
/// has published none for, which the run derives from [`CA_PHASEOUT_PUBLISHED_SINGLE`].
pub const CA_PHASEOUT_SINGLE: &str = "ca_credit_phaseout_single";
/// Where the exemption credits start to phase out, joint (us.md §17.4 [S67]); 0 for a year the FTB
/// has published none for, which the run derives from [`CA_PHASEOUT_PUBLISHED_JOINT`].
pub const CA_PHASEOUT_JOINT: &str = "ca_credit_phaseout_joint";
/// The phase-out start the FTB last published, single (us.md §17.4 [S67], 2025). A year's start,
/// `ca_credit_phaseout_single`, is zero while the FTB has published none for it, and the run then
/// derives it from this one (§9 Q29).
pub const CA_PHASEOUT_PUBLISHED_SINGLE: &str = "ca_credit_phaseout_published_single";
/// The phase-out start the FTB last published, joint (us.md §17.4 [S67], 2025).
pub const CA_PHASEOUT_PUBLISHED_JOINT: &str = "ca_credit_phaseout_published_joint";
/// The tax year of the published phase-out starts (us.md §17.4 [S67]).
pub const CA_PHASEOUT_PUBLISHED_YEAR: &str = "ca_credit_phaseout_published_year";
/// What each credit loses for each step of AGI over the start (us.md §17.4 [S67]); a statutory amount.
pub const CA_PHASEOUT_REDUCTION: &str = "ca_credit_phaseout_reduction";
/// The step of AGI that costs each credit the reduction (us.md §17.4 [S67]); a statutory amount.
pub const CA_PHASEOUT_STEP: &str = "ca_credit_phaseout_step";

/// New York's standard deduction, single (us.md §17.5 [S70]).
pub const NY_STANDARD_SINGLE: &str = "ny_standard_deduction_single";
/// New York's standard deduction, joint (us.md §17.5 [S70]).
pub const NY_STANDARD_JOINT: &str = "ny_standard_deduction_joint";
/// The most of a person's pension and annuity income New York leaves out (us.md §17.5 [S69]).
pub const NY_PENSION_EXCLUSION: &str = "ny_pension_exclusion";
/// The NY AGI above which the supplemental tax starts (us.md §17.5 [S68 (d-5)]).
pub const NY_SUPPLEMENTAL_TRIGGER: &str = "ny_supplemental_trigger";
/// The width of the supplemental tax's phase-in (us.md §17.5 [S68 (d-5)]).
pub const NY_SUPPLEMENTAL_PHASE_IN: &str = "ny_supplemental_phase_in";
/// The NY AGI above which all taxable income is taxed at the top rate (us.md §17.5 [S68 (d-5)]).
pub const NY_FLAT_TOP_AGI: &str = "ny_flat_top_agi";
/// That top rate; zero from 2033, when the rule ends (us.md §17.5 [S68 (d-7)]).
pub const NY_FLAT_TOP_RATE: &str = "ny_flat_top_rate";
/// Where the joint supplemental tax's fifth row measures NY AGI from (us.md §17.5 [S68 (d-5), (d-7)]).
pub const NY_JOINT_OFFSET_5: &str = "ny_joint_supplemental_offset_5";
/// Where the single supplemental tax's fourth row measures NY AGI from (us.md §17.5 [S68 (d-5), (d-7)]).
pub const NY_SINGLE_OFFSET_4: &str = "ny_single_supplemental_offset_4";

/// New York's rate for each of its nine bands, the same for every status (us.md §17.5 [S68 §601]).
pub const NY_RATES: [&str; 9] = [
    "ny_rate_1",
    "ny_rate_2",
    "ny_rate_3",
    "ny_rate_4",
    "ny_rate_5",
    "ny_rate_6",
    "ny_rate_7",
    "ny_rate_8",
    "ny_rate_9",
];
/// Where bands 2 to 9 start, single (us.md §17.5 [S68 §601(c)]).
pub const NY_SINGLE_OVER: [&str; 8] = [
    "ny_single_over_2",
    "ny_single_over_3",
    "ny_single_over_4",
    "ny_single_over_5",
    "ny_single_over_6",
    "ny_single_over_7",
    "ny_single_over_8",
    "ny_single_over_9",
];
/// Where bands 2 to 9 start, joint (us.md §17.5 [S68 §601(a)]).
pub const NY_JOINT_OVER: [&str; 8] = [
    "ny_joint_over_2",
    "ny_joint_over_3",
    "ny_joint_over_4",
    "ny_joint_over_5",
    "ny_joint_over_6",
    "ny_joint_over_7",
    "ny_joint_over_8",
    "ny_joint_over_9",
];
/// The joint supplemental tax's fifth row recapture base, which changes in 2033 (us.md §17.5).
pub const NY_JOINT_BASE_5: &str = "ny_joint_supplemental_base_5";
/// The joint supplemental tax's fourth row incremental benefit, which changes in 2033.
pub const NY_JOINT_BENEFIT_4: &str = "ny_joint_supplemental_benefit_4";
/// The joint supplemental tax's fifth row incremental benefit, which changes in 2033.
pub const NY_JOINT_BENEFIT_5: &str = "ny_joint_supplemental_benefit_5";
/// The single supplemental tax's fourth row recapture base, which changes in 2033.
pub const NY_SINGLE_BASE_4: &str = "ny_single_supplemental_base_4";
/// The single supplemental tax's third row incremental benefit, which changes in 2033.
pub const NY_SINGLE_BENEFIT_3: &str = "ny_single_supplemental_benefit_3";
/// The single supplemental tax's fourth row incremental benefit, which changes in 2033.
pub const NY_SINGLE_BENEFIT_4: &str = "ny_single_supplemental_benefit_4";
/// The supplemental tax's recapture base for each joint row (us.md §17.5 [S68 (d-5)(1)(A)]).
pub const NY_JOINT_BASE: [&str; 5] = [
    "ny_joint_supplemental_base_1",
    "ny_joint_supplemental_base_2",
    "ny_joint_supplemental_base_3",
    "ny_joint_supplemental_base_4",
    NY_JOINT_BASE_5,
];
/// The supplemental tax's incremental benefit for each joint row (us.md §17.5 [S68 (d-5)(1)(A)]).
pub const NY_JOINT_BENEFIT: [&str; 5] = [
    "ny_joint_supplemental_benefit_1",
    "ny_joint_supplemental_benefit_2",
    "ny_joint_supplemental_benefit_3",
    NY_JOINT_BENEFIT_4,
    NY_JOINT_BENEFIT_5,
];
/// The supplemental tax's recapture base for each single row (us.md §17.5 [S68 (d-5)(3)(A)]).
pub const NY_SINGLE_BASE: [&str; 4] = [
    "ny_single_supplemental_base_1",
    "ny_single_supplemental_base_2",
    "ny_single_supplemental_base_3",
    NY_SINGLE_BASE_4,
];
/// The supplemental tax's incremental benefit for each single row (us.md §17.5 [S68 (d-5)(3)(A)]).
pub const NY_SINGLE_BENEFIT: [&str; 4] =
    ["ny_single_supplemental_benefit_1", "ny_single_supplemental_benefit_2", NY_SINGLE_BENEFIT_3, NY_SINGLE_BENEFIT_4];

/// Washington's capital gains excise tax rate (us.md §17.3.1 [S80 RCW 82.87.040]).
pub const WA_RATE: &str = "wa_capital_gains_rate";
/// The further rate on the part of a person's gains above the threshold (us.md §17.3.1).
pub const WA_RATE_HIGH: &str = "wa_capital_gains_rate_high";
/// Where the further rate starts, for each person (us.md §17.3.1 [S80 RCW 82.87.040(1)(b)]).
pub const WA_HIGH_THRESHOLD: &str = "wa_capital_gains_high_threshold";
/// The standard deduction, one for spouses together (us.md §17.3.1 [S80 RCW 82.87.060; S81]).
pub const WA_DEDUCTION: &str = "wa_capital_gains_deduction";

/// Pennsylvania's flat rate (us.md §17.6 [S72 §302]).
pub const PA_RATE: &str = "pa_rate";

/// Illinois's flat rate (us.md §17.7 [S94; S76]).
pub const IL_RATE: &str = "il_rate";
/// Illinois's exemption for each person on the return (us.md §17.7 [S76; S95]).
pub const IL_EXEMPTION: &str = "il_exemption";
/// Illinois's further exemption for each person 65 or over (us.md §17.7 [S75 line 10; S95]).
pub const IL_EXEMPTION_AGE: &str = "il_exemption_age";
/// The federal AGI above which a single return has no Illinois exemption (us.md §17.7 [S75; S95]).
pub const IL_EXEMPTION_LIMIT_SINGLE: &str = "il_exemption_agi_limit_single";
/// The federal AGI above which a joint return has no Illinois exemption (us.md §17.7 [S75; S95]).
pub const IL_EXEMPTION_LIMIT_JOINT: &str = "il_exemption_agi_limit_joint";

/// Georgia's flat rate (us.md §17.10 [S101 §2-1]).
pub const GA_RATE: &str = "ga_rate";
/// Georgia's standard deduction, single (us.md §17.10 [S101 §2-3]).
pub const GA_STANDARD_SINGLE: &str = "ga_standard_deduction_single";
/// Georgia's standard deduction, joint (us.md §17.10 [S101 §2-3]).
pub const GA_STANDARD_JOINT: &str = "ga_standard_deduction_joint";
/// Georgia's retirement income exclusion for a person aged 62 to 64 (us.md §17.10 [S99 p. 24]).
pub const GA_EXCLUSION_62: &str = "ga_retirement_exclusion_62";
/// Georgia's retirement income exclusion for a person 65 or over (us.md §17.10 [S101 (xiii)–(xiv)]);
/// $70,000 from 2027 by law.
pub const GA_EXCLUSION_65: &str = "ga_retirement_exclusion_65";
/// The most earned income that counts toward a person's exclusion (us.md §17.10 [S105 (E)(i)]).
pub const GA_EARNED_CAP: &str = "ga_retirement_exclusion_earned_cap";

/// North Carolina's flat rate (us.md §17.11 [S114; S117]).
pub const NC_RATE: &str = "nc_rate";
/// North Carolina's standard deduction, single (us.md §17.11 [S113 p. 14]).
pub const NC_STANDARD_SINGLE: &str = "nc_standard_deduction_single";
/// North Carolina's standard deduction, joint (us.md §17.11 [S113 p. 14]).
pub const NC_STANDARD_JOINT: &str = "nc_standard_deduction_joint";

/// New Jersey's rate schedule, single (us.md §17.13 [S123; S121 p. 63]).
pub const NJ_BRACKETS_SINGLE: &str = "nj_brackets_single";
/// New Jersey's rate schedule, joint (us.md §17.13 [S123; S121 p. 63]).
pub const NJ_BRACKETS_JOINT: &str = "nj_brackets_joint";
/// What each single band subtracts after multiplying, as the Division prints it (us.md §17.13
/// [S121 p. 63]).
pub const NJ_SINGLE_SUBTRACT: [&str; 7] = [
    "nj_single_subtract_1",
    "nj_single_subtract_2",
    "nj_single_subtract_3",
    "nj_single_subtract_4",
    "nj_single_subtract_5",
    "nj_single_subtract_6",
    "nj_single_subtract_7",
];
/// What each joint band subtracts, as printed: the fourth is $1,154.50, not the bands' $1,155.00
/// (us.md §17.13, decided §9 Q48).
pub const NJ_JOINT_SUBTRACT: [&str; 8] = [
    "nj_joint_subtract_1",
    "nj_joint_subtract_2",
    "nj_joint_subtract_3",
    "nj_joint_subtract_4",
    "nj_joint_subtract_5",
    "nj_joint_subtract_6",
    "nj_joint_subtract_7",
    "nj_joint_subtract_8",
];
/// The NJ gross income at or below which a single filer owes nothing (us.md §17.13 [S121 pp. 3, 20]).
pub const NJ_FILING_SINGLE: &str = "nj_filing_threshold_single";
/// The NJ gross income at or below which a joint return owes nothing (us.md §17.13 [S121 pp. 3, 20]).
pub const NJ_FILING_JOINT: &str = "nj_filing_threshold_joint";
/// The exemption for each filer (us.md §17.13 [S121 lines 6–7]).
pub const NJ_EXEMPTION: &str = "nj_exemption";
/// The further exemption for each filer 65 or over (us.md §17.13 [S121 lines 6–7]).
pub const NJ_EXEMPTION_AGE: &str = "nj_exemption_age";
/// The most of the pension exclusion, single, up to the first tier (us.md §17.13 [S121 p. 20]).
pub const NJ_EXCLUSION_SINGLE: &str = "nj_pension_exclusion_single";
/// The most of the pension exclusion, joint, up to the first tier (us.md §17.13 [S121 p. 20]).
pub const NJ_EXCLUSION_JOINT: &str = "nj_pension_exclusion_joint";
/// The total income up to which the whole exclusion applies (us.md §17.13 [S121 p. 20]).
pub const NJ_TIER_1: &str = "nj_exclusion_tier_1";
/// The total income up to which the second tier's share applies (us.md §17.13 [S121 p. 20]).
pub const NJ_TIER_2: &str = "nj_exclusion_tier_2";
/// The total income above which there is no exclusion (us.md §17.13 [S121 p. 20]).
pub const NJ_TIER_3: &str = "nj_exclusion_tier_3";
/// The second tier's share, joint (us.md §17.13 [S121 p. 20; S124 p. 21]).
pub const NJ_SHARE_2_JOINT: &str = "nj_exclusion_share_2_joint";
/// The second tier's share, single.
pub const NJ_SHARE_2_SINGLE: &str = "nj_exclusion_share_2_single";
/// The third tier's share, joint.
pub const NJ_SHARE_3_JOINT: &str = "nj_exclusion_share_3_joint";
/// The third tier's share, single.
pub const NJ_SHARE_3_SINGLE: &str = "nj_exclusion_share_3_single";
/// The most earned income with which the other retirement income exclusion applies (us.md §17.13
/// [S121 Worksheet D]).
pub const NJ_EARNED_LIMIT: &str = "nj_other_exclusion_earned_limit";

/// Virginia's rate schedule, one for every filing status (us.md §17.14 [S127; S137 §III]).
pub const VA_BRACKETS: &str = "va_brackets";
/// The Virginia figure below which a single filer owes nothing (us.md §17.14 [S128 (A)]).
pub const VA_FILING_SINGLE: &str = "va_filing_threshold_single";
/// The Virginia figure below which a joint return owes nothing (us.md §17.14 [S128 (A)]).
pub const VA_FILING_JOINT: &str = "va_filing_threshold_joint";
/// Virginia's standard deduction, single (us.md §17.14 [S132 (1)(b)(v)]).
pub const VA_STANDARD_SINGLE: &str = "va_standard_deduction_single";
/// Virginia's standard deduction, joint (us.md §17.14 [S132 (1)(b)(v)]).
pub const VA_STANDARD_JOINT: &str = "va_standard_deduction_joint";
/// The personal exemption, each person (us.md §17.14 [S132 (2)(a)]).
pub const VA_EXEMPTION: &str = "va_exemption";
/// The further exemption for each person 65 or over (us.md §17.14 [S132 (2)(b)]).
pub const VA_EXEMPTION_AGE: &str = "va_exemption_age";
/// The age deduction for each qualifying person (us.md §17.14 [S132 (5)]).
pub const VA_AGE_DEDUCTION: &str = "va_age_deduction";
/// Where the age deduction starts to fall, single (us.md §17.14 [S132 (5)]).
pub const VA_AGE_DEDUCTION_START_SINGLE: &str = "va_age_deduction_start_single";
/// Where the age deduction starts to fall, married (us.md §17.14 [S132 (5)]).
pub const VA_AGE_DEDUCTION_START_JOINT: &str = "va_age_deduction_start_joint";

/// Every state figure, with how it carries into later years (us.md §17). California's indexing
/// rounding was not read (§17.4), so its figures are unrounded; New York's tables are not indexed
/// (§17.5); Washington's deduction is indexed by a rule not read (§17.3.1, §9 Q28). Illinois's
/// exemption is indexed by a rule not read, so later years follow the pack's rule, unrounded (§17.7,
/// §9 Q29, Q31). No other figure of Pennsylvania, Illinois, Georgia, North Carolina, New Jersey or
/// Virginia is indexed: each is fixed in law or by the Department, and changes only by a scheduled
/// change (§17.6, §17.10, §17.11, §17.13, §17.14, §19).
pub static STATE_FIGURES: LazyLock<Vec<FigureSpec>> = LazyLock::new(|| {
    let mut specs = vec![
        FigureSpec { name: CA_BRACKETS_SINGLE, kind: Kind::Brackets, indexing: Indexing::Unrounded },
        FigureSpec { name: CA_BRACKETS_JOINT, kind: Kind::Brackets, indexing: Indexing::Unrounded },
        amount(CA_STANDARD_SINGLE, Indexing::Unrounded),
        amount(CA_STANDARD_JOINT, Indexing::Unrounded),
        rate(CA_BHST_RATE),
        // §17.4: a threshold the statute fixes.
        amount(CA_BHST_THRESHOLD, Indexing::Fixed),
        amount(CA_CREDIT_PERSONAL_SINGLE, Indexing::Unrounded),
        amount(CA_CREDIT_PERSONAL_JOINT, Indexing::Unrounded),
        amount(CA_CREDIT_SENIOR, Indexing::Unrounded),
        amount(CA_PHASEOUT_SINGLE, Indexing::Unrounded),
        amount(CA_PHASEOUT_JOINT, Indexing::Unrounded),
        // The published starts are facts of the FTB's 2025 worksheet, never indexed themselves: a later
        // year's start is derived from them (§9 Q29).
        amount(CA_PHASEOUT_PUBLISHED_SINGLE, Indexing::Fixed),
        amount(CA_PHASEOUT_PUBLISHED_JOINT, Indexing::Fixed),
        amount(CA_PHASEOUT_PUBLISHED_YEAR, Indexing::Fixed),
        amount(CA_PHASEOUT_REDUCTION, Indexing::Fixed),
        amount(CA_PHASEOUT_STEP, Indexing::Fixed),
        // §17.5: frozen at the 2018 figures [S90 §614(f); S91].
        amount(NY_STANDARD_SINGLE, Indexing::Fixed),
        amount(NY_STANDARD_JOINT, Indexing::Fixed),
        amount(NY_PENSION_EXCLUSION, Indexing::Fixed),
        amount(NY_SUPPLEMENTAL_TRIGGER, Indexing::Fixed),
        amount(NY_SUPPLEMENTAL_PHASE_IN, Indexing::Fixed),
        amount(NY_FLAT_TOP_AGI, Indexing::Fixed),
        rate(NY_FLAT_TOP_RATE),
        amount(NY_JOINT_OFFSET_5, Indexing::Fixed),
        amount(NY_SINGLE_OFFSET_4, Indexing::Fixed),
        rate(WA_RATE),
        rate(WA_RATE_HIGH),
        amount(WA_HIGH_THRESHOLD, Indexing::Fixed),
        amount(WA_DEDUCTION, Indexing::Unrounded),
        rate(PA_RATE),
        rate(IL_RATE),
        amount(IL_EXEMPTION, Indexing::Unrounded),
        amount(IL_EXEMPTION_AGE, Indexing::Fixed),
        amount(IL_EXEMPTION_LIMIT_SINGLE, Indexing::Fixed),
        amount(IL_EXEMPTION_LIMIT_JOINT, Indexing::Fixed),
        rate(GA_RATE),
        amount(GA_STANDARD_SINGLE, Indexing::Fixed),
        amount(GA_STANDARD_JOINT, Indexing::Fixed),
        amount(GA_EXCLUSION_62, Indexing::Fixed),
        amount(GA_EXCLUSION_65, Indexing::Fixed),
        amount(GA_EARNED_CAP, Indexing::Fixed),
        rate(NC_RATE),
        amount(NC_STANDARD_SINGLE, Indexing::Fixed),
        amount(NC_STANDARD_JOINT, Indexing::Fixed),
        FigureSpec { name: NJ_BRACKETS_SINGLE, kind: Kind::Brackets, indexing: Indexing::Fixed },
        FigureSpec { name: NJ_BRACKETS_JOINT, kind: Kind::Brackets, indexing: Indexing::Fixed },
        amount(NJ_FILING_SINGLE, Indexing::Fixed),
        amount(NJ_FILING_JOINT, Indexing::Fixed),
        amount(NJ_EXEMPTION, Indexing::Fixed),
        amount(NJ_EXEMPTION_AGE, Indexing::Fixed),
        amount(NJ_EXCLUSION_SINGLE, Indexing::Fixed),
        amount(NJ_EXCLUSION_JOINT, Indexing::Fixed),
        amount(NJ_TIER_1, Indexing::Fixed),
        amount(NJ_TIER_2, Indexing::Fixed),
        amount(NJ_TIER_3, Indexing::Fixed),
        rate(NJ_SHARE_2_JOINT),
        rate(NJ_SHARE_2_SINGLE),
        rate(NJ_SHARE_3_JOINT),
        rate(NJ_SHARE_3_SINGLE),
        amount(NJ_EARNED_LIMIT, Indexing::Fixed),
        FigureSpec { name: VA_BRACKETS, kind: Kind::Brackets, indexing: Indexing::Fixed },
        amount(VA_FILING_SINGLE, Indexing::Fixed),
        amount(VA_FILING_JOINT, Indexing::Fixed),
        amount(VA_STANDARD_SINGLE, Indexing::Fixed),
        amount(VA_STANDARD_JOINT, Indexing::Fixed),
        amount(VA_EXEMPTION, Indexing::Fixed),
        amount(VA_EXEMPTION_AGE, Indexing::Fixed),
        amount(VA_AGE_DEDUCTION, Indexing::Fixed),
        amount(VA_AGE_DEDUCTION_START_SINGLE, Indexing::Fixed),
        amount(VA_AGE_DEDUCTION_START_JOINT, Indexing::Fixed),
    ];
    specs.extend(NJ_SINGLE_SUBTRACT.iter().chain(&NJ_JOINT_SUBTRACT).map(|name| amount(name, Indexing::Fixed)));
    specs.extend(NY_RATES.iter().map(|name| rate(name)));
    for name in NY_SINGLE_OVER.iter().chain(&NY_JOINT_OVER).chain(&NY_JOINT_BASE).chain(&NY_JOINT_BENEFIT) {
        specs.push(amount(name, Indexing::Fixed));
    }
    for name in NY_SINGLE_BASE.iter().chain(&NY_SINGLE_BENEFIT) {
        specs.push(amount(name, Indexing::Fixed));
    }
    specs
});

/// The label of the state figure `name`: its English, which is its translation key (rule 16), in
/// us.md §17's words (#224).
pub fn label(name: &str) -> Option<&'static str> {
    Some(match name {
        // §17.4: California.
        CA_BRACKETS_SINGLE => "California tax brackets, single",
        CA_BRACKETS_JOINT => "California tax brackets, joint",
        CA_STANDARD_SINGLE => "California standard deduction, single",
        CA_STANDARD_JOINT => "California standard deduction, joint",
        CA_BHST_RATE => "California Behavioral Health Services Tax rate",
        CA_BHST_THRESHOLD => "California Behavioral Health Services Tax threshold",
        CA_CREDIT_PERSONAL_SINGLE => "California personal exemption credit, single",
        CA_CREDIT_PERSONAL_JOINT => "California personal exemption credits, joint",
        CA_CREDIT_SENIOR => "California senior exemption credit",
        CA_PHASEOUT_SINGLE => "California exemption credit phase-out start, single",
        CA_PHASEOUT_JOINT => "California exemption credit phase-out start, joint",
        CA_PHASEOUT_PUBLISHED_SINGLE => "California last published phase-out start, single",
        CA_PHASEOUT_PUBLISHED_JOINT => "California last published phase-out start, joint",
        CA_PHASEOUT_PUBLISHED_YEAR => "California last published phase-out start, tax year",
        CA_PHASEOUT_REDUCTION => "California exemption credit reduction per step",
        CA_PHASEOUT_STEP => "California exemption credit phase-out step",
        // §17.5: New York.
        NY_STANDARD_SINGLE => "New York standard deduction, single",
        NY_STANDARD_JOINT => "New York standard deduction, joint",
        NY_PENSION_EXCLUSION => "New York pension and annuity exclusion",
        NY_SUPPLEMENTAL_TRIGGER => "New York supplemental tax start",
        NY_SUPPLEMENTAL_PHASE_IN => "New York supplemental tax phase-in width",
        NY_FLAT_TOP_AGI => "New York income taxed wholly at the top rate",
        NY_FLAT_TOP_RATE => "New York top rate on all income",
        NY_JOINT_OFFSET_5 => "New York supplemental tax offset, joint row 5",
        NY_SINGLE_OFFSET_4 => "New York supplemental tax offset, single row 4",
        "ny_rate_1" => "New York rate, band 1",
        "ny_rate_2" => "New York rate, band 2",
        "ny_rate_3" => "New York rate, band 3",
        "ny_rate_4" => "New York rate, band 4",
        "ny_rate_5" => "New York rate, band 5",
        "ny_rate_6" => "New York rate, band 6",
        "ny_rate_7" => "New York rate, band 7",
        "ny_rate_8" => "New York rate, band 8",
        "ny_rate_9" => "New York rate, band 9",
        "ny_single_over_2" => "New York band 2 start, single",
        "ny_single_over_3" => "New York band 3 start, single",
        "ny_single_over_4" => "New York band 4 start, single",
        "ny_single_over_5" => "New York band 5 start, single",
        "ny_single_over_6" => "New York band 6 start, single",
        "ny_single_over_7" => "New York band 7 start, single",
        "ny_single_over_8" => "New York band 8 start, single",
        "ny_single_over_9" => "New York band 9 start, single",
        "ny_joint_over_2" => "New York band 2 start, joint",
        "ny_joint_over_3" => "New York band 3 start, joint",
        "ny_joint_over_4" => "New York band 4 start, joint",
        "ny_joint_over_5" => "New York band 5 start, joint",
        "ny_joint_over_6" => "New York band 6 start, joint",
        "ny_joint_over_7" => "New York band 7 start, joint",
        "ny_joint_over_8" => "New York band 8 start, joint",
        "ny_joint_over_9" => "New York band 9 start, joint",
        "ny_joint_supplemental_base_1" => "New York supplemental recapture base, joint row 1",
        "ny_joint_supplemental_base_2" => "New York supplemental recapture base, joint row 2",
        "ny_joint_supplemental_base_3" => "New York supplemental recapture base, joint row 3",
        "ny_joint_supplemental_base_4" => "New York supplemental recapture base, joint row 4",
        NY_JOINT_BASE_5 => "New York supplemental recapture base, joint row 5",
        "ny_joint_supplemental_benefit_1" => "New York supplemental incremental benefit, joint row 1",
        "ny_joint_supplemental_benefit_2" => "New York supplemental incremental benefit, joint row 2",
        "ny_joint_supplemental_benefit_3" => "New York supplemental incremental benefit, joint row 3",
        NY_JOINT_BENEFIT_4 => "New York supplemental incremental benefit, joint row 4",
        NY_JOINT_BENEFIT_5 => "New York supplemental incremental benefit, joint row 5",
        "ny_single_supplemental_base_1" => "New York supplemental recapture base, single row 1",
        "ny_single_supplemental_base_2" => "New York supplemental recapture base, single row 2",
        "ny_single_supplemental_base_3" => "New York supplemental recapture base, single row 3",
        NY_SINGLE_BASE_4 => "New York supplemental recapture base, single row 4",
        "ny_single_supplemental_benefit_1" => "New York supplemental incremental benefit, single row 1",
        "ny_single_supplemental_benefit_2" => "New York supplemental incremental benefit, single row 2",
        NY_SINGLE_BENEFIT_3 => "New York supplemental incremental benefit, single row 3",
        NY_SINGLE_BENEFIT_4 => "New York supplemental incremental benefit, single row 4",
        // §17.3.1: Washington.
        WA_RATE => "Washington capital gains tax rate",
        WA_RATE_HIGH => "Washington capital gains tax further rate",
        WA_HIGH_THRESHOLD => "Washington capital gains tax further rate threshold",
        WA_DEDUCTION => "Washington capital gains tax standard deduction",
        // §17.6, §17.7: Pennsylvania and Illinois.
        PA_RATE => "Pennsylvania rate",
        IL_RATE => "Illinois rate",
        IL_EXEMPTION => "Illinois exemption",
        IL_EXEMPTION_AGE => "Illinois further exemption, 65 or over",
        IL_EXEMPTION_LIMIT_SINGLE => "Illinois exemption income limit, single",
        IL_EXEMPTION_LIMIT_JOINT => "Illinois exemption income limit, joint",
        // §17.10, §17.11: Georgia and North Carolina.
        GA_RATE => "Georgia rate",
        GA_STANDARD_SINGLE => "Georgia standard deduction, single",
        GA_STANDARD_JOINT => "Georgia standard deduction, joint",
        GA_EXCLUSION_62 => "Georgia retirement income exclusion, aged 62 to 64",
        GA_EXCLUSION_65 => "Georgia retirement income exclusion, 65 or over",
        GA_EARNED_CAP => "Georgia retirement income exclusion, earned income cap",
        NC_RATE => "North Carolina rate",
        NC_STANDARD_SINGLE => "North Carolina standard deduction, single",
        NC_STANDARD_JOINT => "North Carolina standard deduction, joint",
        // §17.13: New Jersey.
        NJ_BRACKETS_SINGLE => "New Jersey tax brackets, single",
        NJ_BRACKETS_JOINT => "New Jersey tax brackets, joint",
        "nj_single_subtract_1" => "New Jersey amount subtracted, single band 1",
        "nj_single_subtract_2" => "New Jersey amount subtracted, single band 2",
        "nj_single_subtract_3" => "New Jersey amount subtracted, single band 3",
        "nj_single_subtract_4" => "New Jersey amount subtracted, single band 4",
        "nj_single_subtract_5" => "New Jersey amount subtracted, single band 5",
        "nj_single_subtract_6" => "New Jersey amount subtracted, single band 6",
        "nj_single_subtract_7" => "New Jersey amount subtracted, single band 7",
        "nj_joint_subtract_1" => "New Jersey amount subtracted, joint band 1",
        "nj_joint_subtract_2" => "New Jersey amount subtracted, joint band 2",
        "nj_joint_subtract_3" => "New Jersey amount subtracted, joint band 3",
        "nj_joint_subtract_4" => "New Jersey amount subtracted, joint band 4",
        "nj_joint_subtract_5" => "New Jersey amount subtracted, joint band 5",
        "nj_joint_subtract_6" => "New Jersey amount subtracted, joint band 6",
        "nj_joint_subtract_7" => "New Jersey amount subtracted, joint band 7",
        "nj_joint_subtract_8" => "New Jersey amount subtracted, joint band 8",
        NJ_FILING_SINGLE => "New Jersey filing threshold, single",
        NJ_FILING_JOINT => "New Jersey filing threshold, joint",
        NJ_EXEMPTION => "New Jersey exemption",
        NJ_EXEMPTION_AGE => "New Jersey further exemption, 65 or over",
        NJ_EXCLUSION_SINGLE => "New Jersey pension exclusion, single",
        NJ_EXCLUSION_JOINT => "New Jersey pension exclusion, joint",
        NJ_TIER_1 => "New Jersey pension exclusion, tier 1 income limit",
        NJ_TIER_2 => "New Jersey pension exclusion, tier 2 income limit",
        NJ_TIER_3 => "New Jersey pension exclusion, tier 3 income limit",
        NJ_SHARE_2_JOINT => "New Jersey pension exclusion, tier 2 share, joint",
        NJ_SHARE_2_SINGLE => "New Jersey pension exclusion, tier 2 share, single",
        NJ_SHARE_3_JOINT => "New Jersey pension exclusion, tier 3 share, joint",
        NJ_SHARE_3_SINGLE => "New Jersey pension exclusion, tier 3 share, single",
        NJ_EARNED_LIMIT => "New Jersey other retirement income exclusion, earned income limit",
        // §17.14: Virginia.
        VA_BRACKETS => "Virginia tax brackets",
        VA_FILING_SINGLE => "Virginia filing threshold, single",
        VA_FILING_JOINT => "Virginia filing threshold, joint",
        VA_STANDARD_SINGLE => "Virginia standard deduction, single",
        VA_STANDARD_JOINT => "Virginia standard deduction, joint",
        VA_EXEMPTION => "Virginia personal exemption",
        VA_EXEMPTION_AGE => "Virginia further exemption, 65 or over",
        VA_AGE_DEDUCTION => "Virginia age deduction",
        VA_AGE_DEDUCTION_START_SINGLE => "Virginia age deduction phase-out start, single",
        VA_AGE_DEDUCTION_START_JOINT => "Virginia age deduction phase-out start, married",
        _ => return None,
    })
}

fn rows(rows: &[(f64, f64)]) -> Value {
    Value::Array(rows.iter().map(|(over, rate)| json!({ "over": over, "rate": rate })).collect())
}

/// New York's 2026 rates, band by band (us.md §17.5 [S68 §601(a)(1)(B)(vii), (c)(1)(B)(vii)]).
const NY_RATES_2026: [f64; 9] = [0.039, 0.044, 0.0515, 0.054, 0.059, 0.0685, 0.0965, 0.103, 0.109];
/// Where New York's bands 2 to 9 start, single (§17.5 [S68 §601(c)(1)(B)(vii)]).
const NY_SINGLE_OVER_2026: [f64; 8] =
    [8_500.0, 11_700.0, 13_900.0, 80_650.0, 215_400.0, 1_077_550.0, 5_000_000.0, 25_000_000.0];
/// Where New York's bands 2 to 9 start, joint (§17.5 [S68 §601(a)(1)(B)(vii)]).
const NY_JOINT_OVER_2026: [f64; 8] =
    [17_150.0, 23_600.0, 27_900.0, 161_550.0, 323_200.0, 2_155_350.0, 5_000_000.0, 25_000_000.0];

/// The 2026 state figures (us.md §17), each with its section and source.
pub(crate) fn data_2026() -> Vec<(&'static str, Value)> {
    let mut out: Vec<(&'static str, Value)> = vec![
        // us.md §17.4 [S65]: Schedule X and Schedule Y.
        (
            CA_BRACKETS_SINGLE,
            rows(&[
                (0.0, 0.01),
                (11_456.0, 0.02),
                (27_157.0, 0.04),
                (42_861.0, 0.06),
                (59_498.0, 0.08),
                (75_197.0, 0.093),
                (384_109.0, 0.103),
                (460_927.0, 0.113),
                (768_213.0, 0.123),
            ]),
        ),
        (
            CA_BRACKETS_JOINT,
            rows(&[
                (0.0, 0.01),
                (22_912.0, 0.02),
                (54_314.0, 0.04),
                (85_722.0, 0.06),
                (118_996.0, 0.08),
                (150_394.0, 0.093),
                (768_218.0, 0.103),
                (921_854.0, 0.113),
                (1_536_426.0, 0.123),
            ]),
        ),
        // §17.4 [S66].
        (CA_STANDARD_SINGLE, json!(5_900.0)),
        (CA_STANDARD_JOINT, json!(11_800.0)),
        // §17.4 [S67 line 62].
        (CA_BHST_RATE, json!(0.01)),
        (CA_BHST_THRESHOLD, json!(1_000_000.0)),
        // §17.4 [S66]; the senior credit at the personal amount is inferred (§9 Q39).
        (CA_CREDIT_PERSONAL_SINGLE, json!(158.0)),
        (CA_CREDIT_PERSONAL_JOINT, json!(316.0)),
        (CA_CREDIT_SENIOR, json!(158.0)),
        // §17.4 [S67 AGI Limitation Worksheet]: the FTB has published the 2025 starts only. 0 here
        // means none is published for 2026: the run derives it from the 2025 start (decided, §9 Q29).
        (CA_PHASEOUT_SINGLE, json!(0.0)),
        (CA_PHASEOUT_JOINT, json!(0.0)),
        (CA_PHASEOUT_PUBLISHED_SINGLE, json!(252_203.0)),
        (CA_PHASEOUT_PUBLISHED_JOINT, json!(504_411.0)),
        (CA_PHASEOUT_PUBLISHED_YEAR, json!(2025.0)),
        (CA_PHASEOUT_REDUCTION, json!(6.0)),
        (CA_PHASEOUT_STEP, json!(2_500.0)),
        // §17.5 [S70; S90 §614].
        (NY_STANDARD_SINGLE, json!(8_000.0)),
        (NY_STANDARD_JOINT, json!(16_050.0)),
        // §17.5 [S69 §612(c)(3-a)].
        (NY_PENSION_EXCLUSION, json!(20_000.0)),
        // §17.5 [S68 §601(d-5)].
        (NY_SUPPLEMENTAL_TRIGGER, json!(107_650.0)),
        (NY_SUPPLEMENTAL_PHASE_IN, json!(50_000.0)),
        (NY_FLAT_TOP_AGI, json!(25_000_000.0)),
        (NY_FLAT_TOP_RATE, json!(0.109)),
        (NY_JOINT_OFFSET_5, json!(5_000_000.0)),
        (NY_SINGLE_OFFSET_4, json!(5_000_000.0)),
        // §17.3.1 [S80 RCW 82.87.040, .060; S81].
        (WA_RATE, json!(0.07)),
        (WA_RATE_HIGH, json!(0.029)),
        (WA_HIGH_THRESHOLD, json!(1_000_000.0)),
        (WA_DEDUCTION, json!(290_000.0)),
        // §17.6 [S72 §302; S73 p. 1]: 3.07%, with no end date in the statute.
        (PA_RATE, json!(0.0307)),
        // §17.7 [S94; S76 "Effective January 1, 2026"; S95]: 4.95%, $2,925 each, $1,000 more at 65,
        // none above $250,000 ($500,000 joint) of federal AGI [S75 line 10].
        (IL_RATE, json!(0.0495)),
        (IL_EXEMPTION, json!(2_925.0)),
        (IL_EXEMPTION_AGE, json!(1_000.0)),
        (IL_EXEMPTION_LIMIT_SINGLE, json!(250_000.0)),
        (IL_EXEMPTION_LIMIT_JOINT, json!(500_000.0)),
        // §17.10 [S101 §§2-1, 2-3; S103 p. 3]: 4.99%, $15,000 and $30,000. The exclusion is $35,000 at
        // 62–64 and $65,000 at 65 or over [S99 p. 24; S101 (xiii)], counting at most $5,000 of earned
        // income [S105 (E)(i)].
        (GA_RATE, json!(0.0499)),
        (GA_STANDARD_SINGLE, json!(15_000.0)),
        (GA_STANDARD_JOINT, json!(30_000.0)),
        (GA_EXCLUSION_62, json!(35_000.0)),
        (GA_EXCLUSION_65, json!(65_000.0)),
        (GA_EARNED_CAP, json!(5_000.0)),
        // §17.11 [S114; S116; S117 p. 1]: 3.99%. The standard deduction [S113 p. 14] is assumed
        // unchanged for 2026 (inferred; §9 Q46(c)).
        (NC_RATE, json!(0.0399)),
        (NC_STANDARD_SINGLE, json!(12_750.0)),
        (NC_STANDARD_JOINT, json!(25_500.0)),
        // §17.13 [S123; S121 p. 63]: the "2020 and After" schedules.
        (
            NJ_BRACKETS_SINGLE,
            rows(&[
                (0.0, 0.014),
                (20_000.0, 0.0175),
                (35_000.0, 0.035),
                (40_000.0, 0.05525),
                (75_000.0, 0.0637),
                (500_000.0, 0.0897),
                (1_000_000.0, 0.1075),
            ]),
        ),
        (
            NJ_BRACKETS_JOINT,
            rows(&[
                (0.0, 0.014),
                (20_000.0, 0.0175),
                (50_000.0, 0.0245),
                (70_000.0, 0.035),
                (80_000.0, 0.05525),
                (150_000.0, 0.0637),
                (500_000.0, 0.0897),
                (1_000_000.0, 0.1075),
            ]),
        ),
        // §17.13 [S121 pp. 3, 20, lines 6–7, 28a, Worksheet D].
        (NJ_FILING_SINGLE, json!(10_000.0)),
        (NJ_FILING_JOINT, json!(20_000.0)),
        (NJ_EXEMPTION, json!(1_000.0)),
        (NJ_EXEMPTION_AGE, json!(1_000.0)),
        (NJ_EXCLUSION_SINGLE, json!(75_000.0)),
        (NJ_EXCLUSION_JOINT, json!(100_000.0)),
        (NJ_TIER_1, json!(100_000.0)),
        (NJ_TIER_2, json!(125_000.0)),
        (NJ_TIER_3, json!(150_000.0)),
        (NJ_SHARE_2_JOINT, json!(0.5)),
        (NJ_SHARE_2_SINGLE, json!(0.375)),
        (NJ_SHARE_3_JOINT, json!(0.25)),
        (NJ_SHARE_3_SINGLE, json!(0.1875)),
        (NJ_EARNED_LIMIT, json!(3_000.0)),
        // §17.14 [S127; S135 p. 35; S137 §III]: one schedule for every status.
        (VA_BRACKETS, rows(&[(0.0, 0.02), (3_000.0, 0.03), (5_000.0, 0.05), (17_000.0, 0.0575)])),
        // §17.14 [S128 (A); S132 (1)(b)(v), (2), (5)].
        (VA_FILING_SINGLE, json!(11_950.0)),
        (VA_FILING_JOINT, json!(23_900.0)),
        (VA_STANDARD_SINGLE, json!(8_750.0)),
        (VA_STANDARD_JOINT, json!(17_500.0)),
        (VA_EXEMPTION, json!(930.0)),
        (VA_EXEMPTION_AGE, json!(800.0)),
        (VA_AGE_DEDUCTION, json!(12_000.0)),
        (VA_AGE_DEDUCTION_START_SINGLE, json!(50_000.0)),
        (VA_AGE_DEDUCTION_START_JOINT, json!(75_000.0)),
    ];
    // §17.13 [S121 p. 63]: "Multiply, then subtract"; the joint fourth band's $1,154.50 is printed
    // (decided, §9 Q48).
    let single = [0.0, 70.0, 682.50, 1_492.50, 2_126.25, 15_126.25, 32_926.25];
    for (name, value) in NJ_SINGLE_SUBTRACT.iter().zip(single) {
        out.push((name, json!(value)));
    }
    let joint = [0.0, 70.0, 420.0, 1_154.50, 2_775.0, 4_042.50, 17_042.50, 34_842.50];
    for (name, value) in NJ_JOINT_SUBTRACT.iter().zip(joint) {
        out.push((name, json!(value)));
    }
    for (name, value) in NY_RATES.iter().zip(NY_RATES_2026) {
        out.push((name, json!(value)));
    }
    for (name, value) in NY_SINGLE_OVER.iter().zip(NY_SINGLE_OVER_2026) {
        out.push((name, json!(value)));
    }
    for (name, value) in NY_JOINT_OVER.iter().zip(NY_JOINT_OVER_2026) {
        out.push((name, json!(value)));
    }
    // §17.5 [S68 §601(d-5)(1)(A)]: the joint rows' recapture base and incremental benefit.
    let joint = [(0.0, 333.0), (333.0, 807.0), (1_140.0, 3_071.0), (4_211.0, 60_350.0), (64_561.0, 32_500.0)];
    for ((base, benefit), (b, i)) in NY_JOINT_BASE.iter().zip(&NY_JOINT_BENEFIT).zip(joint) {
        out.push((base, json!(b)));
        out.push((benefit, json!(i)));
    }
    // §17.5 [S68 §601(d-5)(3)(A)]: the single rows.
    let single = [(0.0, 567.0), (567.0, 2_047.0), (2_614.0, 30_172.0), (32_786.0, 32_500.0)];
    for ((base, benefit), (b, i)) in NY_SINGLE_BASE.iter().zip(&NY_SINGLE_BENEFIT).zip(single) {
        out.push((base, json!(b)));
        out.push((benefit, json!(i)));
    }
    out
}

/// The state sources of the built-in 2026 year (R4, R18).
pub(crate) fn sources_2026() -> Vec<Citation> {
    vec![
        sources::s65("2026 Schedules X and Y"),
        sources::s66("2026 standard deduction and exemption credits; 2026 thresholds not yet published"),
        sources::s67(concat!(
            "line 62; AGI Limitation Worksheet. The FTB has published 2025 thresholds only, shown as ",
            "ca_credit_phaseout_published_*. The 2026 start shows 0 (not published), and the run indexes the ",
            "2025 figure at the plan's inflation assumption, or holds it when later years are held"
        )),
        sources::s68("§601(a)(1)(B)(vii), (c)(1)(B)(vii), (d-5)"),
        sources::s69("§612(c)(3-a)"),
        sources::s70("standard deduction table"),
        sources::s80("RCW 82.87.040, 82.87.060"),
        sources::s81("2026 standard deduction"),
        sources::s72("§302: the rate"),
        sources::s76("Effective January 1, 2026: rate and exemption"),
        sources::s75("line 10: the exemption at 65 and the AGI limits"),
        sources::s101("§§2-1, 2-3: the 2026 rate and standard deduction; (xiii)–(xiv): the exclusion"),
        sources::s105("§48-7-27(a)(5)(E)(i): $5,000 of earned income"),
        sources::s114("3.99% for tax years beginning after 2025"),
        sources::s113("p. 14: the standard deduction, assumed unchanged for 2026 (inferred)"),
        sources::s123("2020 and After"),
        sources::s121("pp. 3, 20, 63, lines 6–7, 28a, Worksheet D; joint 3.5% band subtracts $1,154.50 as printed"),
        sources::s127("§58.1-320: the rates"),
        sources::s128("§58.1-321(A): the filing threshold"),
        sources::s132("§58.1-322.03(1)(b)(v), (2), (5): standard deduction, exemptions, age deduction"),
    ]
}

/// New York's scheduled changes (us.md §19): the 2027 rates and supplemental tax [S68 §601(a)(1)(B)(viii),
/// (c)(1)(B)(viii), (d-6)], and the 2033 tables [S68 (ix), (d-7)].
pub(crate) fn scheduled_changes() -> Vec<ScheduledChange> {
    let change = |from_tax_year: i32, figure: &str, value: FigureValue, source: Citation| ScheduledChange {
        from_tax_year,
        figure: format!("{PACK_ID}.{figure}"),
        value,
        source,
    };
    let mut out = Vec::new();
    let v2027 = || sources::s68("§601(a)(1)(B)(viii), (c)(1)(B)(viii), (d-6): tax years 2027 to 2032");
    for (name, value) in NY_RATES.iter().zip([0.038, 0.043, 0.0505, 0.053, 0.058]) {
        out.push(change(2027, name, FigureValue::Rate(value), v2027()));
    }
    // (d-6): the rows that change from 2026's.
    let joint_2027 = [(0.0, 333.0), (333.0, 808.0), (1_141.0, 3_393.0), (4_534.0, 60_350.0), (64_884.0, 32_500.0)];
    let single_2027 = [(0.0, 568.0), (568.0, 2_261.0), (2_829.0, 30_172.0), (33_001.0, 32_500.0)];
    for ((base, benefit), (b, i)) in NY_JOINT_BASE.iter().zip(&NY_JOINT_BENEFIT).zip(joint_2027) {
        out.push(change(2027, base, FigureValue::Amount(b), v2027()));
        out.push(change(2027, benefit, FigureValue::Amount(i), v2027()));
    }
    for ((base, benefit), (b, i)) in NY_SINGLE_BASE.iter().zip(&NY_SINGLE_BENEFIT).zip(single_2027) {
        out.push(change(2027, base, FigureValue::Amount(b), v2027()));
        out.push(change(2027, benefit, FigureValue::Amount(i), v2027()));
    }
    // 2033: the 9.65%, 10.3% and 10.9% bands end, and (d-7) has no $25,000,000 rule.
    let v2033 = || sources::s68("§601(a)(1)(B)(ix), (c)(1)(B)(ix), (d-7): tax years from 2033");
    for name in NY_RATES.iter().skip(6) {
        out.push(change(2033, name, FigureValue::Rate(0.0882), v2033()));
    }
    out.push(change(2033, NY_FLAT_TOP_RATE, FigureValue::Rate(0.0), v2033()));
    out.push(change(2033, NY_JOINT_OFFSET_5, FigureValue::Amount(2_155_350.0), v2033()));
    out.push(change(2033, NY_SINGLE_OFFSET_4, FigureValue::Amount(1_077_550.0), v2033()));
    // (d-7): above $2,155,350 joint and $1,077,550 single the last row runs to the top.
    out.push(change(2033, NY_JOINT_BENEFIT_4, FigureValue::Amount(42_461.0), v2033()));
    out.push(change(2033, NY_JOINT_BASE_5, FigureValue::Amount(4_534.0), v2033()));
    out.push(change(2033, NY_JOINT_BENEFIT_5, FigureValue::Amount(42_461.0), v2033()));
    out.push(change(2033, NY_SINGLE_BENEFIT_3, FigureValue::Amount(21_228.0), v2033()));
    out.push(change(2033, NY_SINGLE_BASE_4, FigureValue::Amount(2_829.0), v2033()));
    out.push(change(2033, NY_SINGLE_BENEFIT_4, FigureValue::Amount(21_228.0), v2033()));
    // us.md §17.10, §19: Georgia's exclusion at 65 is $70,000 from 2027, with no condition. The rate
    // and standard deduction steps are conditional and not known, so 2026's carry on (§9 Q44).
    let ga = sources::s101("§48-7-27(a)(5)(A)(xiv): $70,000 from 2027");
    out.push(change(2027, GA_EXCLUSION_65, FigureValue::Amount(70_000.0), ga));
    // us.md §17.14, §19: Virginia's standard deduction by statute [S132 (1)(b)(i), (vi), (vii)].
    for (from, single, joint, at) in [
        (2027, 9_200.0, 18_400.0, "§58.1-322.03(1)(b)(vi): 2027"),
        (2028, 9_300.0, 18_600.0, "§58.1-322.03(1)(b)(vii): 2028 and 2029"),
        (2030, 3_000.0, 6_000.0, "§58.1-322.03(1)(b)(i): from 2030"),
    ] {
        out.push(change(from, VA_STANDARD_SINGLE, FigureValue::Amount(single), sources::s132(at)));
        out.push(change(from, VA_STANDARD_JOINT, FigureValue::Amount(joint), sources::s132(at)));
    }
    out
}
