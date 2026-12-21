//! The US pack's cited defaults for a new plan (docs/07 §11.8, #593): the default assumptions of
//! `docs/rules/us.md` §20 and the life expectancy default of §21. They are figures data, like the
//! rest of the built-in year (R4), and are kept as the UK pack keeps its own:
//! - a figures year's defaults are kept, by year, for as long as that year is built in, so a
//!   scenario that cites them stays checkable;
//! - a year's default value is never changed in place. A new value comes with a new figures year
//!   or a new source id, otherwise one stored `Cited` source would stand for two values.
//!
//! Each figure comes from the cited publication, never from whoever wrote the code (R21). They are
//! starting values the user can change, not advice (R17). The sources are US federal works and need
//! no `ATTRIBUTION.md` row.

use retirecraft_core::model::assumptions::PerTier;
use retirecraft_core::{CitedDefault, DefaultAssumptions, DefaultSource, LifeExpectancyDefault};

/// The figures year the default assumptions belong to (us.md §20).
pub const ASSUMPTIONS_YEAR: i32 = 2026;

/// The figures year the life table serves (us.md §21.3). The table is a period table with no
/// calendar-year column, so the one table serves the built-in year until NCHS publishes the next
/// edition and the figures procedure replaces it (R4).
pub const LIFE_TABLE_YEAR: i32 = 2026;

