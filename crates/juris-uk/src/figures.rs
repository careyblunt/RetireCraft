//! The UK pack's figures (docs/07 §6.4, R4): the built-in tax year 2026/27, the scheduled changes
//! already in law, and the reader and applier of a user's figures file (§8.2, #55). Every figure
//! and every value comes from `docs/rules/uk.md`, whose section each row names; every source there
//! was read on 2026-12-02 (uk.md §0). Built-in figures are law or made orders only (uk.md §9 Q2,
//! Q20).
//!
//! A year's data is a flat map from figure id to number. Rates are fractions, amounts are pounds,
//! and `normal_minimum_pension_age` is whole years.

use std::collections::BTreeMap;

use retirecraft_core::{
    Citation, Date, DefaultAssumptions, FigureIndexing, FigureInfo, FigureOverrides, FigureUnit, FigureValue, Figures,
    FiguresSource, Issue, LaterYears, LifeExpectancyDefault, PackData, ScheduledChange, Warning,
};
use serde_json::{Map, Value, json};

use crate::data::{child, issue};

/// The pack's id.
pub const PACK_ID: &str = "uk";

/// The latest built-in tax year: 2026/27 (uk.md §9 Q2).
pub const BUILT_IN_YEAR: i32 = 2026;

/// The revision of the built-in 2026/27 figures (R4).
pub const REVISION: u32 = 1;

/// The date every source in uk.md was read (uk.md §0).
pub const READ: Date = Date { year: 2026, month: 12, day: 2 };

/// A source document from uk.md §0.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// uk.md's id for it, such as `S12`.
    pub id: &'static str,
    /// The document.
    pub document: &'static str,
    /// Its address.
    pub url: &'static str,
}

const fn src(id: &'static str, document: &'static str, url: &'static str) -> Source {
    Source { id, document, url }
}

const S2: Source = src("S2", "Income Tax Act 2007 s.10", "https://www.legislation.gov.uk/ukpga/2007/3/section/10");
const S4: Source = src("S4", "Income Tax Act 2007 s.12", "https://www.legislation.gov.uk/ukpga/2007/3/section/12");
const S6: Source = src("S6", "Income Tax Act 2007 s.12B", "https://www.legislation.gov.uk/ukpga/2007/3/section/12B");
const S7: Source = src("S7", "Income Tax Act 2007 s.13A", "https://www.legislation.gov.uk/ukpga/2007/3/section/13A");
const S12: Source = src("S12", "Income Tax Act 2007 s.35", "https://www.legislation.gov.uk/ukpga/2007/3/section/35");
const S16: Source = src("S16", "Finance Act 2026", "https://www.legislation.gov.uk/ukpga/2026/11/enacted");
const S17: Source =
    src("S17", "Finance Act 2026 s.4", "https://www.legislation.gov.uk/ukpga/2026/11/section/4/enacted");
const S18: Source =
    src("S18", "Finance Act 2026 s.5", "https://www.legislation.gov.uk/ukpga/2026/11/section/5/enacted");
const S20: Source =
    src("S20", "Finance Act 2026 s.7", "https://www.legislation.gov.uk/ukpga/2026/11/section/7/enacted");
const S22: Source =
    src("S22", "Finance Act 2026 s.10", "https://www.legislation.gov.uk/ukpga/2026/11/section/10/enacted");
const S24: Source = src(
    "S24",
    "HMRC, Income Tax rates and allowances for current and previous tax years",
    "https://www.gov.uk/government/publications/rates-and-allowances-income-tax/income-tax-rates-and-allowances-current-and-past",
);
const S28: Source = src(
    "S28",
    "Scottish Government, Scottish Income Tax 2026 to 2027: technical factsheet",
    "https://www.gov.scot/publications/scottish-income-tax-technical-factsheet/",
);
const S29: Source = src(
    "S29",
    "Scottish Government, Scottish Rate Resolution 2026 to 2027: draft motion",
    "https://www.gov.scot/publications/scottish-rate-resolution-2026-2027-draft-motion-explanatory-note/pages/2/",
);
const S36: Source = src("S36", "Finance Act 2004 s.279(1)", "https://www.legislation.gov.uk/ukpga/2004/12/section/279");
const S44: Source = src(
    "S44",
    "Income Tax (Earnings and Pensions) Act 2003 s.637P",
    "https://www.legislation.gov.uk/ukpga/2003/1/section/637P",
);
const S46: Source = src(
    "S46",
    "Income Tax (Earnings and Pensions) Act 2003 s.637R",
    "https://www.legislation.gov.uk/ukpga/2003/1/section/637R",
);
const S54: Source = src(
    "S54",
    "HMRC Pensions Tax Manual PTM056510",
    "https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm056510",
);
const S66: Source = src("S66", "gov.uk, Individual Savings Accounts", "https://www.gov.uk/individual-savings-accounts");
const S71: Source =
    src("S71", "gov.uk, The new State Pension: what you'll get", "https://www.gov.uk/new-state-pension/what-youll-get");
