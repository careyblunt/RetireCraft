//! The figures (docs/07 §6.4, §8.2; uk.md §2.12, §20): citations, the override round trip, and
//! how later years are filled. Values named here are the ones uk.md cites (R21).

use retirecraft_core::{FigureOverrides, Jurisdiction, LaterYears, figures_timeline};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::book::Book;
use retirecraft_juris_uk::figures::{BUILT_IN_YEAR, FIGURES};
use serde_json::Value;

use crate::fixture::figures;

fn overrides(pack: &UkPack, text: &str) -> FigureOverrides {
    let parsed = pack.figures().parse_overrides(text);
    assert!(parsed.is_ok(), "{text}: {parsed:?}");
    parsed.unwrap_or_default()
}

#[test]
fn every_built_in_figure_carries_its_own_citation() {
    let pack = UkPack::new();
    let built = pack.figures().built_in(BUILT_IN_YEAR).unwrap();
    let data = built.data.0.as_object().unwrap();
    assert_eq!(data.len(), built.sources.len(), "one citation per figure (R4)");
    for f in FIGURES {
        assert!(data.contains_key(f.id));
        assert!(built.sources.iter().any(|c| c.section.contains(f.id) && c.section.contains("uk.md §")), "{}", f.id);
    }
    assert!(pack.figures().scheduled().iter().all(|c| c.source.section.contains("uk.md §")));
    assert_eq!(pack.figures().later_years(), LaterYears::Indexed);
}

#[test]
fn a_changed_figure_round_trips_and_marks_the_timeline_edited() {
    let pack = UkPack::new();
    let text = r#"{ "years": { "2026": { "revision": 1, "personal_allowance": 13000 } } }"#;
    let (timeline, warnings) = figures_timeline(pack.figures(), &overrides(&pack, text)).unwrap();
    assert!(timeline.edited);
    assert!(warnings.is_empty(), "made against the current revision: {warnings:?}");
    let year = &timeline.known[&BUILT_IN_YEAR];
    assert_eq!(year.data.0.get("personal_allowance").and_then(Value::as_f64), Some(13000.0));
    // Everything else is the built-in JSON.
    let built = pack.figures().built_in(BUILT_IN_YEAR).unwrap();
    for (key, value) in built.data.0.as_object().unwrap().iter().filter(|(k, _)| k.as_str() != "personal_allowance") {
        assert_eq!(year.data.0.get(key), Some(value), "{key}");
    }
}

