//! The UK pack's cited defaults for a new plan (docs/07 §11.8, #401, #431): the default assumptions
//! of `docs/rules/uk.md` §21, the survivor spending share of §21.7 among them, and the life
//! expectancy default of §22. They are figures data, like the
//! rest of the built-in year (R4), and change only through the yearly figures procedure:
//! - a figures year's defaults are kept, by year, for as long as that year is built in, so a
//!   scenario that cites them stays checkable;
//! - a year's default value is never changed in place. A new value comes with a new figures year
//!   or a new source id; otherwise one stored `Cited` source would stand for two values, and a copy
//!   of a scenario citing the old one would be refused. A built-in year's `revision` is raised for
//!   a correction of figures already shipped, not for a first shipment of defaults (so not for #614's).
//!
//! Each figure comes from the cited publication,
//! never from whoever wrote the code (R21). They are starting values the user can change, not
//! advice (R17).
//!
//! The volatilities and the correlation are the app's own working from the Jordà-Schularick-Taylor Macrohistory Database,
//! CC BY-NC-SA 4.0 (uk.md §24.2; `ATTRIBUTION.md`).
//!
//! The life expectancy table is Office for National Statistics data. Contains public sector
//! information licensed under the Open Government Licence v3.0 (uk.md §22.6, R24).

use retirecraft_core::model::assumptions::PerTier;
use retirecraft_core::{CitedDefault, DefaultAssumptions, DefaultSource, LifeExpectancyDefault};

/// The figures year the default assumptions belong to (uk.md §21.6).
pub const ASSUMPTIONS_YEAR: i32 = 2026;

/// The calendar year of the life table's column, which is the figures year it serves (uk.md
/// §22.7).
pub const LIFE_TABLE_YEAR: i32 = 2026;

/// Inflation's source: the Bank of England's 2% CPI target in the Chancellor's remit (uk.md §21.3,
/// §21.6 decision 2) [S150].
const S150: DefaultSource = DefaultSource {
    id: "S150",
    title: "HM Treasury, Remit for the Monetary Policy Committee, Budget 2026: the Bank of England's 2% CPI inflation target",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The moderate tier's source: the FCA's intermediate projection rate (uk.md §21.3, §21.6 decision
/// 1) [S143].
const S143: DefaultSource = DefaultSource {
    id: "S143",
    title: "FCA Handbook, COBS 13 Annex 2 2.3R: the intermediate projection rate",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The survivor spending share's source: DWP's HBAI before-housing-costs equivalence scale, on which a single adult
/// counts 0.67 of a couple (uk.md §21.7, the lead's decision) [S170 §8, Table 4].
const S170: DefaultSource = DefaultSource {
    id: "S170",
    title: "DWP, Households Below Average Income: Background Information and Methodology report FYE 2025, §8, Table 4: the before-housing-costs equivalence scale",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The life table's source (uk.md §22.2, §22.7) [S154].
const S154: DefaultSource = DefaultSource {
    id: "S154",
    title: "ONS, Expectation of life, principal projection, UK, 2024-based: males and females cohort ex",
    figures_year: LIFE_TABLE_YEAR,
};

/// A tier's return other than the moderate one, worked out from the FCA review's asset-class midpoints in the tier's mix
/// (uk.md §24.3) [S146].
const fn s146(title: &'static str) -> DefaultSource {
    DefaultSource { id: "S146", title, figures_year: ASSUMPTIONS_YEAR }
}

const S146_VERY_CONSERVATIVE: DefaultSource = s146(
    "the app's own working from FCA Economics Department and PwC, Rates of return for FCA prescribed projections (2017), Table 1: the nominal midpoints of UK government bonds, corporate bonds, property and cash, held with no equities; before charges",
);
const S146_CONSERVATIVE: DefaultSource = s146(
    "the app's own working from FCA Economics Department and PwC, Rates of return for FCA prescribed projections (2017), Table 1: the nominal midpoints of its asset classes, with 30% in equities; before charges",
);
const S146_AGGRESSIVE: DefaultSource = s146(
    "the app's own working from FCA Economics Department and PwC, Rates of return for FCA prescribed projections (2017), Table 1: the nominal midpoints of its asset classes, with 80% in equities; before charges",
);
const S146_VERY_AGGRESSIVE: DefaultSource = s146(
    "FCA Economics Department and PwC, Rates of return for FCA prescribed projections (2017), Table 1: the nominal midpoint for UK and overseas equities, all in equities; before charges",
);

/// Volatility's and the correlation's source: UK yearly returns, 1871-2020, from the JST database (uk.md §24.4, §24.5)
/// [S171].
const fn s171(title: &'static str) -> DefaultSource {
    DefaultSource { id: "S171", title, figures_year: ASSUMPTIONS_YEAR }
}

const S171_VOLATILITY_0: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the standard deviation of yearly nominal government bond returns, no equities. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);
const S171_VOLATILITY_30: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the standard deviation of yearly nominal returns, 30% equities and 70% government bonds, rebalanced yearly. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);
const S171_VOLATILITY_60: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the standard deviation of yearly nominal returns, 60% equities and 40% government bonds, rebalanced yearly. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);
const S171_VOLATILITY_80: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the standard deviation of yearly nominal returns, 80% equities and 20% government bonds, rebalanced yearly. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);
const S171_VOLATILITY_100: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the standard deviation of yearly nominal UK equity returns, all in equities. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);
const S171_CORRELATION: DefaultSource = s171(
    "the app's own working from the Jordà-Schularick-Taylor Macrohistory Database, release 6 (UK, 1871-2020): the mean of the correlations between the five tiers' yearly returns, one value for every pair. Data: Jordà, Knoll, Kuvshinov, Schularick and Taylor, The Rate of Return on Everything, 1870-2015, Quarterly Journal of Economics 134(3); CC BY-NC-SA 4.0",
);

