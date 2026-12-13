//! The UK pack through the registry (docs/07 §12.7, #74): a UK household can be chosen, prepared
//! and projected, and the result names what the pack does not compute (AGENTS.md rule 15).

use retirecraft_core::PackData;
use retirecraft_core::model::account::Role;
use retirecraft_core::model::household::{Entitlement, EntitlementPolicy, Household, JurisRef};
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call, sample};
use serde_json::json;

/// The flat sample, moved to Scotland under the UK pack: a workplace pension, an ISA, cash
/// savings and a State Pension forecast. Every figure is the sample's, invented.
fn uk_household() -> Household {
    let mut h = sample::household().unwrap();
    h.id = "uk-test".to_owned();
    h.jurisdiction = JurisRef { pack: "uk".to_owned(), region: Some("sct".to_owned()) };
    h.currency = "GBP".to_owned();
    for account in &mut h.accounts {
        let (kind, pack) = match account.role {
            Role::PreTaxPension => ("uk.dc_workplace", json!({ "relief": "relief_at_source" })),
            Role::TaxFreeWrapper => ("uk.isa", json!({})),
            _ => ("uk.cash", json!({})),
        };
        account.kind = kind.to_owned();
        account.pack = PackData(pack);
    }
    let owner = h.people[0].id.clone();
    h.entitlements = vec![Entitlement {
        id: "sp".to_owned(),
        owner,
        name: "State Pension".to_owned(),
        kind: "uk.state_pension".to_owned(),
        pack: PackData(json!({ "basis": "forecast", "weekly_forecast": 200.0 })),
    }];
    let pension: Vec<String> =
        h.accounts.iter().filter(|a| a.role == Role::PreTaxPension).map(|a| a.id.clone()).collect();
    for scenario in &mut h.scenarios {
        scenario.pack = PackData::default();
        scenario.entitlements =
            [("sp".to_owned(), EntitlementPolicy { pack: PackData(json!({ "uprating": "prices" })) })]
                .into_iter()
                .collect();
        for (id, policy) in &mut scenario.accounts {
            if pension.contains(id) {
                policy.pack = PackData(json!({ "access_method": "drawdown" }));
            }
        }
    }
    h
}

#[test]
fn a_uk_household_projects_through_ops_and_names_what_is_not_computed() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let args = json!({ "household": "uk-test", "scenario": sample::SCENARIO, "method": "deterministic" });
    let out: Output = serde_json::from_value(call(&session, "project", args).unwrap()).unwrap();
    assert_eq!(out.pack, "uk");
    assert!(!out.periods.is_empty());
    // Income tax and capital gains tax are computed; this household has no general investment
    // account, whose income is the one thing left to name.
    assert!(!out.warnings.iter().any(|w| w.code == "uk.tax_not_computed"), "{:?}", out.warnings);
    assert!(out.periods.iter().all(|p| p.label.contains('/')), "UK tax years read 2026/27");
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty()));
}

#[test]
fn explain_year_for_the_uk_starts_a_tax_year_in_april_and_its_lines_add_up_to_its_tax() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let table: Output = serde_json::from_value(
        call(
            &session,
            "project",
            json!({ "household": "uk-test", "scenario": sample::SCENARIO, "method": "deterministic", "real": false }),
        )
        .unwrap(),
    )
    .unwrap();
    // The first period may be a stub from the plan's start; a later one is a whole tax year.
    // The sample earns pay above the personal allowance, so some whole tax years owe tax and have lines to add up.
    let taxed: Vec<_> = table.periods.iter().skip(1).filter(|p| p.taxes > 0.0).collect();
    assert!(!taxed.is_empty(), "a tax year with tax to explain");
    for period in taxed.into_iter().take(4) {
        let args =
            json!({ "household": "uk-test", "scenario": sample::SCENARIO, "tax_year": period.tax_year, "real": false });
        let out = call(&session, "explain_year", args).unwrap();
        assert_eq!(out["tax_year"]["tax_year"], json!(period.tax_year));
        assert_eq!(out["tax_year"]["label"], json!(period.label));
        assert!(period.label.contains('/'), "{}", period.label);
        let start = out["start"].as_str().unwrap();
        assert_eq!(start, format!("{}-04", period.tax_year), "a UK tax year starts in April");
        let lines = out["tax"]["lines"].as_array().unwrap();
        assert!(!lines.is_empty(), "tax of {} is explained by lines", period.tax_year);
        let sum: f64 = lines.iter().map(|l| l["amount"].as_f64().unwrap()).sum();
        let total = out["tax"]["total"].as_f64().unwrap();
        assert!((sum - total).abs() <= 0.005 * (lines.len() as f64 + 1.0), "{sum} vs {total}");
    }
}

