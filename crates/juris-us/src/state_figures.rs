//! The state income tax figures of the US pack (us.md §17; docs/07 §6.4, R4): the names, how each
//! carries into later years, the built-in 2026 values with their sources, and the scheduled changes
//! in New York's tables (§17.5, §19). Part 1 of #83 holds California, New York and Washington's
//! capital gains tax; the user-entered rate is a scenario decision, not a figure (§17.9).
//!
//! A state's figures are named with its postal code (`ca_`, `ny_`, `wa_`). New York's schedule is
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

/// Every state figure, with how it carries into later years (us.md §17). California's indexing
/// rounding was not read (§17.4), so its figures are unrounded; New York's tables are not indexed
/// (§17.5); Washington's deduction is indexed by a rule not read (§17.3.1, §9 Q28).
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
    ];
    specs.extend(NY_RATES.iter().map(|name| rate(name)));
    for name in NY_SINGLE_OVER.iter().chain(&NY_JOINT_OVER).chain(&NY_JOINT_BASE).chain(&NY_JOINT_BENEFIT) {
        specs.push(amount(name, Indexing::Fixed));
    }
    for name in NY_SINGLE_BASE.iter().chain(&NY_SINGLE_BENEFIT) {
        specs.push(amount(name, Indexing::Fixed));
    }
    specs
});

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
    ];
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
    out
}
