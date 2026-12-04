//! `PackData` parsing (docs/07 R2): unknown fields and bad values are reported, each with the
//! path of the value at fault, wherever they appear in a plan or a figures file. Also the pack's
//! figures and fiscal year.

use retirecraft_core::model::account::Role;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{Issue, Jurisdiction, PackData};
use retirecraft_flat::FlatPack;
use retirecraft_flat::data::{ClaimData, FigureData, FixedAmountData, ScenarioData};
use serde_json::{Value, json};

use crate::fixture::{account, entitlement, figures, plan};

fn paths(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.path.as_str()).collect()
}

fn all_have_a_code_and_a_message(issues: &[Issue]) {
    for i in issues {
        assert!(i.code.starts_with("flat."), "{i:?}");
        assert!(!i.message.is_empty());
    }
}

#[test]
fn a_valid_plan_has_no_issues_and_prepares() {
    let pack = FlatPack::new();
    let mut p = plan(json!({ "rate": 0.3 }), &["a", "b"]);
    p.accounts.push(account("x", "a", "flat.pretax", Role::PreTaxPension));
    p.entitlements.push(entitlement("e", "b", json!({ "annual_amount": 1000.0 }), json!({ "claim_age": 65 })));
    assert!(pack.validate(&p, &figures(&pack)).is_empty());
    assert!(pack.prepare(&p, &figures(&pack), &PriceLevel::Constant(0.0)).is_ok());
}

#[test]
fn an_unknown_scenario_field_is_reported_at_its_path_and_never_ignored() {
    let pack = FlatPack::new();
    let p = plan(json!({ "rate": 0.3, "filing_status": "joint", "extra": 1 }), &["a"]);
    let issues = pack.validate(&p, &figures(&pack));
    assert_eq!(issues.len(), 2);
    let mut found = paths(&issues);
    found.sort_unstable();
    assert_eq!(found, ["pack.extra", "pack.filing_status"]);
    all_have_a_code_and_a_message(&issues);
    assert!(pack.prepare(&p, &figures(&pack), &PriceLevel::Constant(0.0)).is_err());
}

#[test]
fn every_place_pack_data_appears_rejects_what_it_does_not_know() {
    let pack = FlatPack::new();
    let mut p = plan(json!({}), &["a", "b"]);
    p.people[1].person.pack = PackData(json!({ "allowance_used": 1 }));
    p.accounts.push(account("x", "a", "flat.cash", Role::Cash));
    p.accounts.push(account("y", "a", "flat.cash", Role::Cash));
    p.accounts[1].account.pack = PackData(json!({ "relief": "x" }));
    p.accounts[1].policy.pack = PackData(json!({ "limit": 1 }));
    p.entitlements.push(entitlement("e", "a", json!({ "annual_amount": 5.0, "forecast": 1 }), json!({ "when": 1 })));
    let issues = pack.validate(&p, &figures(&pack));
    let mut found = paths(&issues);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "accounts[1].account.pack.relief",
            "accounts[1].policy.pack.limit",
            "entitlements[0].entitlement.pack.forecast",
            "entitlements[0].policy.pack.when",
            "people[1].person.pack.allowance_used",
        ]
    );
}

#[test]
fn wrong_types_and_out_of_range_values_are_reported_at_their_paths() {
    for (scenario, path) in [
        (json!({ "rate": "high" }), "pack.rate"),
        (json!({ "rate": 1.5 }), "pack.rate"),
        (json!({ "rate": -0.1 }), "pack.rate"),
        (json!({ "rate": null }), "pack.rate"),
        (json!([]), "pack"),
        (json!(7), "pack"),
        (Value::Null, "pack"),
    ] {
        let issues = ScenarioData::parse(&PackData(scenario.clone()), "pack").expect_err("rejected");
        assert_eq!(paths(&issues), [path], "{scenario}");
        all_have_a_code_and_a_message(&issues);
    }
    assert!(FixedAmountData::parse(&PackData(json!({})), "p").is_err(), "the amount is required");
    assert!(FixedAmountData::parse(&PackData(json!({ "annual_amount": -1 })), "p").is_err());
    assert!(ClaimData::parse(&PackData(json!({ "claim_age": 65.5 })), "p").is_err());
    assert!(ClaimData::parse(&PackData(json!({ "claim_age": 500 })), "p").is_err());
    assert!(ClaimData::parse(&PackData(json!({ "claim_age": -1 })), "p").is_err());
    assert!(FigureData::parse(&PackData(json!({})), "p").is_err(), "the band is required");
}

#[test]
fn an_empty_scenario_is_valid_and_a_rate_is_optional() {
    assert!(ScenarioData::parse(&PackData::default(), "pack").is_ok());
    let with = ScenarioData::parse(&PackData(json!({ "rate": 0.4 })), "pack").expect("valid");
    let without = ScenarioData::parse(&PackData::default(), "pack").expect("valid");
    assert_ne!(with.rate, without.rate);
}