/// A milestone's label comes as its key, its arguments and the English text (#102): the date is an argument and in
/// the text as ISO, and never in the key.
#[test]
fn a_milestone_label_is_listed_as_key_arguments_and_english_text() {
    let session = Session::without_store();
    session.hold(uk_household()).unwrap();
    let args = json!({ "household": "uk-test", "scenario": sample::SCENARIO });
    let listed = call(&session, "list_milestones", args).unwrap();
    let spa = listed["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["code"] == "uk.state_pension_age")
        .unwrap_or_else(|| panic!("{listed}"))
        .clone();
    let label = &spa["label"];
    let date = &label["args"]["date"]["Date"];
    let part = |name: &str| date[name].as_u64().unwrap();
    let iso = format!("{:04}-{:02}-{:02}", part("year"), part("month"), part("day"));
    assert!(label["key"].as_str().unwrap().contains("{date}"), "{label}");
    assert!(!label["key"].as_str().unwrap().contains(&iso), "{label}");
    assert!(label["text"].as_str().unwrap().contains(&iso), "{label}");
    assert!(!label["text"].as_str().unwrap().contains('{'), "{label}");
}

fn england() -> Session {
    let session = Session::without_store();
    session.hold(sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap()).unwrap();
    session
}

fn new_entitlements() -> [serde_json::Value; 2] {
    [
        json!({"id": "sp-extra", "owner": "ellis", "name": "Extra State Pension", "kind": "uk.state_pension",
               "pack": {"basis": "forecast", "weekly_forecast": 100.0}}),
        json!({"id": "db-extra", "owner": "ellis", "name": "Scheme pension", "kind": "uk.defined_benefit",
               "pack": {"annual_pension": 6000.0, "normal_pension_age": 65, "revaluation": "prices",
                        "indexation": "prices"}}),
    ]
}

#[test]
fn adding_uk_entitlements_with_a_policy_gives_every_scenario_that_policy() {
    let session = england();
    let id = sample::UK_ENGLAND_COUPLE;
    let [sp, db] = new_entitlements();
    let policies = [json!({"pack": {"uprating": "prices"}}), json!({"pack": {"lump_sum": "none"}})];
    for (entitlement, policy) in [sp, db].into_iter().zip(policies.clone()) {
        let args = json!({"household": id, "entitlement": entitlement, "policy": policy});
        call(&session, "add_entitlement", args).unwrap_or_else(|e| panic!("{e}"));
    }
    let held = session.household(id).unwrap();
    assert!(!held.scenarios.is_empty());
    for scenario in &held.scenarios {
        for (entitlement, policy) in ["sp-extra", "db-extra"].into_iter().zip(&policies) {
            let given = scenario.entitlements.get(entitlement).unwrap();
            assert_eq!(given.pack.0, policy["pack"], "{} {entitlement}", scenario.id);
        }
    }
}

#[test]
fn adding_a_uk_entitlement_without_a_policy_is_refused_naming_the_missing_field() {
    let session = england();
    let [sp, db] = new_entitlements();
    let args = json!({"household": sample::UK_ENGLAND_COUPLE, "entitlement": db});
    let error = call(&session, "add_entitlement", args).unwrap_err().to_string();
    assert!(error.contains("lump_sum"), "{error}");
    // uk.md §23.3: the State Pension's uprating is optional, with a stated default, so it needs no policy (#430).
    let args = json!({"household": sample::UK_ENGLAND_COUPLE, "entitlement": sp});
    call(&session, "add_entitlement", args).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn an_entitlement_policy_with_an_unknown_field_is_refused() {
    let session = england();
    let [sp, _] = new_entitlements();
    let policy = json!({"pack": {"uprating": "prices"}, "claim_age": 67});
    let args = json!({"household": sample::UK_ENGLAND_COUPLE, "entitlement": sp, "policy": policy});
    let error = call(&session, "add_entitlement", args).unwrap_err().to_string();
    assert!(error.contains("claim_age"), "{error}");
}

fn new_workplace_pension() -> serde_json::Value {
    json!({"id": "wp-extra", "owner": "ellis", "name": "New workplace pension", "kind": "uk.dc_workplace",
           "role": "PreTaxPension", "fee": 0.0, "allocation": "Moderate", "observations": [],
           "pack": {"relief": "relief_at_source"}})
}

/// `add_account` gives every scenario the policy it is passed (#421). A workplace pension's access method is optional
/// since #430, with a stated default (uk.md §23.2), so the pension can be added without one too.
#[test]
fn adding_a_workplace_pension_gives_every_scenario_its_policy_and_needs_none() {
    let session = england();
    let id = sample::UK_ENGLAND_COUPLE;
    let mut bare = new_workplace_pension();
    bare["id"] = json!("wp-bare");
    let without = json!({"household": id, "account": bare});
    call(&session, "add_account", without).unwrap_or_else(|e| panic!("{e}"));
    let policy = json!({"contributions": [], "one_time": [], "employer": null, "pack": {"access_method": "ufpls"}});
    let with = json!({"household": id, "account": new_workplace_pension(), "policy": policy});
    call(&session, "add_account", with).unwrap_or_else(|e| panic!("{e}"));
    let held = session.household(id).unwrap();
    assert!(!held.scenarios.is_empty());
    for scenario in &held.scenarios {
        let given = scenario.accounts.get("wp-extra").unwrap();
        assert_eq!(given.pack.0, policy["pack"], "{}", scenario.id);
    }
}

#[test]
fn update_account_refuses_a_policy() {
    let session = england();
    let id = sample::UK_ENGLAND_COUPLE;
    let held = session.household(id).unwrap();
    let account = serde_json::to_value(&held.accounts[0]).unwrap();
    let policy = json!({"contributions": [], "one_time": [], "employer": null, "pack": {}});
    let error = call(&session, "update_account", json!({"household": id, "account": account, "policy": policy}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("set_policy"), "{error}");
}

/// A value each listed person field takes, made from its type and range alone; `None` for a type this test does not
/// fill.
fn a_value_for(field: &serde_json::Value) -> Option<serde_json::Value> {
    let ty = &field["ty"];
    if ty == "YearMonth" {
        return Some(json!({"year": 2020, "month": 1}));
    }
    if ty == "Bool" {
        return Some(json!(true));
    }
    if let Some(choices) = ty["Choice"].as_array() {
        return choices.first().map(|c| c["code"].clone());
    }
    let (min, max) =
        ["Money", "Rate"].iter().find_map(|t| ty.get(t)).map(|r| (r["min"].as_f64(), r["max"].as_f64()))?;
    let low = min.unwrap_or(0.0);
    Some(json!(max.map_or(low + 0.5, |high| (low + high) / 2.0)))
}

#[test]
fn a_uk_person_s_pack_facts_are_listed_written_and_read_back_and_one_out_of_range_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = retirecraft_store::Store::new(dir.path());
    store.save(&sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    let id = sample::UK_ENGLAND_COUPLE;

    // The pack declares its person fields, in the shape of a kind's fields, so a client can build the form.
    let listed = call(&session, "list_kinds", json!({"household": id})).unwrap();
    let fields = listed["person_fields"]["fields"].as_array().unwrap().clone();
    assert!(!fields.is_empty(), "{listed}");
    let facts: serde_json::Map<String, serde_json::Value> =
        fields.iter().filter_map(|f| Some((f["name"].as_str()?.to_owned(), a_value_for(f)?))).collect();
    assert_eq!(facts.len(), fields.len(), "every field is filled: {fields:?}");

    let mut person = serde_json::to_value(&session.household(id).unwrap().people[0]).unwrap();
    person["pack"] = json!(facts);
    call(&session, "update_person", json!({"household": id, "person": person})).unwrap_or_else(|e| panic!("{e}"));
    call(&session, "save", json!({})).unwrap();
    let reopened = Session::new(store);
    let read = serde_json::to_value(&reopened.household(id).unwrap().people[0]).unwrap();
    assert_eq!(read["pack"], json!(facts), "the facts come back as they were written");

    // A number below its field's lowest value is refused by the pack, at the field, and nothing changes.
    let before = session.household(id).unwrap();
    let bounded = fields.iter().filter_map(|f| {
        let min = ["Money", "Rate"].iter().find_map(|t| f["ty"].get(t))?["min"].as_f64()?;
        Some((f["name"].as_str()?.to_owned(), min))
    });
    let mut tried = 0;
    for (name, min) in bounded {
        tried += 1;
        let mut wrong = person.clone();
        wrong["pack"][&name] = json!(min - 1.0);
        let error = call(&session, "update_person", json!({"household": id, "person": wrong})).unwrap_err();
        assert_eq!(error.code(), "invalid_plan", "{error}");
        let at = format!("person.pack.{name}");
        assert!(
            error.issues().iter().any(|i| i.code.starts_with("uk.") && i.path.ends_with(&at)),
            "{name}: {:?}",
            error.issues()
        );
        assert_eq!(session.household(id).unwrap(), before, "{name}");
    }
    assert!(tried > 0, "a field with a lowest value: {fields:?}");
}

/// The Scotland sample with two annuity purchases in its first scenario: half of the workplace pension at
/// retirement, tax-free cash first, and one from the ISA, which can't buy an annuity, so the run refuses it.
fn scotland_buying_annuities(session: Session) -> (Session, &'static str, String) {
    use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
    use retirecraft_core::model::stream::StreamBoundary;
    let household = sample::UK_SCOTLAND_SINGLE;
    let h = sample::household_of(household).unwrap();
    let scenario = h.scenarios[0].id.clone();
    let person = h.people[0].id.clone();
    session.hold(h).unwrap();
    let buy = |from: &str, when: StreamBoundary| AnnuityEvent {
        from: from.to_owned(),
        when,
        amount: AnnuityAmount::Share(0.5),
        tax_free_first: true,
        rate: 0.06,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    };
    let annuities = [
        buy("isla-dc", StreamBoundary::AtRetirement(person.clone())),
        buy("isla-isa", StreamBoundary::AtRetirement(person)),
    ];
    let args =
        json!({ "household": household, "scenario": scenario, "annuities": serde_json::to_value(annuities).unwrap() });
    call(&session, "set_annuity_purchases", args).unwrap();
    (session, household, scenario)
}

/// `explain_purchases` gives one row per purchase the run made, each in nominal money, and its pot after is its pot
/// before less what it used; what it used buys income (#203). The refused purchase has no row; its warning says why.
#[test]
fn explain_purchases_gives_each_purchase_s_pot_before_and_after_and_the_income_it_buys() {
    let (session, household, scenario) = scotland_buying_annuities(Session::without_store());
    let out = call(&session, "explain_purchases", json!({ "household": household, "scenario": scenario })).unwrap();
    let rows = out["purchases"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "the pension's purchase, not the ISA's: {out}");
    let row = &rows[0];
    assert_eq!(row["event"], 0, "{row}");
    assert_eq!(row["money"], "nominal", "{row}");
    let n = |k: &str| row[k].as_f64().unwrap_or_else(|| panic!("{k}: {row}"));
    // Each amount is rounded to the penny on its own, so the sums can differ by a penny or two.
    assert!((n("pot_before") - n("used") - n("pot_after")).abs() <= 0.02, "{row}");
    assert!((n("premium") + n("tax_free_cash") - n("used")).abs() <= 0.02, "{row}");
    assert!(n("used") > 0.0 && n("income_per_year") > 0.0, "{row}");
    assert!(n("tax_free_cash") > 0.0 && n("tax_free_cash") < n("used"), "tax-free cash first, as asked: {row}");
    let codes: Vec<&str> = out["warnings"].as_array().unwrap().iter().filter_map(|w| w["code"].as_str()).collect();
    assert!(codes.contains(&"annuity_source_not_allowed"), "{codes:?}");

    // Left out, the scenario is the household's first.
    let first = call(&session, "explain_purchases", json!({ "household": household })).unwrap();
    assert_eq!(first["purchases"], out["purchases"]);
}

#[test]
fn explain_purchases_refuses_an_unknown_household_or_scenario_cleanly() {
    // With a data folder, so an id with no household is looked for there and not found.
    let root = tempfile::tempdir().unwrap();
    let (session, household, _) = scotland_buying_annuities(Session::new(retirecraft_store::Store::new(root.path())));
    let no_household = call(&session, "explain_purchases", json!({ "household": "nobody" })).unwrap_err();
    assert_eq!(no_household.code(), "household_not_found");
    let no_scenario =
        call(&session, "explain_purchases", json!({ "household": household, "scenario": "nothing" })).unwrap_err();
    assert_eq!(no_scenario.code(), "scenario_not_found");
}