const S92: Source = src("S92", "gov.uk, Lifetime ISA", "https://www.gov.uk/lifetime-isa");
const S94: Source = src(
    "S94",
    "Individual Savings Account Regulations 1998 (SI 1998/1870), Schedule",
    "https://www.legislation.gov.uk/uksi/1998/1870/schedule",
);
const S95: Source = src(
    "S95",
    "Individual Savings Account (Amendment) (No. 3) Regulations 2026 (SI 2026/1130)",
    "https://www.legislation.gov.uk/uksi/2026/1130/made",
);
const S99: Source =
    src("S99", "Taxation of Chargeable Gains Act 1992 s.1H", "https://www.legislation.gov.uk/ukpga/1992/12/section/1H");
const S102: Source = src(
    "S102",
    "Taxation of Chargeable Gains Act 1992 s.1K",
    "https://www.legislation.gov.uk/ukpga/1992/12/section/1K",
);
const S111: Source = src("S111", "Finance Act 2004 s.228", "https://www.legislation.gov.uk/ukpga/2004/12/section/228");
const S112: Source =
    src("S112", "Finance Act 2004 s.228ZA", "https://www.legislation.gov.uk/ukpga/2004/12/section/228ZA");
const S115: Source = src("S115", "Finance Act 2004 s.190", "https://www.legislation.gov.uk/ukpga/2004/12/section/190");

/// What kind of value a figure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Pounds.
    Amount,
    /// A fraction.
    Rate,
    /// Whole years of age.
    Years,
}

/// How a figure is filled in a year after the last built-in one, before scheduled changes apply
/// (docs/07 §6.4; uk.md §2.12, §20).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Indexing {
    /// Not indexed: a rate, an age, or an amount with no indexation provision in law. It changes
    /// only by new law (uk.md §20 "frozen or fixed figures").
    Never,
    /// Indexed by prices and rounded **up** to a multiple of this many pounds, as the statute says
    /// once a freeze ends (uk.md §2.12). Only in a year when prices rose on the year before: ITA
    /// 2007 s.57(2) and s.21(1) apply "if the consumer prices index for the September before the
    /// start of a tax year is higher than it was for the previous September", and say nothing of a
    /// fall, so in a year of no rise the amount is unchanged. The pack tests "higher" on tax-year-start
    /// price levels, as a stand-in for the September comparison. Used for the personal allowance
    /// (s.57), the basic rate limit (s.21(3)) and the starting rate limit for savings (s.21(3A)).
    Statutory(f64),
    /// Indexed by prices with no statutory rounding: a Scottish limit, set each year by resolution,
    /// indexed by the pack rule (uk.md §2.7, §9 Q4).
    Pack,
    /// Twice the personal allowance plus the taper threshold (uk.md §2.6, ITA 2007 s.10(5A)).
    HigherRateLimit,
}

/// One figure of the built-in year.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    /// Its id in the year's data.
    pub id: &'static str,
    /// What kind of value it is.
    pub kind: Kind,
    /// Its value in 2026/27.
    pub value: f64,
    /// How later years fill it.
    pub indexing: Indexing,
    /// The section of uk.md that gives it, and the section of the source.
    pub section: &'static str,
    /// The source.
    pub source: Source,
}

const fn fig(
    id: &'static str,
    kind: Kind,
    value: f64,
    indexing: Indexing,
    section: &'static str,
    source: Source,
) -> Figure {
    Figure { id, kind, value, indexing, section, source }
}

/// The code [`FigureInfo`] gives for the index the pack's indexed figures follow: prices, as the
/// scenario's price level gives them (uk.md §2.12, §9 Q4; docs/07 §6.4).
pub const PRICES_INDEX: &str = "prices";

/// The figures the higher rate limit is worked out from (ITA 2007 s.10(5A), uk.md §2.6).
pub const HIGHER_RATE_LIMIT_FROM: [&str; 2] = ["personal_allowance", "taper_threshold"];

