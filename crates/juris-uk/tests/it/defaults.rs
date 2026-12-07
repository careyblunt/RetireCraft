//! The life expectancy default (docs/rules/uk.md §22.7, #401). The expected ages are §22.7's, from the cited ONS table
//! (R21).

use retirecraft_juris_uk::defaults::{blended_age, life_expectancy};

const YEAR: i32 = 2026;

fn age_at_death(age: i32) -> Option<u8> {
    life_expectancy(YEAR, YEAR - age).map(|d| d.age)
}

#[test]
fn the_default_matches_the_rules_table() {
    // uk.md §22.3 and §22.7: the blends 85.705, 86.015, 86.515, 87.19 and 88.285 to the nearest year.
    for (age, expected) in [(55, 86), (60, 86), (65, 87), (70, 87), (75, 88)] {
        assert_eq!(age_at_death(age), Some(expected), "aged {age} in {YEAR}");
    }
}

#[test]
fn only_ages_18_to_100_have_a_default() {
    assert!((18..=100).all(|age| age_at_death(age).is_some_and(|d| i32::from(d) > age)));
    for age in [17, 101, -1] {
        assert_eq!(age_at_death(age), None, "aged {age}");
    }
    assert_eq!(life_expectancy(YEAR, i32::MIN), None, "no overflow");
    // The table is the 2026 column: another figures year has none until the figures procedure adds it (R4).
    assert_eq!(life_expectancy(YEAR + 1, YEAR + 1 - 65), None);
}

#[test]
fn an_exact_half_rounds_up_and_less_than_half_down() {
    // No 2026 value is exactly halfway (§22.7), so the rule is checked on made-up inputs: 65 + (20 + 21) / 2 = 85.5.
    assert_eq!(blended_age(65, 20.0, 21.0), Some(86));
    assert_eq!(blended_age(65, 20.0, 20.98), Some(85));
    assert_eq!(blended_age(65, 20.0, 21.02), Some(86));
    // Figures no table holds give no age rather than overflow (R19).
    assert_eq!(blended_age(65, f64::MAX, f64::MAX), None);
    assert_eq!(blended_age(65, 200.0, 200.0), None);
}
