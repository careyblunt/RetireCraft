//! What a pack says about itself that the interface can't know (#626, docs/07 §5.6, §6.1): the names it gives its
//! account roles (#595), the regions a field applies in, and whether an annuity purchase can take a tax-free share first.

use retirecraft_core::model::household::Household;
use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_ops::{Session, call, sample};
use serde_json::{Value, json};

fn describe(pack: &str) -> Value {
    call(&Session::without_store(), "describe_pack", json!({ "pack": pack })).unwrap()
}

/// The names of the fields in `set` of `value`.
fn names(value: &Value, set: &str) -> Vec<String> {
    let fields = value[set]["fields"].as_array().cloned().unwrap_or_default();
    fields.iter().filter_map(|f| f["name"].as_str().map(str::to_owned)).collect()
}

fn field<'a>(described: &'a Value, set: &str, name: &str) -> &'a Value {
    described[set]["fields"].as_array().and_then(|f| f.iter().find(|f| f["name"] == name)).unwrap_or(&Value::Null)
}

/// The Illinois sample, held as `id` in `region`.
fn us_household(session: &Session, id: &str, region: &str) -> Household {
    let mut h = sample::household_of(sample::US_ILLINOIS_COUPLE).unwrap();
    h.id = id.to_owned();
    h.jurisdiction.region = Some(region.to_owned());
    session.hold(h.clone()).unwrap();
    h
}

#[test]
fn a_pack_that_names_nothing_says_so_and_every_one_of_its_fields_applies_everywhere() {
    let d = describe("flat");
    assert!(d["role_names"].as_array().is_some_and(Vec::is_empty), "the flat pack names no role");
    assert_eq!(d["annuity_tax_free_share"], json!(false));
    for set in ["person_fields", "scenario_fields"] {
        for f in d[set]["fields"].as_array().unwrap() {
            assert_eq!(f["regions"], json!([]), "{set}: {f}");
        }
    }
}

#[test]
fn each_pack_names_its_roles_in_its_own_words_and_the_uk_alone_has_a_tax_free_share() {
    let (us, uk) = (describe("us"), describe("uk"));
    let name = |d: &Value, role: &str| -> String {
        let found = d["role_names"].as_array().unwrap().iter().find(|n| n["role"] == role);
        found.and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned()
    };
    for role in ["PreTaxPension", "TaxFreeWrapper"] {
        assert!(!name(&uk, role).is_empty() && !name(&us, role).is_empty(), "{role}");
        assert_ne!(name(&uk, role), name(&us, role), "{role}: each pack says its own words");
    }
    assert_eq!(
        (uk["annuity_tax_free_share"].clone(), us["annuity_tax_free_share"].clone()),
        (json!(true), json!(false))
    );
    // A household's own reading of its pack's kinds gives the same names, for the screens that group by role.
    let session = Session::without_store();
    us_household(&session, "us-il", "il");
    let kinds = call(&session, "list_kinds", json!({ "household": "us-il" })).unwrap();
    assert_eq!(kinds["role_names"], us["role_names"]);
    assert_eq!(kinds["annuity_tax_free_share"], json!(false));
}

#[test]
fn a_field_says_the_regions_it_applies_in_and_the_state_rate_is_asked_only_where_the_pack_has_none() {
    let d = describe("us");
    let regions: Vec<&str> = d["regions"].as_array().unwrap().iter().filter_map(|r| r["id"].as_str()).collect();
    // Each field limited to regions names regions the pack lists, and not every one of them.
    for (set, name) in [("person_fields", "nc_bailey_vested"), ("scenario_fields", "state_income_tax_rate")] {
        let named = field(&d, set, name)["regions"].as_array().unwrap();
        assert!(!named.is_empty() && named.len() < regions.len(), "{name}");
        assert!(named.iter().all(|r| regions.contains(&r.as_str().unwrap_or_default())), "{name}: {named:?}");
    }
    assert!(field(&d, "person_fields", "government_pension")["regions"].as_array().unwrap().is_empty());
    // The UK sets none.
    let uk = describe("uk");
    for set in ["person_fields", "scenario_fields"] {
        assert!(uk[set]["fields"].as_array().unwrap().iter().all(|f| f["regions"] == json!([])), "{set}");
    }
}

#[test]
fn an_illinois_person_is_not_asked_the_north_carolina_question_and_a_north_carolina_person_is() {
    let session = Session::without_store();
    us_household(&session, "us-il", "il");
    us_household(&session, "us-nc", "nc");
    let asked = |household: &str| -> Vec<String> {
        names(&call(&session, "list_kinds", json!({ "household": household })).unwrap(), "person_fields")
    };
    assert!(!asked("us-il").contains(&"nc_bailey_vested".to_owned()));
    assert!(asked("us-nc").contains(&"nc_bailey_vested".to_owned()));
    // The rest are asked of both.
    assert!(asked("us-il").contains(&"government_pension".to_owned()));
}