/// Each derived figure of a year, worked out from the figures `get` gives (#255): the higher rate
/// limit is twice the personal allowance plus the taper threshold (ITA 2007 s.10(5A), uk.md §2.6,
/// §2.12). A derived figure whose inputs `get` lacks is left out. The run's book and the figures a
/// run is shown to use both take derived figures from here, so the two cannot disagree.
pub fn derived(get: impl Fn(&str) -> Option<f64>) -> Vec<(&'static str, f64)> {
    FIGURES
        .iter()
        .filter_map(|f| match f.indexing {
            HigherRateLimit => {
                let [pa, taper] = HIGHER_RATE_LIMIT_FROM;
                Some((f.id, 2.0 * get(pa)? + get(taper)?))
            }
            Statutory(_) | Pack | Never => None,
        })
        .collect()
}

impl Indexing {
    /// What [`FigureInfo`] says of a figure indexed this way, with its `label` and `unit` (#117,
    /// #224). A figure the pack never indexes is carried unchanged, so it is held; the higher rate
    /// limit is derived, and so not editable.
    pub fn info(self, label: &str, unit: FigureUnit) -> FigureInfo {
        let indexing = match self {
            Statutory(_) | Pack => FigureIndexing::Indexed { by: PRICES_INDEX.to_owned() },
            Never => FigureIndexing::Held,
            HigherRateLimit => {
                FigureIndexing::Derived { from: HIGHER_RATE_LIMIT_FROM.iter().map(|s| (*s).to_owned()).collect() }
            }
        };
        FigureInfo { label: label.to_owned(), unit, indexing, editable: self != HigherRateLimit }
    }
}

impl Kind {
    /// The unit [`FigureInfo`] gives a figure of this kind (#224): pounds are money, a fraction is a
    /// rate, and the one figure in whole years, the normal minimum pension age, is an age.
    pub fn unit(self) -> FigureUnit {
        match self {
            Kind::Amount => FigureUnit::Money,
            Kind::Rate => FigureUnit::Rate,
            Kind::Years => FigureUnit::Age,
        }
    }
}

/// The label of the figure `id`, built-in or scheduled only: its English, which is its translation
/// key (rule 16), in uk.md's words (#224).
pub fn label(id: &str) -> Option<&'static str> {
    Some(match id {
        // uk.md §2.5, §2.6, §2.12.
        "personal_allowance" => "Personal allowance",
        "taper_threshold" => "Personal allowance income limit",
        "basic_rate_limit" => "Basic rate limit",
        "higher_rate_limit" => "Higher rate limit",
        "basic_rate" => "Basic rate",
        "higher_rate" => "Higher rate",
        "additional_rate" => "Additional rate",
        "savings_basic_rate" => "Savings basic rate",
        "savings_higher_rate" => "Savings higher rate",
        "savings_additional_rate" => "Savings additional rate",
        "property_basic_rate" => "Property basic rate",
        "property_higher_rate" => "Property higher rate",
        "property_additional_rate" => "Property additional rate",
        "dividend_ordinary_rate" => "Dividend ordinary rate",
        "dividend_upper_rate" => "Dividend upper rate",
        "dividend_additional_rate" => "Dividend additional rate",
        "savings_starting_rate_limit" => "Starting rate limit for savings",
        "savings_allowance_basic" => "Savings allowance, basic rate",
        "savings_allowance_higher" => "Savings allowance, higher rate",
        "dividend_allowance" => "Dividend allowance",
        // uk.md §2.7.
        "scottish_starter_rate" => "Scottish starter rate",
        "scottish_basic_rate" => "Scottish basic rate",
        "scottish_intermediate_rate" => "Scottish intermediate rate",
        "scottish_higher_rate" => "Scottish higher rate",
        "scottish_advanced_rate" => "Scottish advanced rate",
        "scottish_top_rate" => "Scottish top rate",
        "scottish_basic_threshold" => "Scottish basic rate threshold",
        "scottish_intermediate_threshold" => "Scottish intermediate rate threshold",
        "scottish_higher_threshold" => "Scottish higher rate threshold",
        "scottish_advanced_threshold" => "Scottish advanced rate threshold",
        "scottish_top_threshold" => "Scottish top rate threshold",
        // uk.md §3.1, §3.3, §3.7, §15.
        "normal_minimum_pension_age" => "Normal minimum pension age",
        "lump_sum_allowance" => "Lump sum allowance",
        "lump_sum_and_death_benefit_allowance" => "Lump sum and death benefit allowance",
        "money_purchase_annual_allowance" => "Money purchase annual allowance",
        "annual_allowance" => "Annual allowance",
        "taper_adjusted_income_limit" => "Annual allowance taper, adjusted income limit",
        "taper_threshold_income_limit" => "Annual allowance taper, threshold income limit",
        "tapered_annual_allowance_minimum" => "Tapered annual allowance minimum",
        "relief_basic_amount" => "Basic amount for pension tax relief",
        // uk.md §11.1.
        "state_pension_full_weekly" => "Full new State Pension, weekly",
        // uk.md §13.
        "isa_subscription_limit" => "ISA annual subscription limit",
        "lifetime_isa_subscription_limit" => "Lifetime ISA subscription limit",
        "lifetime_isa_bonus_rate" => "Lifetime ISA bonus rate",
        "lifetime_isa_withdrawal_charge" => "Lifetime ISA withdrawal charge",
        "lifetime_isa_home_price_limit" => "Lifetime ISA home price limit",
        "lifetime_isa_over_limit_charge" => "Lifetime ISA charge for a home over the price limit",
        // uk.md §14.1.
        "cgt_annual_exempt_amount" => "Capital gains tax annual exempt amount",
        "cgt_lower_rate" => "Capital gains tax lower rate",
        "cgt_higher_rate" => "Capital gains tax higher rate",
        _ => return None,
    })
}