/// Inflation's source: the Trustees' intermediate ultimate CPI-W assumption, 2.40% (us.md §20.2,
/// Q63) [S145 pp. 12, 113].
const S145_INFLATION: DefaultSource = DefaultSource {
    id: "S145",
    title: "Social Security Trustees Report 2026, section V.B.1: the intermediate assumption for the yearly rise in the CPI-W, the index the cost-of-living increase follows",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The most cautious tier's source: the Trustees' intermediate ultimate nominal interest rate on new
/// trust fund securities, 4.7%, a Treasury rate (us.md §20.3, Q64) [S145 p. 123].
const S145_TREASURY: DefaultSource = DefaultSource {
    id: "S145",
    title: "Social Security Trustees Report 2026, section V.B.7: the intermediate assumption for the long-run nominal interest rate on US Treasury securities issued to the trust funds, before any fee",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The survivor spending share's source: the Census Bureau's Supplemental Poverty Measure equivalence
/// scale, in which two adults count 1.41 times one; one adult's share, 1 / 1.41, is our own division
/// (us.md §20.4, Q65) [S149 §4.2.1].
const S149: DefaultSource = DefaultSource {
    id: "S149",
    title: "Census Bureau, Supplemental Poverty Measure technical documentation, section 4.2.1: the equivalence scale, in which two adults count 1.41 times one (the share for one adult is the app's own division of that figure)",
    figures_year: ASSUMPTIONS_YEAR,
};

/// The life table's source (us.md §21.1, Q66) [S147].
const S147: DefaultSource = DefaultSource {
    id: "S147",
    title: "NCHS, United States Life Tables, 2024, Table 1 (total population): a period table, which assumes the death rates of 2024 continue",
    figures_year: LIFE_TABLE_YEAR,
};

/// The default assumptions of us.md §20: inflation 2.4% and the most cautious tier's return 4.7%, a
/// Treasury rate. Every other tier's return, all volatility and the correlation have no default
/// (§20.3). The survivor spending share is 0.71 (§20.4).
pub fn default_assumptions(figures_year: i32) -> DefaultAssumptions {
    if figures_year != ASSUMPTIONS_YEAR {
        return DefaultAssumptions::default();
    }
    DefaultAssumptions {
        inflation: Some(CitedDefault { value: 0.024, source: S145_INFLATION }),
        returns: PerTier {
            very_conservative: Some(CitedDefault { value: 0.047, source: S145_TREASURY }),
            ..PerTier::default()
        },
        volatility: PerTier::default(),
        correlation: None,
        survivor_expense_factor: Some(CitedDefault { value: 0.71, source: S149 }),
    }
}

/// eₓ, the average further years of life at exact age x, for the total population, as published in
/// [S147] Table 1 (column eₓ, spreadsheet `Table01.xlsx`), ages 18 to 100 (us.md §21.3), to the two
/// places the report prints: `(x, eₓ)`. The last row of the table is "100 and over".
pub const TOTAL_EX_2024: [(u8, f64); 83] = [
    (18, 61.67),
    (19, 60.71),
    (20, 59.75),
    (21, 58.79),
    (22, 57.83),
    (23, 56.88),
    (24, 55.93),
    (25, 54.98),
    (26, 54.03),
    (27, 53.09),
    (28, 52.14),
    (29, 51.20),
    (30, 50.26),
    (31, 49.32),
    (32, 48.39),
    (33, 47.45),
    (34, 46.53),
    (35, 45.60),
    (36, 44.67),
    (37, 43.75),
    (38, 42.83),
    (39, 41.91),
    (40, 41.00),
    (41, 40.09),
    (42, 39.18),
    (43, 38.28),
    (44, 37.37),
    (45, 36.47),
    (46, 35.57),
    (47, 34.67),
    (48, 33.78),
    (49, 32.89),
    (50, 32.01),
    (51, 31.14),
    (52, 30.26),
    (53, 29.40),
    (54, 28.54),
    (55, 27.69),
    (56, 26.84),
    (57, 26.01),
    (58, 25.18),
    (59, 24.36),
    (60, 23.55),
    (61, 22.76),
    (62, 21.97),
    (63, 21.19),
    (64, 20.42),
    (65, 19.66),
    (66, 18.91),
    (67, 18.17),
    (68, 17.43),
    (69, 16.70),
    (70, 15.98),
    (71, 15.27),
    (72, 14.56),
    (73, 13.87),
    (74, 13.18),
    (75, 12.51),
    (76, 11.85),
    (77, 11.20),
    (78, 10.57),
    (79, 9.96),
    (80, 9.36),
    (81, 8.79),
    (82, 8.24),
    (83, 7.71),
    (84, 7.20),
    (85, 6.71),
    (86, 6.24),
    (87, 5.80),
    (88, 5.38),
    (89, 4.99),
    (90, 4.62),
    (91, 4.28),
    (92, 3.97),
    (93, 3.68),
    (94, 3.41),
    (95, 3.16),
    (96, 2.94),
    (97, 2.73),
    (98, 2.55),
    (99, 2.38),
    (100, 2.22),
];

/// The default age for a person of exact age `age` whose eₓ is `ex` (us.md §21.3): x + eₓ, rounded
/// to the nearest whole year, an exact half rounding up. The arithmetic is done in hundredths, the
/// precision NCHS prints, so a half is exact. `None` if the age does not fit.
pub fn age_at_death(age: u8, ex: f64) -> Option<u8> {
    // A value too large for `i64` saturates; the checked sum below then gives `None`.
    let hundredths = (ex * 100.0).round() as i64;
    let total = (100 * i64::from(age)).checked_add(hundredths)?;
    u8::try_from(total.checked_add(50)?.div_euclid(100)).ok()
}

/// The default life expectancy age for a person born in `birth_year`, in the figures year
/// `figures_year` (us.md §21.3): their age is `figures_year − birth_year`, and only an age from 18
/// to 100, the ages the table holds, has a default.
pub fn life_expectancy(figures_year: i32, birth_year: i32) -> Option<LifeExpectancyDefault> {
    if figures_year != LIFE_TABLE_YEAR {
        return None;
    }
    let age = u8::try_from(figures_year.checked_sub(birth_year)?).ok()?;
    let (_, ex) = TOTAL_EX_2024.iter().find(|(x, _)| *x == age)?;
    Some(LifeExpectancyDefault { age: age_at_death(age, *ex)?, source: S147 })
}