/// The default assumptions of uk.md §21.3 and §24: inflation 2.0%, a return, a volatility for every tier and one
/// correlation. The returns are 2.8, 3.9, 5.0, 5.8 and 6.5% and the volatilities 10.4, 11.3, 14.0, 16.5 and 19.3%, from
/// the most cautious tier to the most adventurous (§24.6); the correlation is 0.82. The survivor spending share is 0.67
/// (§21.7).
pub fn default_assumptions(figures_year: i32) -> DefaultAssumptions {
    if figures_year != ASSUMPTIONS_YEAR {
        return DefaultAssumptions::default();
    }
    let at = |value: f64, source: DefaultSource| Some(CitedDefault { value, source });
    DefaultAssumptions {
        inflation: at(0.02, S150),
        returns: PerTier {
            very_conservative: at(0.028, S146_VERY_CONSERVATIVE),
            conservative: at(0.039, S146_CONSERVATIVE),
            moderate: at(0.05, S143),
            aggressive: at(0.058, S146_AGGRESSIVE),
            very_aggressive: at(0.065, S146_VERY_AGGRESSIVE),
        },
        volatility: PerTier {
            very_conservative: at(0.104, S171_VOLATILITY_0),
            conservative: at(0.113, S171_VOLATILITY_30),
            moderate: at(0.14, S171_VOLATILITY_60),
            aggressive: at(0.165, S171_VOLATILITY_80),
            very_aggressive: at(0.193, S171_VOLATILITY_100),
        },
        correlation: at(0.82, S171_CORRELATION),
        survivor_expense_factor: at(0.67, S170),
    }
}