#[test]
fn the_plan_is_checked_against_the_pack_it_names_and_its_kinds() {
    let pack = FlatPack::new();
    let mut p = plan(json!({}), &["a"]);
    p.jurisdiction.pack = "elsewhere".to_owned();
    p.jurisdiction.region = Some("north".to_owned());
    p.accounts.push(account("x", "a", "flat.no_such_kind", Role::Cash));
    p.accounts.push(account("y", "a", "flat.pretax", Role::Cash));
    let mut e = entitlement("e", "a", json!({ "annual_amount": 1.0 }), json!({}));
    e.entitlement.kind = "flat.other_benefit".to_owned();
    p.entitlements.push(e);
    let issues = pack.validate(&p, &figures(&pack));
    let mut found = paths(&issues);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "accounts[0].account.kind",
            "accounts[1].account.role",
            "entitlements[0].entitlement.kind",
            "jurisdiction.pack",
            "jurisdiction.region",
        ]
    );
}

#[test]
fn damaged_figures_are_reported_by_year_and_a_run_needs_at_least_one() {
    let pack = FlatPack::new();
    let p = plan(json!({}), &["a"]);
    let mut figs = figures(&pack);
    let year = *figs.known.keys().next().expect("a built-in year");
    figs.known.values_mut().for_each(|f| f.data = PackData(json!({ "zero_rate_band": "wide", "x": 1 })));
    let issues = pack.validate(&p, &figs);
    let mut found = paths(&issues);
    found.sort_unstable();
    assert_eq!(found, [format!("figures.{year}.x"), format!("figures.{year}.zero_rate_band")]);

    figs.known.clear();
    assert_eq!(paths(&pack.validate(&p, &figs)), ["figures"]);
}

#[test]
fn the_built_in_year_says_it_is_test_data_and_not_law() {
    let pack = FlatPack::new();
    let source = pack.figures();
    assert!(!source.built_in_years().is_empty());
    for year in source.built_in_years() {
        let f = source.built_in(*year).expect("a listed year has figures");
        assert_eq!((f.pack, f.tax_year), (pack.id(), *year));
        assert!(!f.sources.is_empty(), "every figure carries a citation (R4)");
        assert!(f.sources.iter().all(|c| c.document == "test data, not law"));
        assert!(FigureData::parse(&f.data, "figures").is_ok());
    }
    assert!(source.built_in(source.built_in_years().iter().copied().min().unwrap_or(0) - 1).is_none());
    assert!(source.scheduled().is_empty());
}

#[test]
fn a_figures_file_is_read_with_the_same_strictness() {
    let source = FlatPack::new().figures().built_in_years().to_vec();
    let year = source.first().copied().expect("a year");
    let good = format!(
        r#"{{ "years": {{ "{year}": {{ "revisions": {{ "zero_rate_band": 1 }}, "zero_rate_band": 5000 }} }} }}"#
    );
    let overrides = FlatPack::new().figures().parse_overrides(&good).expect("valid");
    assert!(overrides.years.contains_key(&year));

    for (text, path) in [
        (r#"{ "years": { "2026": { "zero_rate_band": 5000, "rate": 1 } } }"#, "years.2026.rate"),
        (r#"{ "years": { "soon": { "zero_rate_band": 5000 } } }"#, "years.soon"),
        (r#"{ "years": { "2026": { "zero_rate_band": "much" } } }"#, "years.2026.zero_rate_band"),
        (r#"{ "years": { "2026": { "zero_rate_band": 5000 } } }"#, "years.2026.revisions"),
        (
            r#"{ "years": { "2026": { "revisions": { "zero_rate_band": 1.5 }, "zero_rate_band": 5000 } } }"#,
            "years.2026.revisions.zero_rate_band",
        ),
        // Every changed figure has a revision, and no other figure does (#118).
        (
            r#"{ "years": { "2026": { "revisions": {}, "zero_rate_band": 5000 } } }"#,
            "years.2026.revisions.zero_rate_band",
        ),
        (r#"{ "years": { "2026": { "revisions": { "zero_rate_band": 1 } } } }"#, "years.2026.revisions.zero_rate_band"),
        (r#"{ "years": 3 }"#, "years"),
        (r#"{ "extra": 3, "years": {} }"#, "extra"),
        (r#"{}"#, "years"),
        (r#"[]"#, ""),
        (r#"{ "years": "#, ""),
    ] {
        let issues = FlatPack::new().figures().parse_overrides(text).expect_err(text);
        assert!(paths(&issues).contains(&path), "{text}: {issues:?}");
        all_have_a_code_and_a_message(&issues);
    }
}

#[test]
fn the_fiscal_year_is_chosen_on_the_pack_and_labels_follow_it() {
    let january = FlatPack::new();
    let april = FlatPack::april();
    assert_ne!(january.fiscal_year(), april.fiscal_year());
    for month in 1..=12u8 {
        let pack = FlatPack::with_fiscal_start_month(month).expect("a real month");
        assert_eq!(pack.fiscal_year().start_month, month);
    }
    assert!(FlatPack::with_fiscal_start_month(0).is_none());
    assert!(FlatPack::with_fiscal_start_month(13).is_none());
    assert_ne!(january.tax_year_label(2026), april.tax_year_label(2026));
    assert_ne!(april.tax_year_label(2026), april.tax_year_label(2027));
}
