//! The figures (docs/07 §6.4, §8.2; uk.md §2.12, §20): citations, the override round trip, and
//! how later years are filled. Values named here are the ones uk.md cites (R21).

use retirecraft_core::{FigureIndexing, FigureOverrides, Jurisdiction, LaterYears, figures_timeline};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::book::Book;
use retirecraft_juris_uk::figures::{BUILT_IN_YEAR, FIGURES, REVISION};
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
    let text = r#"{ "years": { "2026": { "revisions": { "personal_allowance": 1 }, "personal_allowance": 13000 } } }"#;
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
    let text = format!(
        r#"{{ "years": {{ "2026": {{ "revisions": {{ "basic_rate_limit": 1 }}, "basic_rate_limit": {built} }} }} }}"#
    );
    let (timeline, _) = figures_timeline(pack.figures(), &overrides(&pack, &text)).unwrap();
    assert!(!timeline.edited);
}

#[test]
fn a_change_against_another_revision_keeps_the_user_s_value_with_both_in_a_warning() {
    let pack = UkPack::new();
    let text =
        r#"{ "years": { "2026": { "revisions": { "isa_subscription_limit": 0 }, "isa_subscription_limit": 25000 } } }"#;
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
        (
            r#"{ "years": { "2026": { "revisions": { "no_such_figure": 1 }, "no_such_figure": 1 } } }"#,
            "years.2026.no_such_figure",
        ),
        (
            r#"{ "years": { "2026": { "revisions": { "basic_rate": 1 }, "basic_rate": 1.5 } } }"#,
            "years.2026.basic_rate",
        ),
        (r#"{ "years": { "2026": { "personal_allowance": 1 } } }"#, "years.2026.revisions"),
        // Every changed figure has a whole-number revision, and no other figure has one (#118).
        (r#"{ "years": { "2026": { "revisions": {}, "basic_rate": 0.2 } } }"#, "years.2026.revisions.basic_rate"),
        (r#"{ "years": { "2026": { "revisions": { "basic_rate": 1 } } } }"#, "years.2026.revisions.basic_rate"),
        (
            r#"{ "years": { "2026": { "revisions": { "basic_rate": 1.5 }, "basic_rate": 0.2 } } }"#,
            "years.2026.revisions.basic_rate",
        ),
        (r#"{ "years": { "x": { "revisions": {} } } }"#, "years.x"),
        (r#"{ "years": {}, "extra": 1 }"#, "extra"),
    ];
    for (text, path) in cases {
        let issues = pack.figures().parse_overrides(text).unwrap_err();
        assert!(issues.iter().any(|i| i.path == path && i.code.starts_with("uk.")), "{text}: {issues:?}");
    }
    // A year with no built-in figures is never invented (docs/07 §6.4).
    let later = overrides(&pack, r#"{ "years": { "2027": { "revisions": { "basic_rate": 1 }, "basic_rate": 0.2 } } }"#);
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
    let text = r#"{ "years": { "2026": { "revisions": { "personal_allowance": 1 }, "personal_allowance": 13000 } } }"#;
    let (timeline, _) = figures_timeline(pack.figures(), &overrides(&pack, text)).unwrap();
    let edited = Book::new(&timeline, |_| 1.0, false, 2026).unwrap();
    let built = book(false);
    assert!(edited.get(2026, "higher_rate_limit") > built.get(2026, "higher_rate_limit"));
    let text = r#"{ "years": { "2026": { "revisions": { "higher_rate_limit": 1 }, "higher_rate_limit": 130000 } } }"#;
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

/// A book whose prices step by `growth(year)` from the year before.
fn priced(growth: impl Fn(i32) -> f64) -> Book {
    let built = Book::new(&figures(&UkPack::new()), growth, false, 2040);
    assert!(built.is_ok(), "{built:?}");
    built.unwrap_or_default()
}

const STATUTORY: [&str; 3] = ["personal_allowance", "basic_rate_limit", "savings_starting_rate_limit"];

#[test]
fn falling_prices_never_lower_the_allowance_or_the_basic_rate_limit() {
    // Verifier finding D3 (docs/verifier/uk-2026.md, PR #170); ITA 2007 s.57(2) and s.21(1): indexed
    // only "if the consumer prices index for the September before the start of a tax year is higher
    // than it was for the previous September". Prices fall every year: nothing indexes.
    let b = priced(|_| 0.98);
    for id in STATUTORY {
        for year in 2026..=2040 {
            assert_eq!(b.get(year, id), b.get(2026, id), "{id} {year}");
        }
    }
}

#[test]
fn after_a_fall_the_next_rise_steps_from_the_unchanged_amount() {
    // The Verifier's arithmetic (D3, "a fall, then a rise"): prices -2% in 2031/32 then +3% in
    // 2032/33. PA £12,570 + £377.10 rounded up to £380 = £12,950 (a clamp at the peak price level
    // would give £12,690); basic rate limit £37,700 x 1.03 = £38,831 up to £38,900; starting rate
    // limit £5,000 x 1.03 = £5,150.
    let b = priced(|y| {
        if y == 2031 {
            0.98
        } else if y == 2032 {
            1.03
        } else {
            1.0
        }
    });
    for id in STATUTORY {
        assert_eq!(b.get(2031, id), b.get(2030, id), "{id}");
    }
    assert_eq!(b.get(2032, "personal_allowance"), Some(12_950.0));
    assert_eq!(b.get(2032, "basic_rate_limit"), Some(38_900.0));
    assert_eq!(b.get(2032, "savings_starting_rate_limit"), Some(5_150.0));
}

#[test]
fn over_any_price_path_the_indexed_amounts_never_decrease() {
    // Relation, not a value: a small deterministic generator walks 40 price paths of yearly steps
    // between -5% and +8%.
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    for path in 0..40 {
        let mut steps = Vec::new();
        for _ in 0..15 {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let unit = f64::from(u32::try_from(state >> 40).unwrap_or(0)) / f64::from(1_u32 << 24);
            steps.push(0.95 + 0.13 * unit);
        }
        let b = priced(|y| usize::try_from(y - 2031).ok().and_then(|i| steps.get(i).copied()).unwrap_or(1.0));
        for id in STATUTORY {
            for year in 2027..=2040 {
                let (now, before) = (b.get(year, id).unwrap_or(0.0), b.get(year - 1, id).unwrap_or(f64::MAX));
                assert!(now >= before, "path {path}: {id} fell in {year}: {before} to {now}");
            }
        }
    }
}

/// The built-in year's figure `id` in a book where the user changed only `input`, raised from its
/// built-in value.
fn with_one_raised(pack: &UkPack, input: &str, id: &str) -> Option<f64> {
    let own = figures(pack).known.get(&BUILT_IN_YEAR)?.data.0.get(input)?.as_f64()?;
    let text = format!(
        r#"{{ "years": {{ "{BUILT_IN_YEAR}": {{ "revisions": {{ "{input}": {REVISION} }}, "{input}": {} }} }} }}"#,
        own + 1_000.0
    );
    let (timeline, _) = figures_timeline(pack.figures(), &overrides(pack, &text)).ok()?;
    Book::new(&timeline, |_| 1.0, false, BUILT_IN_YEAR).ok()?.get(BUILT_IN_YEAR, id)
}

/// Every figure of every built-in year, and every figure a scheduled change sets, has its info, and
/// the book moves it as the info says (#117): an indexed figure rises with prices, a held one stays,
/// and a derived one moves when any figure it is worked out from moves alone. The two years compared
/// are past every scheduled change, so only indexing moves a figure. Only a derived figure, or one
/// no built-in year has, is not editable.
#[test]
fn each_figure_s_info_says_how_later_years_move_it() {
    let pack = UkPack::new();
    let source = pack.figures();
    let b = book(false);
    let last_change = source.scheduled().iter().map(|c| c.from_tax_year).max().unwrap_or(BUILT_IN_YEAR);
    let (from, to) = (last_change + 1, last_change + 2);
    let mut built_in: Vec<String> = Vec::new();
    for year in source.built_in_years() {
        built_in.extend(source.built_in(*year).unwrap().data.0.as_object().unwrap().keys().cloned());
    }
    let scheduled = source.scheduled().iter().map(|c| c.figure.clone());
    let mut ids: Vec<String> = built_in.iter().cloned().chain(scheduled).collect();
    ids.sort();
    ids.dedup();
    assert!(ids.len() > built_in.len(), "some figures are set only by scheduled changes");
    for id in &ids {
        let Some(info) = source.figure_info(id) else { panic!("{id} has no info") };
        let (before, after) = (b.get(from, id).unwrap(), b.get(to, id).unwrap());
        match &info.indexing {
            FigureIndexing::Indexed { .. } => assert!(after > before, "{id}: {before} to {after}"),
            FigureIndexing::Held => assert_eq!(after, before, "{id}"),
            FigureIndexing::Derived { from: inputs } => {
                assert!(!inputs.is_empty(), "{id}");
                let own = b.get(BUILT_IN_YEAR, id);
                for input in inputs {
                    let raised = with_one_raised(&pack, input, id);
                    assert!(raised.is_some_and(|r| Some(r) != own), "{id} is worked out from {input}: {raised:?}");
                }
            }
            other => panic!("{id}: the UK pack has no {other:?} figure"),
        }
        let derived = matches!(info.indexing, FigureIndexing::Derived { .. });
        let locked = derived || !built_in.contains(id);
        assert_eq!(info.editable, !locked, "{id}: only a derived or scheduled-only figure is not editable");
    }
}