#[test]
fn a_value_stored_for_a_field_out_of_region_is_ignored_in_checks_and_kept() {
    let session = Session::without_store();
    let h = us_household(&session, "us-il", "il");
    us_household(&session, "us-nc", "nc");
    // Vested in the North Carolina plan with no government pension named: the pack refuses it where it applies.
    let mut person = serde_json::to_value(&h.people[0]).unwrap();
    person["pack"] = json!({ "nc_bailey_vested": true, "government_pension": false });
    let edit = |household: &str| call(&session, "update_person", json!({ "household": household, "person": person }));
    assert!(edit("us-nc").is_err(), "refused in North Carolina");
    edit("us-il").unwrap();
    let stored = session.household("us-il").unwrap();
    assert_eq!(stored.people[0].pack.0["nc_bailey_vested"], json!(true), "kept, not deleted");
}

fn purchase(from: &str, person: &str, tax_free_first: bool) -> Value {
    serde_json::to_value(AnnuityEvent {
        from: from.to_owned(),
        when: StreamBoundary::AtRetirement(person.to_owned()),
        amount: AnnuityAmount::Share(0.5),
        tax_free_first,
        rate: 0.06,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    })
    .unwrap()
}

#[test]
fn an_annuity_purchase_asking_for_a_tax_free_share_is_refused_where_the_pack_has_none_and_taken_where_it_has() {
    let session = Session::without_store();
    let attempt = |sample_id: &str, tax_free_first: bool| {
        let h = sample::household_of(sample_id).unwrap();
        let (id, scenario) = (h.id.clone(), h.scenarios[0].id.clone());
        let (from, person) = (h.accounts[0].id.clone(), h.people[0].id.clone());
        session.hold(h).unwrap();
        let args =
            json!({ "household": id, "scenario": scenario, "annuities": [purchase(&from, &person, tax_free_first)] });
        call(&session, "set_annuity_purchases", args)
    };
    let refused = attempt(sample::US_TEXAS_SINGLE, true).unwrap_err();
    assert_eq!(refused.code(), "bad_arguments");
    assert!(refused.to_string().contains("tax_free_first"), "{refused}");
    attempt(sample::US_TEXAS_SINGLE, false).unwrap();
    attempt(sample::UK_SCOTLAND_SINGLE, true).unwrap();
}

#[test]
fn a_household_that_moves_to_north_carolina_is_asked_its_question_and_the_pack_checks_it() {
    let session = Session::without_store();
    let h = us_household(&session, "us-mover", "il");
    call(
        &session,
        "set_moves",
        json!({ "household": "us-mover", "scenario": h.scenarios[0].id,
        "moves": [{ "from": "PlanStart", "region": "nc" }] }),
    )
    .unwrap();
    let kinds = call(&session, "list_kinds", json!({ "household": "us-mover" })).unwrap();
    assert!(names(&kinds, "person_fields").contains(&"nc_bailey_vested".to_owned()));
    let mut person = serde_json::to_value(&h.people[0]).unwrap();
    person["pack"] = json!({ "nc_bailey_vested": true, "government_pension": false });
    let refused = call(&session, "update_person", json!({ "household": "us-mover", "person": person }));
    assert!(refused.is_err(), "the move makes the pack check the answer");
}

#[test]
fn a_stored_flagged_purchase_can_be_removed_and_a_new_flagged_one_is_refused_where_the_pack_has_no_share() {
    let session = Session::without_store();
    let mut h = sample::household_of(sample::US_TEXAS_SINGLE).unwrap();
    let (from, person) = (h.accounts[0].id.clone(), h.people[0].id.clone());
    // Saved before the pack said so: the form always stored the flag.
    let stored: AnnuityEvent = serde_json::from_value(purchase(&from, &person, true)).unwrap();
    h.scenarios[0].annuities.push(stored);
    let (id, scenario) = (h.id.clone(), h.scenarios[0].id.clone());
    session.hold(h).unwrap();
    let set = |annuities: Vec<Value>| {
        call(
            &session,
            "set_annuity_purchases",
            json!({ "household": id, "scenario": scenario, "annuities": annuities }),
        )
    };
    // Unchanged, it passes beside a new one without the flag; a new one with it is refused.
    set(vec![purchase(&from, &person, true), purchase(&from, &person, false)]).unwrap();
    let mut changed = purchase(&from, &person, true);
    changed["rate"] = json!(0.07);
    assert!(set(vec![changed]).is_err(), "a changed purchase is new");
    // Removing the stored one, and adding one without the flag, work.
    set(vec![purchase(&from, &person, false)]).unwrap();
    assert!(session.household(&id).unwrap().scenarios[0].annuities.iter().all(|a| !a.tax_free_first));
}
