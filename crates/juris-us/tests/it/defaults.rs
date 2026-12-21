//! The cited defaults for a new plan (docs/rules/us.md §20, §21, #593). The expected figures are those of §20.5 and the
//! Table 1 column of §21.3, from the cited Trustees, Census and NCHS publications (R21).

use retirecraft_core::Jurisdiction;
use retirecraft_juris_us::UsPack;
use retirecraft_juris_us::defaults::{age_at_death, default_assumptions, life_expectancy};

const YEAR: i32 = 2026;

#[test]
fn the_defaults_are_the_rules_figures_and_only_those() {
    let d = default_assumptions(YEAR);
    // us.md §20.5, as the lead ruled: inflation 2.4% [S145], the most cautious tier 4.7% [S145], survivor 0.71 [S149].
    assert_eq!(d.inflation.map(|c| (c.value, c.source.id)), Some((0.024, "S145")));
    assert_eq!(d.returns.very_conservative.map(|c| (c.value, c.source.id)), Some((0.047, "S145")));
    assert_eq!(d.survivor_expense_factor.map(|c| (c.value, c.source.id)), Some((0.71, "S149")));
    // Every other tier's return, all volatility and the correlation have no default (§20.3).
    assert!(d.returns.very_aggressive.is_none() && d.returns.aggressive.is_none());
    assert!(d.returns.moderate.is_none() && d.returns.conservative.is_none());
    assert!(
        d.volatility.very_aggressive.is_none()
            && d.volatility.aggressive.is_none()
            && d.volatility.moderate.is_none()
            && d.volatility.conservative.is_none()
            && d.volatility.very_conservative.is_none()
    );
    assert!(d.correlation.is_none());
}

#[test]
fn each_default_says_what_it_is_and_where_it_is_the_apps_own_working() {
    let d = default_assumptions(YEAR);
    let titles = [
        d.inflation.map(|c| c.source.title),
        d.returns.very_conservative.map(|c| c.source.title),
        d.survivor_expense_factor.map(|c| c.source.title),
        life_expectancy(YEAR, YEAR - 65).map(|l| l.source.title),
    ];
    assert!(titles.iter().all(|t| t.is_some_and(|t| !t.is_empty())), "{titles:?}");
    let [_, treasury, survivor, life] = titles.map(Option::unwrap_or_default);
    assert!(treasury.contains("Treasury"), "{treasury}");
    assert!(survivor.contains("own division"), "{survivor}");
    assert!(life.contains("period"), "{life}");
}

#[test]
fn a_year_that_is_not_built_in_has_no_defaults() {
    // A year's defaults belong to its figures; a new year brings its own through the figures procedure (R4).
    for year in [YEAR - 1, YEAR + 1] {
        let d = default_assumptions(year);
        assert!(d.inflation.is_none() && d.returns.very_conservative.is_none() && d.survivor_expense_factor.is_none());
        assert_eq!(life_expectancy(year, year - 65), None);
    }
}

#[test]
fn the_pack_hands_its_defaults_to_the_core() {
    let pack = UsPack::new();
    let figures = pack.figures();
    assert!(figures.default_assumptions(YEAR).inflation.is_some());
    assert!(figures.life_expectancy(YEAR, YEAR - 65).is_some());
}

#[test]
fn the_life_expectancy_matches_the_rules_table() {
    // us.md §21.3, the "default from Table 1" column: ages 36, 55, 60, 64, 65, 70 and 75 in 2026.
    for (age, expected) in [(36, 81), (55, 83), (60, 84), (64, 84), (65, 85), (70, 86), (75, 88)] {
        assert_eq!(life_expectancy(YEAR, YEAR - age).map(|l| l.age), Some(expected), "aged {age} in {YEAR}");
    }
}

#[test]
fn only_ages_18_to_100_have_a_default_and_each_outlives_its_age() {
    for age in 18..=100 {
        let default = life_expectancy(YEAR, YEAR - age).map(|l| i32::from(l.age));
        assert!(default.is_some_and(|d| d > age), "aged {age}: {default:?}");
    }
    for age in [17, 101, -1] {
        assert_eq!(life_expectancy(YEAR, YEAR - age), None, "aged {age}");
    }
    assert_eq!(life_expectancy(YEAR, i32::MIN), None, "no overflow");
}

#[test]
fn an_exact_half_rounds_up_and_less_than_half_down() {
    // No 2024 value is exactly halfway (us.md §21.3), so the rule is checked on made-up inputs.
    assert_eq!(age_at_death(65, 20.5), Some(86));
    assert_eq!(age_at_death(65, 20.49), Some(85));
    assert_eq!(age_at_death(65, 20.51), Some(86));
    assert_eq!(age_at_death(65, f64::MAX), None);
}