use Indexing::{HigherRateLimit, Never, Pack, Statutory};
use Kind::{Amount, Rate, Years};

/// Every figure of the built-in tax year 2026/27, each with its uk.md section and source.
pub const FIGURES: &[Figure] = &[
    // Income tax, England, Wales and Northern Ireland (uk.md §2.5, §2.6).
    fig(
        "personal_allowance",
        Amount,
        12_570.0,
        Statutory(10.0),
        "uk.md §2.5, §2.12; s.35(1), indexed under s.57(3)",
        S12,
    ),
    fig("taper_threshold", Amount, 100_000.0, Never, "uk.md §2.5, §9 Q16; s.35(2)", S12),
    fig(
        "basic_rate_limit",
        Amount,
        37_700.0,
        Statutory(100.0),
        "uk.md §2.6, §2.12; s.10(5), indexed under s.21(3)",
        S2,
    ),
    fig("higher_rate_limit", Amount, 125_140.0, HigherRateLimit, "uk.md §2.6; s.10(5A)", S2),
    fig("basic_rate", Rate, 0.20, Never, "uk.md §2.6; s.2", S16),
    fig("higher_rate", Rate, 0.40, Never, "uk.md §2.6; s.2", S16),
    fig("additional_rate", Rate, 0.45, Never, "uk.md §2.6; s.2", S16),
    fig("savings_basic_rate", Rate, 0.20, Never, "uk.md §2.6; s.3(2)", S16),
    fig("savings_higher_rate", Rate, 0.40, Never, "uk.md §2.6; s.3(2)", S16),
    fig("savings_additional_rate", Rate, 0.45, Never, "uk.md §2.6; s.3(2)", S16),
    fig("dividend_ordinary_rate", Rate, 0.1075, Never, "uk.md §2.6, §2.12; s.4(2)", S17),
    fig("dividend_upper_rate", Rate, 0.3575, Never, "uk.md §2.6, §2.12; s.4(2)", S17),
    fig("dividend_additional_rate", Rate, 0.3935, Never, "uk.md §2.6; 2026 to 2027 table", S24),
    fig("savings_starting_rate_limit", Amount, 5_000.0, Statutory(10.0), "uk.md §2.6, §2.12; s.12(3)", S4),
    fig("savings_allowance_basic", Amount, 1_000.0, Never, "uk.md §2.6; s.12B(2)", S6),
    fig("savings_allowance_higher", Amount, 500.0, Never, "uk.md §2.6; s.12B(3)", S6),
    fig("dividend_allowance", Amount, 500.0, Never, "uk.md §2.6; s.13A(2)", S7),
    // Scotland: limits on taxable income (uk.md §2.7).
    fig("scottish_starter_rate", Rate, 0.19, Never, "uk.md §2.7", S29),
    fig("scottish_basic_rate", Rate, 0.20, Never, "uk.md §2.7", S29),
    fig("scottish_intermediate_rate", Rate, 0.21, Never, "uk.md §2.7", S29),
    fig("scottish_higher_rate", Rate, 0.42, Never, "uk.md §2.7", S29),
    fig("scottish_advanced_rate", Rate, 0.45, Never, "uk.md §2.7", S29),
    fig("scottish_top_rate", Rate, 0.48, Never, "uk.md §2.7", S29),
    fig("scottish_basic_threshold", Amount, 3_967.0, Pack, "uk.md §2.7, §9 Q4", S29),
    fig("scottish_intermediate_threshold", Amount, 16_956.0, Pack, "uk.md §2.7, §9 Q4", S29),
    fig("scottish_higher_threshold", Amount, 31_092.0, Pack, "uk.md §2.7, §9 Q4", S29),
    fig("scottish_advanced_threshold", Amount, 62_430.0, Pack, "uk.md §2.7, §9 Q4", S29),
    fig("scottish_top_threshold", Amount, 125_140.0, Pack, "uk.md §2.7, §9 Q4", S29),
    // Pensions (uk.md §3, §15).
    fig("normal_minimum_pension_age", Years, 55.0, Never, "uk.md §3.1; s.279(1)(a)(ii)", S36),
    fig("lump_sum_allowance", Amount, 268_275.0, Never, "uk.md §3.3; s.637P", S44),
    fig("lump_sum_and_death_benefit_allowance", Amount, 1_073_100.0, Never, "uk.md §3.3; s.637R", S46),
    fig("money_purchase_annual_allowance", Amount, 10_000.0, Never, "uk.md §3.7", S54),
    fig("annual_allowance", Amount, 60_000.0, Never, "uk.md §15.2; s.228(1)", S111),
    fig("taper_adjusted_income_limit", Amount, 260_000.0, Never, "uk.md §15.2; s.228ZA(1)", S112),
    fig("taper_threshold_income_limit", Amount, 200_000.0, Never, "uk.md §15.2; s.228ZA(3)", S112),
    fig("tapered_annual_allowance_minimum", Amount, 10_000.0, Never, "uk.md §15.2; s.228ZA(2)", S112),
    fig("relief_basic_amount", Amount, 3_600.0, Never, "uk.md §15.1; s.190(2)", S115),
    // State Pension (uk.md §11.1): the weekly full rate; later years follow the scenario's
    // uprating assumption, not the figures (§11.4).
    fig("state_pension_full_weekly", Amount, 241.30, Never, "uk.md §11.1", S71),
    // ISAs (uk.md §13).
    fig("isa_subscription_limit", Amount, 20_000.0, Never, "uk.md §13.1", S66),
    fig("lifetime_isa_subscription_limit", Amount, 4_000.0, Never, "uk.md §13.3", S92),
    fig("lifetime_isa_bonus_rate", Rate, 0.25, Never, "uk.md §13.3; para 1(1)", S94),
    fig("lifetime_isa_withdrawal_charge", Rate, 0.25, Never, "uk.md §13.3; para 5(b)", S94),
    fig("lifetime_isa_home_price_limit", Amount, 450_000.0, Never, "uk.md §13.3; para 6(3)", S94),
    fig("lifetime_isa_over_limit_charge", Rate, 0.20, Never, "uk.md §13.3, §20; reg 5", S95),
    // Capital gains tax (uk.md §14.1).
    fig("cgt_annual_exempt_amount", Amount, 3_000.0, Never, "uk.md §14.1; s.1K(2)", S102),
    fig("cgt_lower_rate", Rate, 0.18, Never, "uk.md §14.1; s.1H(3)", S99),
    fig("cgt_higher_rate", Rate, 0.24, Never, "uk.md §14.1; s.1H(3)", S99),
];

