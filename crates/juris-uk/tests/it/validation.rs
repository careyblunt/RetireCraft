//! The region choice and the pack's data against its schemas (docs/07 R2; uk.md §2.2, §2.7).

use retirecraft_core::Jurisdiction;
use retirecraft_core::model::account::Role;
use retirecraft_core::model::policy::RegionMove;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_juris_uk::UkPack;
use serde_json::json;

use crate::fixture::{account, date, entitlement, figures, person, plan, state_pension, workplace_pension};

fn issues(p: &retirecraft_core::model::plan::Plan) -> Vec<retirecraft_core::Issue> {
    let pack = UkPack::new();
    pack.validate(p, &figures(&pack))
}

#[test]
fn every_uk_region_is_accepted_and_scotland_is_one_of_them() {
    let pack = UkPack::new();
    let ids: Vec<&str> = pack.regions().iter().map(|r| r.id.as_str()).collect();
    assert!(ids.contains(&"sct"), "Scotland has its own rates (uk.md §2.7)");
    for region in ids {
        let p = plan(Some(region), vec![person("a", date(1965, 1, 1))]);
        assert!(issues(&p).is_empty(), "{region}: {:?}", issues(&p));
    }
}

#[test]
fn a_missing_or_foreign_region_is_refused() {
    let none = plan(None, vec![person("a", date(1965, 1, 1))]);
    assert!(issues(&none).iter().any(|i| i.code == "uk.region_missing" && i.path == "jurisdiction.region"));
    let foreign = plan(Some("ca"), vec![person("a", date(1965, 1, 1))]);
    assert!(issues(&foreign).iter().any(|i| i.code == "uk.unknown_region"));
    let mut moved = plan(Some("eng"), vec![person("a", date(1965, 1, 1))]);
    moved.moves.push(RegionMove { from: StreamBoundary::PlanStart, region: "xx".to_owned() });
    assert!(issues(&moved).iter().any(|i| i.code == "uk.unknown_region" && i.path == "moves[0].region"));
}

#[test]
fn a_valid_household_with_every_kind_passes() {
    let mut p = plan(Some("sct"), vec![person("a", date(1965, 1, 1))]);
    p.accounts.push(workplace_pension("dc", "a"));
    p.accounts.push(account("sipp", "a", "uk.sipp", Role::PreTaxPension, json!({}), json!({"access_method": "ufpls"})));
    p.accounts.push(account("isa", "a", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({})));
    p.accounts.push(account("gia", "a", "uk.gia", Role::Taxable, json!({}), json!({})));
    p.accounts.push(account("cash", "a", "uk.cash", Role::Cash, json!({}), json!({})));
    p.entitlements.push(state_pension("a"));
    p.pack.0 = json!({ "after_freeze": "held" });
    assert!(issues(&p).is_empty(), "{:?}", issues(&p));
}

#[test]
fn each_problem_in_pack_data_is_reported_with_its_path() {
    let mut p = plan(Some("eng"), vec![person("a", date(1965, 1, 1))]);
    p.people[0].person.pack.0 = json!({ "lump_sum_allowance_used": -1, "nickname": "x" });
    p.accounts.push(account("dc", "a", "uk.dc_workplace", Role::PreTaxPension, json!({}), json!({})));
    p.accounts.push(account("isa", "a", "uk.isa", Role::Cash, json!({}), json!({})));
    let mut sp = state_pension("a");
    sp.entitlement.pack.0 = json!({ "basis": "qualifying_years", "qualifying_years": 20.5, "weekly_forecast": 100 });
    p.entitlements.push(sp);
    p.entitlements.push(entitlement("db", "a", "uk.defined_benefit", json!({ "normal_pension_age": 65 }), json!({})));
    let found = issues(&p);
    let has = |code: &str, path: &str| found.iter().any(|i| i.code == code && i.path == path);
    assert!(has("uk.out_of_range", "people[0].person.pack.lump_sum_allowance_used"), "{found:?}");
    assert!(has("uk.unknown_field", "people[0].person.pack.nickname"), "{found:?}");
    assert!(has("uk.missing_field", "entitlements[1].entitlement.pack.annual_pension"), "{found:?}");
    // uk.md §23: the relief and access methods are optional, with a stated default.
    assert!(!found.iter().any(|i| i.path.starts_with("accounts[0]")), "{found:?}");
    assert!(has("uk.wrong_role", "accounts[1].account.role"), "{found:?}");
    assert!(has("uk.wrong_type", "entitlements[0].entitlement.pack.qualifying_years"), "{found:?}");
    assert!(has("uk.field_not_applicable", "entitlements[0].entitlement.pack.weekly_forecast"), "{found:?}");
}

#[test]
fn marriage_allowance_needs_a_couple_and_a_giver_in_it() {
    // uk.md §16.3: the allowance passes between the two people of a couple.
    let path = "pack.marriage_allowance_from";
    let mut single = plan(Some("eng"), vec![person("a", date(1965, 1, 1))]);
    single.pack.0 = json!({ "marriage_allowance_from": "a" });
    assert!(issues(&single).iter().any(|i| i.code == "uk.marriage_allowance_needs_a_couple" && i.path == path));
    let mut couple = plan(Some("eng"), vec![person("a", date(1965, 1, 1)), person("b", date(1966, 2, 2))]);
    couple.pack.0 = json!({ "marriage_allowance_from": "c" });
    assert!(issues(&couple).iter().any(|i| i.code == "uk.marriage_allowance_unknown_person" && i.path == path));
    couple.pack.0 = json!({ "marriage_allowance_from": "b" });
    assert!(issues(&couple).is_empty(), "{:?}", issues(&couple));
}

#[test]
fn marriage_allowance_names_a_person_so_one_not_in_the_household_is_refused_by_the_core_and_said_once() {
    // #434: the field names a person, so the core checks it as it checks every such field.
    use retirecraft_core::validation::{validate_plan, validate_plan_people};
    let pack = UkPack::new();
    let path = "pack.marriage_allowance_from";
    let mut couple = plan(Some("eng"), vec![person("a", date(1965, 1, 1)), person("b", date(1966, 2, 2))]);
    couple.pack.0 = json!({ "marriage_allowance_from": "c" });
    let core: Vec<(String, String)> =
        validate_plan_people(&pack, &couple).into_iter().map(|i| (i.code, i.path)).collect();
    assert_eq!(core, [("unknown_person".to_owned(), path.to_owned())]);
    let all = validate_plan(&pack, &couple, &figures(&pack));
    assert_eq!(all.iter().filter(|i| i.path == path).count(), 1, "one fault is said once: {all:?}");
    couple.pack.0 = json!({ "marriage_allowance_from": "b" });
    assert!(validate_plan_people(&pack, &couple).is_empty());
}

/// The targets and conversion pairs the pack gives without a plan are the ones a prepared run's rules give (#106).
#[test]
fn the_targets_and_conversion_pairs_without_a_plan_are_the_prepared_rules_own() {
    let pack = UkPack::new();
    let mut p = plan(Some("eng"), vec![person("a", date(1965, 5, 1))]);
    p.accounts.push(workplace_pension("dc", "a"));
    let rules = pack
        .prepare(&p, &figures(&pack), &retirecraft_core::model::price_level::PriceLevel::Constant(0.02))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let year = pack.fiscal_year().tax_year_of(p.start);
    assert_eq!(pack.targets(year), rules.targets());
    assert_eq!(pack.conversion_pairs(year), rules.conversions());
    assert!(!rules.conversions().is_empty(), "the comparison is of something");
    assert!(!rules.targets().is_empty(), "the comparison is of something");
}
