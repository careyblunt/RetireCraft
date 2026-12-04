//! The figures timeline (docs/07 §6.4, §8.2, #55): built-in years with the user's changes applied by
//! the pack. Each check is a relation to the pack's own built-in year, so no figure here is one we
//! chose (rule 28).

use retirecraft_core::{FigureOverrides, Figures, Jurisdiction, PackData, figures_timeline};
use retirecraft_flat::FlatPack;
use serde_json::{Value, json};

/// The pack's first built-in year.
fn built(pack: &FlatPack) -> Figures {
    let source = pack.figures();
    let year = source.built_in_years().first().copied().unwrap_or_default();
    source.built_in(year).unwrap_or_else(|| panic!("a listed year has figures"))
}

fn band(f: &Figures) -> f64 {
    f.data.0.get("zero_rate_band").and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn changes(year: i32, change: Value) -> FigureOverrides {
    FigureOverrides { years: [(year, PackData(change))].into_iter().collect() }
}

#[test]
fn a_change_to_the_built_in_value_is_no_edit() {
    let pack = FlatPack::new();
    let own = built(&pack);
    let same =
        changes(own.tax_year, json!({ "revisions": { "zero_rate_band": own.revision }, "zero_rate_band": band(&own) }));
    let (timeline, warnings) = figures_timeline(pack.figures(), &same).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!timeline.edited);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(timeline.known.get(&own.tax_year), Some(&own));
}

#[test]
fn a_changed_figure_replaces_the_built_in_one_and_marks_the_timeline_edited() {
    let pack = FlatPack::new();
    let own = built(&pack);
    let mine = band(&own) / 2.0;
    let edit =
        changes(own.tax_year, json!({ "revisions": { "zero_rate_band": own.revision }, "zero_rate_band": mine }));
    let (timeline, warnings) = figures_timeline(pack.figures(), &edit).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(timeline.edited);
    assert!(warnings.is_empty(), "{warnings:?}");
    let year = timeline.known.get(&own.tax_year).unwrap_or_else(|| panic!("the year is still known"));
    assert_eq!(band(year), mine);
    assert_eq!((year.revision, &year.sources), (own.revision, &own.sources), "the year keeps its revision and sources");
    let (untouched, _) =
        figures_timeline(pack.figures(), &FigureOverrides::default()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!untouched.edited);
    assert_eq!(untouched.later_years, timeline.later_years);
}

#[test]
fn a_change_made_against_another_revision_keeps_the_user_s_value_and_says_so() {
    let pack = FlatPack::new();
    let own = built(&pack);
    let mine = band(&own) + 1.0;
    let stale =
        changes(own.tax_year, json!({ "revisions": { "zero_rate_band": own.revision + 1 }, "zero_rate_band": mine }));
    let (timeline, warnings) = figures_timeline(pack.figures(), &stale).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(timeline.known.get(&own.tax_year).map(band), Some(mine), "the user's value is kept");
    let [warning] = warnings.as_slice() else { panic!("one warning: {warnings:?}") };
    assert!(warning.code.starts_with("flat."), "{}", warning.code);
    // Both values are there for the Figures screen to show (§8.2).
    let values: Vec<f64> = warning.data.as_object().into_iter().flatten().filter_map(|(_, v)| v.as_f64()).collect();
    assert!(values.contains(&mine) && values.contains(&band(&own)), "{warning:?}");
}

#[test]
fn a_figure_the_pack_does_not_have_is_an_issue() {
    let pack = FlatPack::new();
    let own = built(&pack);
    let edit = changes(own.tax_year, json!({ "revisions": {}, "no_such_figure": 1 }));
    let issues = figures_timeline(pack.figures(), &edit).err().unwrap_or_default();
    assert!(issues.iter().any(|i| i.path.ends_with("no_such_figure")), "{issues:?}");
}

#[test]
fn a_change_to_a_year_with_no_built_in_figures_is_an_issue() {
    let pack = FlatPack::new();
    let own = built(&pack);
    let later = pack.figures().built_in_years().iter().max().copied().unwrap_or(own.tax_year) + 1;
    let edit = changes(later, json!({ "revisions": { "zero_rate_band": own.revision }, "zero_rate_band": band(&own) }));
    let issues = figures_timeline(pack.figures(), &edit).err().unwrap_or_default();
    assert!(issues.iter().any(|i| i.path.contains(&later.to_string())), "{issues:?}");
}