/// The figure with id `id`.
pub fn figure(id: &str) -> Option<&'static Figure> {
    FIGURES.iter().find(|f| f.id == id)
}

/// Figures that exist only through scheduled changes: property income becomes its own class from
/// 2027/28 (uk.md §2.4, §2.6).
const SCHEDULED_ONLY: &[(&str, Kind)] =
    &[("property_basic_rate", Rate), ("property_higher_rate", Rate), ("property_additional_rate", Rate)];

/// The kind of the figure `id`, built-in or scheduled only.
pub fn kind_of(id: &str) -> Option<Kind> {
    figure(id).map(|f| f.kind).or_else(|| SCHEDULED_ONLY.iter().find(|(s, _)| *s == id).map(|(_, k)| *k))
}

fn citation(source: Source, section: &str) -> Citation {
    Citation {
        document: format!("{} [{}]", source.document, source.id),
        section: section.to_owned(),
        url: Some(source.url.to_owned()),
        read: READ,
    }
}

/// The scheduled changes in law on 2026-12-02 (uk.md §2.12, §20), with the frozen thresholds held
/// to the end of their freeze and the Scottish limits [S28] holds (uk.md §9 Q2, Q4).
fn scheduled_changes() -> Vec<ScheduledChange> {
    let mut out = Vec::new();
    let mut add = |from: i32, figure: &str, value: FigureValue, source: Source, section: &str| {
        out.push(ScheduledChange {
            from_tax_year: from,
            figure: figure.to_owned(),
            value,
            source: citation(source, section),
        })
    };
    // Savings rates for 2027/28 are law (uk.md §2.6, §2.12, §9 Q1); Budget 2026's proposal is not.
    for (id, rate) in [("savings_basic_rate", 0.22), ("savings_higher_rate", 0.42), ("savings_additional_rate", 0.47)] {
        add(2027, id, FigureValue::Rate(rate), S18, "uk.md §2.6, §2.12, §9 Q1; s.5");
    }
    // Property income's own rates from 2027/28 (uk.md §2.6, §2.12).
    for (id, rate) in
        [("property_basic_rate", 0.22), ("property_higher_rate", 0.42), ("property_additional_rate", 0.47)]
    {
        add(2027, id, FigureValue::Rate(rate), S20, "uk.md §2.6, §2.12, §9 Q1; s.7");
    }
    // Thresholds frozen by statute to 2030-31 inclusive (uk.md §2.5, §2.6, §2.12, §9 Q2).
    for year in 2027..=2030 {
        add(
            year,
            "personal_allowance",
            FigureValue::Amount(12_570.0),
            S22,
            "uk.md §2.5, §2.12; s.10(3)-(4), extending FA 2021 s.5",
        );
        add(
            year,
            "basic_rate_limit",
            FigureValue::Amount(37_700.0),
            S22,
            "uk.md §2.6, §2.12; s.10(2),(4), extending FA 2021 s.5",
        );
        add(
            year,
            "savings_starting_rate_limit",
            FigureValue::Amount(5_000.0),
            S4,
            "uk.md §2.6, §2.12; s.12(3) and its modification note",
        );
    }
    // The Scottish higher, advanced and top thresholds, which [S28] assumes are maintained in cash
    // terms until 2028-29 (uk.md §2.7, §9 Q4). Not law: the lead decided to hold them as scheduled
    // changes, and the pack warns that the bands are not published.
    for year in 2027..=2028 {
        for (id, amount) in [
            ("scottish_higher_threshold", 31_092.0),
            ("scottish_advanced_threshold", 62_430.0),
            ("scottish_top_threshold", 125_140.0),
        ] {
            add(year, id, FigureValue::Amount(amount), S28, "uk.md §2.7, §9 Q4; assumed, not law");
        }
    }
    // Normal minimum pension age 57 from 6 April 2028 (uk.md §3.1, §2.12).
    add(
        2028,
        "normal_minimum_pension_age",
        FigureValue::Age { years: 57, months: 0 },
        S36,
        "uk.md §3.1; s.279(1)(a)(iii)",
    );
    out
}