#[test]
fn a_change_to_the_built_in_value_is_no_edit() {
    let pack = UkPack::new();
    let built = figures(&pack).known[&BUILT_IN_YEAR].data.0["basic_rate_limit"].clone();
    let text = format!(r#"{{ "years": {{ "2026": {{ "revision": 1, "basic_rate_limit": {built} }} }} }}"#);
    let (timeline, _) = figures_timeline(pack.figures(), &overrides(&pack, &text)).unwrap();
    assert!(!timeline.edited);
}

#[test]
fn a_change_against_another_revision_keeps_the_user_s_value_with_both_in_a_warning() {
    let pack = UkPack::new();
    let text = r#"{ "years": { "2026": { "revision": 0, "isa_subscription_limit": 25000 } } }"#;
    let (timeline, warnings) = figures_timeline(pack.figures(), &overrides(&pack, text)).unwrap();
    assert_eq!(
        timeline.known[&BUILT_IN_YEAR].data.0.get("isa_subscription_limit").and_then(Value::as_f64),
        Some(25000.0)
    );
    let w = warnings.iter().find(|w| w.code == "uk.figures_revised").unwrap();
    assert_eq!(w.data["yours"].as_f64(), Some(25000.0));
    assert!(w.data["built_in"].as_f64().is_some_and(|b| b != 25000.0));
}

#[test]
fn a_bad_figures_file_is_refused_with_paths() {
    let pack = UkPack::new();
    let cases = [
        (r#"{ "years": { "2026": { "revision": 1, "no_such_figure": 1 } } }"#, "years.2026.no_such_figure"),
        (r#"{ "years": { "2026": { "revision": 1, "basic_rate": 1.5 } } }"#, "years.2026.basic_rate"),
        (r#"{ "years": { "2026": { "personal_allowance": 1 } } }"#, "years.2026.revision"),
        (r#"{ "years": { "x": { "revision": 1 } } }"#, "years.x"),
        (r#"{ "years": {}, "extra": 1 }"#, "extra"),
    ];
    for (text, path) in cases {
        let issues = pack.figures().parse_overrides(text).unwrap_err();
        assert!(issues.iter().any(|i| i.path == path && i.code.starts_with("uk.")), "{text}: {issues:?}");
    }
    // A year with no built-in figures is never invented (docs/07 §6.4).
    let later = overrides(&pack, r#"{ "years": { "2027": { "revision": 1, "basic_rate": 0.2 } } }"#);
    let issues = figures_timeline(pack.figures(), &later).unwrap_err();
    assert!(issues.iter().any(|i| i.code == "figures_year_unknown"));
}

fn book(held: bool) -> Book {
    let pack = UkPack::new();
    let built = Book::new(&figures(&pack), |_| 1.03, held, 2040);
    assert!(built.is_ok(), "{built:?}");
    built.unwrap_or_default()
}

#[test]
fn frozen_thresholds_hold_to_2030_31_and_then_index_rounded_up_to_their_step() {
    let b = book(false);
    let pa = |y| b.get(y, "personal_allowance").unwrap();
    let brl = |y| b.get(y, "basic_rate_limit").unwrap();
    // uk.md §2.5, §2.6, §2.12: frozen up to and including 2030-31.
    for year in 2026..=2030 {
        assert_eq!(pa(year), pa(2026), "{year}");
        assert_eq!(brl(year), brl(2026), "{year}");
    }
    assert!(pa(2031) > pa(2030) && pa(2031) % 10.0 == 0.0, "s.57: up to a multiple of £10, {}", pa(2031));
    assert!(pa(2031) >= pa(2030) * 1.03, "rounded up, not down");
    assert!(brl(2031) > brl(2030) && brl(2031) % 100.0 == 0.0, "s.21(3): a multiple of £100, {}", brl(2031));
    // s.10(5A): the higher rate limit follows the allowance.
    assert_eq!(b.get(2031, "higher_rate_limit"), Some(2.0 * pa(2031) + b.get(2031, "taper_threshold").unwrap()));
    // No indexation provision: held flat (uk.md §20, §9 Q16).
    for id in ["taper_threshold", "annual_allowance", "isa_subscription_limit", "lump_sum_allowance"] {
        assert_eq!(b.get(2040, id), b.get(2026, id), "{id}");
    }
}

#[test]
fn a_scenario_that_holds_the_freeze_holds_only_what_the_law_indexes() {
    let b = book(true);
    assert_eq!(b.get(2040, "personal_allowance"), b.get(2026, "personal_allowance"));
    // uk.md §2.7: the Scottish limits are indexed by the pack, not frozen by statute.
    assert!(b.get(2040, "scottish_basic_threshold") > b.get(2026, "scottish_basic_threshold"));
}

#[test]
fn the_higher_rate_limit_follows_an_edited_personal_allowance_and_is_not_edited_itself() {
    let pack = UkPack::new();
    let text = r#"{ "years": { "2026": { "revision": 1, "personal_allowance": 13000 } } }"#;
    let (timeline, _) = figures_timeline(pack.figures(), &overrides(&pack, text)).unwrap();
    let edited = Book::new(&timeline, |_| 1.0, false, 2026).unwrap();
    let built = book(false);
    assert!(edited.get(2026, "higher_rate_limit") > built.get(2026, "higher_rate_limit"));
    let text = r#"{ "years": { "2026": { "revision": 1, "higher_rate_limit": 130000 } } }"#;
    let issues = pack.figures().parse_overrides(text).unwrap_err();
    assert!(issues.iter().any(|i| i.code == "uk.derived_figure"), "{issues:?}");
}

#[test]
fn scheduled_changes_take_effect_in_their_year_and_stay() {
    let b = book(false);
    // uk.md §2.6, §9 Q1: the savings rates in law for 2027/28.
    assert_eq!(b.get(2027, "savings_basic_rate"), Some(0.22));
    assert!(b.get(2026, "savings_basic_rate") < b.get(2027, "savings_basic_rate"));
    assert_eq!(b.get(2035, "savings_basic_rate"), b.get(2027, "savings_basic_rate"));
    assert_eq!(b.get(2026, "property_basic_rate"), None, "property income has no rates of its own in 2026/27");
    assert_eq!(b.get(2027, "property_basic_rate"), Some(0.22));
    // uk.md §3.1: 55, then 57 from 2028/29.
    assert_eq!(b.get(2027, "normal_minimum_pension_age"), Some(55.0));
    assert_eq!(b.get(2028, "normal_minimum_pension_age"), Some(57.0));
    // uk.md §2.7, §9 Q4: the Scottish limits [S28] holds stay flat, the rest are indexed.
    for id in ["scottish_higher_threshold", "scottish_advanced_threshold", "scottish_top_threshold"] {
        assert_eq!(b.get(2028, id), b.get(2026, id), "{id}");
        assert!(b.get(2029, id) > b.get(2028, id), "{id}");
    }
    assert!(b.get(2027, "scottish_basic_threshold") > b.get(2026, "scottish_basic_threshold"));
    // Rates are never indexed.
    assert_eq!(b.get(2040, "basic_rate"), b.get(2026, "basic_rate"));
}

#[test]
fn the_tax_year_is_labelled_with_a_slash() {
    assert_eq!(UkPack::new().tax_year_label(2026), "2026/27");
    assert_eq!(UkPack::new().tax_year_label(2099), "2099/00");
}