/// eₓ, the average further years of life at exact age x, for males and females, as published in
/// S154's "males cohort ex" and "females cohort ex" tabs, column 2026, ages 18 to 100 (uk.md §22.2,
/// §22.7 decision 4): `(x, male eₓ, female eₓ)`. Contains public sector information licensed under
/// the Open Government Licence v3.0.
pub const COHORT_EX_2026: [(u8, f64, f64); 83] = [
    (18, 67.79, 71.25),
    (19, 66.71, 70.17),
    (20, 65.64, 69.09),
    (21, 64.57, 68.01),
    (22, 63.49, 66.93),
    (23, 62.42, 65.85),
    (24, 61.35, 64.77),
    (25, 60.28, 63.69),
    (26, 59.21, 62.61),
    (27, 58.14, 61.54),
    (28, 57.08, 60.47),
    (29, 56.01, 59.40),
    (30, 54.94, 58.33),
    (31, 53.87, 57.25),
    (32, 52.80, 56.18),
    (33, 51.73, 55.11),
    (34, 50.65, 54.03),
    (35, 49.58, 52.97),
    (36, 48.52, 51.90),
    (37, 47.46, 50.84),
    (38, 46.40, 49.77),
    (39, 45.34, 48.71),
    (40, 44.29, 47.65),
    (41, 43.25, 46.60),
    (42, 42.20, 45.54),
    (43, 41.15, 44.50),
    (44, 40.11, 43.46),
    (45, 39.09, 42.43),
    (46, 38.06, 41.40),
    (47, 37.04, 40.37),
    (48, 36.02, 39.35),
    (49, 35.00, 38.33),
    (50, 33.98, 37.31),
    (51, 32.98, 36.31),
    (52, 31.98, 35.30),
    (53, 31.00, 34.31),
    (54, 30.03, 33.32),
    (55, 29.08, 32.33),
    (56, 28.15, 31.36),
    (57, 27.22, 30.39),
    (58, 26.30, 29.43),
    (59, 25.39, 28.48),
    (60, 24.50, 27.53),
    (61, 23.62, 26.58),
    (62, 22.75, 25.64),
    (63, 21.88, 24.71),
    (64, 21.02, 23.78),
    (65, 20.17, 22.86),
    (66, 19.33, 21.93),
    (67, 18.49, 21.02),
    (68, 17.66, 20.12),
    (69, 16.84, 19.23),
    (70, 16.03, 18.35),
    (71, 15.24, 17.50),
    (72, 14.46, 16.66),
    (73, 13.72, 15.84),
    (74, 13.00, 15.03),
    (75, 12.32, 14.25),
    (76, 11.66, 13.48),
    (77, 11.01, 12.73),
    (78, 10.36, 11.98),
    (79, 9.71, 11.25),
    (80, 9.07, 10.52),
    (81, 8.44, 9.81),
    (82, 7.83, 9.13),
    (83, 7.25, 8.47),
    (84, 6.70, 7.85),
    (85, 6.19, 7.26),
    (86, 5.73, 6.70),
    (87, 5.30, 6.18),
    (88, 4.90, 5.69),
    (89, 4.52, 5.22),
    (90, 4.16, 4.79),
    (91, 3.81, 4.38),
    (92, 3.48, 3.99),
    (93, 3.18, 3.64),
    (94, 2.91, 3.31),
    (95, 2.66, 3.02),
    (96, 2.43, 2.75),
    (97, 2.22, 2.50),
    (98, 2.03, 2.28),
    (99, 1.86, 2.08),
    (100, 1.70, 1.89),
];

/// The default age for a person of exact age `age` whose male and female eₓ are `male_ex` and
/// `female_ex` (uk.md §22.7 decision 1): the simple average of the two expected ages at death,
/// x + eₓ, rounded to the nearest whole year, an exact half rounding up. The arithmetic is done in
/// hundredths, the precision ONS publishes, so a half is exact. `None` if the age does not fit.
pub fn blended_age(age: u8, male_ex: f64, female_ex: f64) -> Option<u8> {
    // A value too large for `i64` saturates; the checked sums below then give `None`.
    let hundredths = |ex: f64| (ex * 100.0).round() as i64;
    // Twice the average, in hundredths: (x + male eₓ) + (x + female eₓ).
    let twice = (200 * i64::from(age)).checked_add(hundredths(male_ex))?.checked_add(hundredths(female_ex))?;
    // The nearest whole year of `twice / 200`, a half rounding up.
    u8::try_from(twice.checked_add(100)?.div_euclid(200)).ok()
}

/// The default life expectancy age for a person born in `birth_year`, in the figures year
/// `figures_year` (uk.md §22.7): their age is `figures_year − birth_year` (decision 5), and only an
/// age from 18 to 100, the ages the table holds, has a default; ONS's sheets stop at
/// 100 (§22.3.2).
pub fn life_expectancy(figures_year: i32, birth_year: i32) -> Option<LifeExpectancyDefault> {
    if figures_year != LIFE_TABLE_YEAR {
        return None;
    }
    let age = u8::try_from(figures_year.checked_sub(birth_year)?).ok()?;
    let (_, male, female) = COHORT_EX_2026.iter().find(|(x, _, _)| *x == age)?;
    Some(LifeExpectancyDefault { age: blended_age(age, *male, *female)?, source: S154 })
}