/// The UK pack's figures.
#[derive(Clone, Debug)]
pub struct UkFigures {
    years: [i32; 1],
    scheduled: Vec<ScheduledChange>,
}

impl Default for UkFigures {
    fn default() -> Self {
        Self::new()
    }
}

impl UkFigures {
    /// The pack's figures.
    pub fn new() -> Self {
        Self { years: [BUILT_IN_YEAR], scheduled: scheduled_changes() }
    }
}

/// One built-in year's data.
fn built_in_data() -> PackData {
    let map: Map<String, Value> = FIGURES.iter().map(|f| (f.id.to_owned(), json!(f.value))).collect();
    PackData(Value::Object(map))
}

/// The value `value` as figure `id`, or the problem with it.
fn check_value(id: &str, value: &Value, path: &str) -> Result<f64, Issue> {
    let Some(kind) = figure(id).map(|f| f.kind) else {
        return Err(issue("unknown_figure", path, format!("Unknown figure `{id}`")));
    };
    let Some(n) = value.as_f64().filter(|n| n.is_finite()) else {
        return Err(issue("wrong_type", path, format!("`{id}` must be a number")));
    };
    let ok = match kind {
        Amount => n >= 0.0,
        Rate => (0.0..=1.0).contains(&n),
        Years => n.fract() == 0.0 && (0.0..=120.0).contains(&n),
    };
    let range = match kind {
        Amount => "zero or more",
        Rate => "a fraction from 0 to 1",
        Years => "a whole number of years from 0 to 120",
    };
    if ok { Ok(n) } else { Err(issue("out_of_range", path, format!("`{id}` must be {range}"))) }
}

/// Reads one year's figures, found at `path`: every figure of [`FIGURES`], each in range, and
/// nothing else.
pub fn read_year(data: &PackData, path: &str) -> Result<BTreeMap<&'static str, f64>, Vec<Issue>> {
    let Some(map) = data.0.as_object() else {
        return Err(vec![issue("not_an_object", path, "Expected a set of named fields".to_owned())]);
    };
    let mut issues = Vec::new();
    for key in map.keys().filter(|k| figure(k).is_none()) {
        issues.push(issue("unknown_figure", &child(path, key), format!("Unknown figure `{key}`")));
    }
    let mut out = BTreeMap::new();
    for f in FIGURES {
        match map.get(f.id) {
            None => issues.push(issue("missing_figure", &child(path, f.id), format!("Missing figure `{}`", f.id))),
            Some(value) => match check_value(f.id, value, &child(path, f.id)) {
                Ok(n) => {
                    out.insert(f.id, n);
                }
                Err(found) => issues.push(found),
            },
        }
    }
    if issues.is_empty() { Ok(out) } else { Err(issues) }
}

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

/// One year's changes: each figure changed, with its value and the built-in revision it was
/// changed against.
fn read_changes(data: &PackData, path: &str) -> Result<BTreeMap<String, (f64, u32)>, Vec<Issue>> {
    let Some(map) = data.0.as_object() else {
        return Err(vec![issue("not_an_object", path, "Expected a set of named fields".to_owned())]);
    };
    let mut issues = Vec::new();
    let revisions = read_revisions(map, path, &mut issues);
    let mut changes = BTreeMap::new();
    for (key, value) in map.iter().filter(|(k, _)| k.as_str() != "revisions") {
        // ITA 2007 s.10(5A) sets the higher rate limit from the personal allowance and the taper
        // threshold (uk.md §2.6): an edit to it would be overwritten, so it is refused.
        if figure(key).is_some_and(|f| f.indexing == HigherRateLimit) {
            let message = format!("`{key}` is derived from the personal allowance and taper threshold");
            issues.push(issue("derived_figure", &child(path, key), message));
            continue;
        }
        match (check_value(key, value, &child(path, key)), revisions.get(key)) {
            (Ok(n), Some(r)) => {
                changes.insert(key.clone(), (n, *r));
            }
            // A missing or malformed revision is already an issue.
            (Ok(_), None) => {}
            (Err(found), _) => issues.push(found),
        }
    }
    if issues.is_empty() { Ok(changes) } else { Err(issues) }
}

impl FiguresSource for UkFigures {
    fn built_in_years(&self) -> &[i32] {
        &self.years
    }

    fn built_in(&self, tax_year: i32) -> Option<Figures> {
        (tax_year == BUILT_IN_YEAR).then(|| {
            // One citation per figure (R4), in table order.
            let sources = FIGURES
                .iter()
                .map(|f| Citation { section: format!("{} ({})", f.section, f.id), ..citation(f.source, "") })
                .collect();
            Figures { pack: PACK_ID, tax_year, revision: REVISION, sources, data: built_in_data() }
        })
    }

    fn scheduled(&self) -> &[ScheduledChange] {
        &self.scheduled
    }

    /// Reads `{"years": {"2026": {"revisions": {"personal_allowance": 1}, "personal_allowance":
    /// 13000}}}`: each year names the figures changed and, in `revisions`, the built-in revision
    /// each was changed from (§8.2, #118).
    fn parse_overrides(&self, text: &str) -> Result<FigureOverrides, Vec<Issue>> {
        let root: Value = serde_json::from_str(text)
            .map_err(|e| vec![issue("figures_syntax", "", format!("The figures file is not valid JSON: {e}"))])?;
        let Some(top) = root.as_object() else {
            return Err(vec![issue("not_an_object", "", "Expected a set of named fields".to_owned())]);
        };
        let mut issues = Vec::new();
        for key in top.keys().filter(|k| k.as_str() != "years") {
            issues.push(issue("unknown_field", key, format!("Unknown field `{key}`")));
        }
        let mut years = BTreeMap::new();
        match top.get("years") {
            None => issues.push(issue("missing_field", "years", "Missing field `years`".to_owned())),
            Some(Value::Object(by_year)) => {
                for (key, value) in by_year {
                    let path = format!("years.{key}");
                    let data = PackData(value.clone());
                    let parsed = read_changes(&data, &path);
                    match key.parse::<i32>() {
                        Ok(year) => match parsed {
                            Ok(_) => {
                                years.insert(year, data);
                            }
                            Err(found) => issues.extend(found),
                        },
                        Err(_) => {
                            issues.push(issue("bad_year", &path, format!("`{key}` is not a tax year")));
                            issues.extend(parsed.err().into_iter().flatten());
                        }
                    }
                }
            }
            Some(_) => issues.push(issue("wrong_type", "years", "`years` must be a set of named years".to_owned())),
        }
        if issues.is_empty() { Ok(FigureOverrides { years }) } else { Err(issues) }
    }

    /// The built-in year with the user's values in place of its own. A figure changed against
    /// another revision keeps the user's value, with a `uk.figures_revised` warning for that figure
    /// that carries both values, unless the user's value is the built-in one (§8.2, #55, #118).
    /// Figures not changed keep the built-in JSON.
    fn apply_overrides(&self, built: &Figures, changes: &PackData) -> Result<(Figures, Vec<Warning>), Vec<Issue>> {
        let path = format!("years.{}", built.tax_year);
        let own = read_year(&built.data, "figures");
        let change = read_changes(changes, &path);
        let (own, change) = match (own, change) {
            (Ok(own), Ok(change)) => (own, change),
            (own, change) => {
                return Err(own.err().into_iter().flatten().chain(change.err().into_iter().flatten()).collect());
            }
        };
        let mut data = built.data.clone();
        let mut warnings = Vec::new();
        for (id, (value, revision)) in &change {
            let built_in = own.get(id.as_str()).copied();
            if *revision != built.revision && built_in != Some(*value) {
                warnings.push(Warning {
                    code: "uk.figures_revised",
                    period: None,
                    person: None,
                    account: None,
                    data: json!({
                        "tax_year": built.tax_year,
                        "figure": id,
                        "built_in": built_in,
                        "yours": value,
                        "changed_from_revision": revision,
                        "revision": built.revision,
                    }),
                });
            }
            if built_in != Some(*value)
                && let Some(map) = data.0.as_object_mut()
            {
                map.insert(id.clone(), json!(value));
            }
        }
        // A derived figure follows its inputs as the run's book works it out (#255), so `effective`
        // is what a run uses (docs/07 §9.2). One whose value is unchanged keeps the built-in JSON.
        for (id, value) in derived(|id| data.0.get(id).and_then(Value::as_f64)) {
            if own.get(id).copied() != Some(value)
                && let Some(map) = data.0.as_object_mut()
            {
                map.insert(id.to_owned(), json!(value));
            }
        }
        Ok((Figures { data, ..built.clone() }, warnings))
    }

    /// Later years are the last known year's figures indexed for inflation, as docs/07 §6.4 sets
    /// out, with the frozen thresholds held by scheduled changes (uk.md §2.12, §9 Q2, Q4).
    fn later_years(&self) -> LaterYears {
        LaterYears::Indexed
    }

    /// From [`FIGURES`]: each figure's [`Indexing`], as [`Indexing::info`] reads it, with its
    /// [`label`] and its [`Kind`]'s unit (#117, #224). A figure that only scheduled changes set is
    /// held once set, and is not editable: no built-in year has it for a user's file to change.
    /// How it moves and whether it is editable never depend on the label: a figure with no label
    /// is shown by its id, which the ops label test refuses.
    fn figure_info(&self, id: &str) -> Option<FigureInfo> {
        let unit = kind_of(id)?.unit();
        let label = label(id).unwrap_or(id);
        Some(match figure(id) {
            Some(f) => f.indexing.info(label, unit),
            None => FigureInfo { label: label.to_owned(), unit, indexing: FigureIndexing::Held, editable: false },
        })
    }
    /// uk.md §21's cited defaults ([`crate::defaults`]).
    fn default_assumptions(&self, figures_year: i32) -> DefaultAssumptions {
        crate::defaults::default_assumptions(figures_year)
    }

    /// uk.md §22's life expectancy default ([`crate::defaults`]).
    fn life_expectancy(&self, figures_year: i32, birth_year: i32) -> Option<LifeExpectancyDefault> {
        crate::defaults::life_expectancy(figures_year, birth_year)
    }
}
