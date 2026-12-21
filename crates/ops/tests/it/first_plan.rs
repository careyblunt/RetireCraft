//! `create_household` with its first plan (docs/07 §9.2, §11.8, #401 part 3): the household and the plan are written
//! together or not at all, and a refusal names the input's path.

use std::collections::BTreeMap;
use std::path::Path;

use retirecraft_core::model::assumptions::{AssumptionSource, DeterministicRate};
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

/// The figures year of the UK pack's cited defaults (uk.md §21.6).
const UK_YEAR: i32 = 2026;

fn folder() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(Store::new(dir.path()));
    (dir, session)
}

/// Every file under `root`, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.insert(path.display().to_string(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn cite(source: &str) -> Value {
    json!({"Cited": {"pack": "uk", "source": source, "figures_year": UK_YEAR}})
}

/// The England couple's people, as the form would give them.
fn couple() -> Vec<Value> {
    let h = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    h.people.iter().map(|p| serde_json::to_value(p).unwrap()).collect()
}

/// A UK couple and a first plan that pass every check, with the pack's cited inflation and moderate return (uk.md
/// §21.3) and nothing else entered.
fn valid() -> Value {
    let people = couple();
    let policies: serde_json::Map<String, Value> = people
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                json!({"retirement": {"year": 2032, "month": 4}, "life_expectancy_age": 90}),
            )
        })
        .collect();
    json!({
        "name": "The Smiths",
        "pack": "uk",
        "region": "eng",
        "currency": "GBP",
        "as_of": {"year": 2026, "month": 4},
        "people": people,
        "scenario": {
            "name": "My plan",
            "people": policies,
            "survivor_expense_factor": 0.7,
            "pack": {"after_freeze": "indexed"},
            "assumptions": {
                "inflation": 0.02,
                "returns": {"moderate": 0.05},
                "sources": {
                    "inflation": cite("S150"),
                    "returns": {"very_aggressive": "NotEntered", "aggressive": "NotEntered", "moderate": cite("S143"), "conservative": "NotEntered", "very_conservative": "NotEntered"},
                    "volatility": {"very_aggressive": "NotEntered", "aggressive": "NotEntered", "moderate": "NotEntered", "conservative": "NotEntered", "very_conservative": "NotEntered"},
                    "correlation": "NotEntered"
                }
            }
        }
    })
}

/// The call refused, the data folder as it was, and the paths of the refusal's issues.
fn refused(args: Value) -> (OpError, Vec<String>) {
    let (dir, session) = folder();
    let before = files(dir.path());
    let error = call(&session, "create_household", args).unwrap_err();
    assert_eq!(files(dir.path()), before, "nothing is written");
    assert!(call(&session, "list_households", json!({})).unwrap()["households"].as_array().unwrap().is_empty());
    let paths = error.issues().iter().map(|i| i.path.clone()).collect();
    (error, paths)
}

#[test]
fn a_household_and_its_first_plan_are_written_together_and_the_plan_projects() {
    let (dir, session) = folder();
    let made = call(&session, "create_household", valid()).unwrap();
    let id = made["id"].as_str().unwrap();
    let on_disk = Store::new(dir.path()).load(id).unwrap().household;
    assert_eq!(on_disk.scenarios.len(), 1, "the plan is written with the household");
    let plan = &on_disk.scenarios[0];
    assert_eq!(plan.name, "My plan");
    assert_eq!(plan.people.len(), on_disk.people.len(), "a policy for each person");
    let a = &plan.assumptions;
    assert!(matches!(a.sources.inflation, AssumptionSource::Cited { .. }), "the citation is kept: {:?}", a.sources);
    // A plan made with a cited return grows at the rate as entered (§11.8).
    assert_eq!(a.deterministic_rate, DeterministicRate::Arithmetic);
    let projected =
        call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"})).unwrap();
    assert!(projected["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
}

#[test]
fn an_entered_return_with_no_volatility_grows_as_entered_and_projects() {
    let mut args = valid();
    args["scenario"]["assumptions"] = json!({"inflation": 0.025, "returns": {"moderate": 0.06}});
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    // `Median` can't be worked out without a volatility (§11.8).
    assert_eq!(plan.assumptions.deterministic_rate, DeterministicRate::Arithmetic);
    // An account on the tier, so the projection needs that tier's return.
    let sample = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let isa = sample.accounts.iter().find(|a| a.id == "ellis-isa").unwrap();
    let mut account = serde_json::to_value(isa).unwrap();
    account["allocation"] = json!("Moderate");
    call(&session, "add_account", json!({"household": id, "account": account})).unwrap();
    let projected =
        call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"})).unwrap();
    assert!(projected["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
}

#[test]
fn one_person_s_plan_stores_all_spending_continuing_and_refuses_a_survivor_factor() {
    let mut args = valid();
    let first = args["people"][0].clone();
    let first_id = first["id"].as_str().unwrap().to_owned();
    args["people"] = json!([first]);
    let policy = args["scenario"]["people"][&first_id].clone();
    args["scenario"]["people"] = json!({ first_id: policy });
    let (_, paths) = refused(args.clone());
    assert_eq!(paths, ["scenario.survivor_expense_factor"]);

    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let stored = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].assumptions.survivor_expense_factor;
    assert_eq!(stored, Some(1.0), "all spending continues");
}

/// The UK pack's survivor share, 0.67 from DWP's HBAI before-housing-costs scale (uk.md §21.7, the lead's decision)
/// [S170].
const UK_SURVIVOR: f64 = 0.67;

#[test]
fn a_uk_couple_s_plan_left_without_a_survivor_factor_starts_at_the_cited_share_and_projects() {
    let mut args = valid();
    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    let a = &plan.assumptions;
    assert_eq!(a.survivor_expense_factor, Some(UK_SURVIVOR));
    assert_eq!(
        a.sources.survivor_expense_factor,
        AssumptionSource::Cited { pack: "uk".to_owned(), source: "S170".to_owned(), figures_year: UK_YEAR },
        "recorded as the pack's, not the user's own"
    );
    let projected =
        call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"})).unwrap();
    assert!(projected["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
}

#[test]
fn a_couple_s_own_survivor_factor_is_kept_as_their_own() {
    let (dir, session) = folder();
    let id = call(&session, "create_household", valid()).unwrap()["id"].as_str().unwrap().to_owned();
    let a = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].assumptions.clone();
    assert_eq!(a.survivor_expense_factor, Some(0.7));
    assert_eq!(a.sources.survivor_expense_factor, AssumptionSource::Entered);
}

/// The assumptions a form sends for `pack`: each of the pack's cited defaults, with its `Cited` source, as
/// `describe_pack` gives them (docs/07 §11.8).
fn cited_assumptions(pack: &str) -> Value {
    let described = call(&Session::without_store(), "describe_pack", json!({"pack": pack})).unwrap();
    let defaults = &described["defaults"];
    let cite = |entry: &Value| json!({"Cited": {"pack": pack, "source": entry["source"]["id"], "figures_year": entry["source"]["figures_year"]}});
    let tiers = ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"];
    let (mut returns, mut volatility) = (json!({}), json!({}));
    let (mut returns_from, mut volatility_from) = (json!({}), json!({}));
    for tier in tiers {
        returns[tier] = defaults["returns"][tier]["value"].clone();
        returns_from[tier] = cite(&defaults["returns"][tier]);
        volatility[tier] = defaults["volatility"][tier]["value"].clone();
        volatility_from[tier] = cite(&defaults["volatility"][tier]);
    }
    json!({
        "inflation": defaults["inflation"]["value"], "returns": returns, "volatility": volatility,
        "correlation": {"Uniform": defaults["correlation"]["value"]},
        "sources": {
            "inflation": cite(&defaults["inflation"]), "returns": returns_from, "volatility": volatility_from,
            "correlation": cite(&defaults["correlation"]),
        },
    })
}

/// A US couple and a first plan as the form sends it: every default the pack cites (us.md §20, §22), no survivor
/// share, which the pack supplies.
fn us_couple() -> Value {
    let person =
        |id: &str, year: i32| json!({"id": id, "name": id, "birth": {"year": year, "month": 5, "day": 20}, "pack": {}});
    let policy = json!({"retirement": {"year": 2030, "month": 1}, "life_expectancy_age": 90});
    json!({
        "name": "The Lees", "pack": "us", "region": "oh", "currency": "USD", "as_of": {"year": 2026, "month": 1},
        "people": [person("ann", 1964), person("bo", 1966)],
        "scenario": {
            "name": "My plan", "people": {"ann": policy, "bo": policy}, "pack": {"filing_status": "married_filing_jointly"},
            "assumptions": cited_assumptions("us"),
        }
    })
}

/// One of the Illinois sample's accounts, in `tier` ("VeryConservative", "Moderate", ...).
fn us_account(tier: &str) -> Value {
    let sample = sample::household_of(sample::US_ILLINOIS_COUPLE).unwrap();
    let mut account = serde_json::to_value(&sample.accounts[0]).unwrap();
    account["allocation"] = json!(tier);
    account["owner"] = json!("ann");
    account
}

#[test]
fn a_us_couple_s_plan_starts_at_the_cited_survivor_share_and_projects_with_what_the_pack_cites() {
    let (dir, session) = folder();
    let id = call(&session, "create_household", us_couple()).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    let a = &plan.assumptions;
    assert_eq!(a.survivor_expense_factor, Some(0.71), "us.md §20.4");
    assert!(
        matches!(&a.sources.survivor_expense_factor, AssumptionSource::Cited { pack, source, .. } if pack == "us" && source == "S149")
    );
    assert_eq!(a.deterministic_rate, DeterministicRate::Arithmetic, "a cited return grows as entered");
    // An account on the most cautious tier, whose return the pack cites, projects.
    call(&session, "add_account", json!({"household": id, "account": us_account("VeryConservative")})).unwrap();
    let run = |method: &str| call(&session, "project", json!({"household": id, "scenario": plan.id, "method": method}));
    assert!(run("deterministic").unwrap()["periods"].as_array().is_some_and(|p| !p.is_empty()));
}

/// A couple on the flat test pack, which publishes no default of any kind, and a first plan with nothing entered but
/// inflation.
fn flat_couple() -> Value {
    let person =
        |id: &str, year: i32| json!({"id": id, "name": id, "birth": {"year": year, "month": 5, "day": 20}, "pack": {}});
    let policy = json!({"retirement": {"year": 2030, "month": 1}, "life_expectancy_age": 90});
    json!({
        "name": "The Lees", "pack": "flat", "region": null, "currency": "USD", "as_of": {"year": 2026, "month": 1},
        "people": [person("ann", 1964), person("bo", 1966)],
        "scenario": {"name": "My plan", "people": {"ann": policy, "bo": policy}, "pack": {}, "assumptions": {"inflation": 0.025}}
    })
}

#[test]
fn a_couple_s_plan_on_a_pack_with_no_survivor_share_is_created_with_it_not_entered_and_the_run_says_so() {
    let (dir, session) = folder();
    let id = call(&session, "create_household", flat_couple()).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    assert_eq!(plan.assumptions.survivor_expense_factor, None, "no figure is invented");
    assert_eq!(plan.assumptions.sources.survivor_expense_factor, AssumptionSource::NotEntered);
    let refused = call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"}))
        .unwrap_err();
    assert_eq!(refused.code(), "assumption_not_entered");
    assert_eq!(refused.data().unwrap()["assumption"], json!("survivor_expense_factor"));
}

/// The five tiers' names in an account's `allocation` and in an assumption's path.
const TIERS: [(&str, &str); 5] = [
    ("VeryConservative", "very_conservative"),
    ("Conservative", "conservative"),
    ("Moderate", "moderate"),
    ("Aggressive", "aggressive"),
    ("VeryAggressive", "very_aggressive"),
];

/// Creates `args`' household, gives it one account in each tier, and checks that its plan projects and that Monte Carlo
/// runs: no run is refused with `assumption_not_entered` (#614).
fn every_tier_projects_and_runs(args: Value, account: impl Fn(&str) -> Value) {
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].id.clone();
    for (tier, _) in TIERS {
        let mut account = account(tier);
        account["id"] = json!(format!("{tier}-account"));
        call(&session, "add_account", json!({"household": id, "account": account})).unwrap();
    }
    let deterministic =
        call(&session, "project", json!({"household": id, "scenario": plan, "method": "deterministic"})).unwrap();
    assert!(deterministic["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
    let mc = call(&session, "project", json!({"household": id, "scenario": plan, "method": "monte_carlo"}));
    assert!(mc.is_ok(), "Monte Carlo runs: {:?}", mc.err());
}

#[test]
fn a_us_household_with_an_account_in_every_tier_projects_and_runs_monte_carlo_with_what_the_pack_cites() {
    every_tier_projects_and_runs(us_couple(), us_account);
}

#[test]
fn a_uk_household_with_an_account_in_every_tier_projects_and_runs_monte_carlo_with_what_the_pack_cites() {
    let mut args = valid();
    args["scenario"]["assumptions"] = cited_assumptions("uk");
    let sample = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    every_tier_projects_and_runs(args, |tier| {
        let mut account = serde_json::to_value(&sample.accounts[0]).unwrap();
        account["allocation"] = json!(tier);
        account
    });
}

#[test]
fn a_tier_a_pack_gives_no_return_for_is_refused_by_name_and_so_is_every_monte_carlo_run() {
    // The flat test pack publishes no default (docs/07 §11.8), so it keeps the plain-words refusal's guard now that the
    // UK and US packs cite every tier (#614).
    let (_dir, session) = folder();
    let id = call(&session, "create_household", flat_couple()).unwrap()["id"].as_str().unwrap().to_owned();
    let scenario =
        call(&session, "get_household", json!({"household": id})).unwrap()["household"]["scenarios"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
    let flat = sample::household().unwrap();
    for (tier, named) in TIERS {
        let mut account = serde_json::to_value(&flat.accounts[0]).unwrap();
        account["allocation"] = json!(tier);
        account["owner"] = json!("ann");
        account["id"] = json!(format!("{tier}-account"));
        call(&session, "add_account", json!({"household": id, "account": account})).unwrap();
        let refused =
            call(&session, "project", json!({"household": id, "scenario": scenario, "method": "deterministic"}))
                .unwrap_err();
        assert_eq!(refused.code(), "assumption_not_entered", "{tier}");
        assert_eq!(refused.data().unwrap()["assumption"], json!(format!("returns.{named}")), "{tier}");
        call(&session, "remove_account", json!({"household": id, "id": format!("{tier}-account"), "confirm": true}))
            .unwrap();
    }
    // Monte Carlo needs the returns too, so an account in a tier with none is refused there as well.
    let mut account = serde_json::to_value(&flat.accounts[0]).unwrap();
    account["owner"] = json!("ann");
    account["id"] = json!("mc-account");
    call(&session, "add_account", json!({"household": id, "account": account})).unwrap();
    let mc = call(&session, "project", json!({"household": id, "scenario": scenario, "method": "monte_carlo"}));
    assert_eq!(mc.unwrap_err().code(), "assumption_not_entered");
}

#[test]
fn a_second_person_gives_each_plan_the_cited_survivor_share() {
    let mut args = valid();
    let people = args["people"].as_array().unwrap().clone();
    let second = people[1].clone();
    let second_id = second["id"].as_str().unwrap().to_owned();
    args["people"] = json!([people[0]]);
    args["scenario"]["people"].as_object_mut().unwrap().remove(&second_id);
    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let policy = json!({"retirement": {"year": 2032, "month": 4}, "life_expectancy_age": 90});
    call(&session, "add_person", json!({"household": id, "person": second, "policy": policy})).unwrap();
    call(&session, "save", json!({"household": id})).unwrap();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    assert_eq!(plan.assumptions.survivor_expense_factor, Some(UK_SURVIVOR), "the one-person plan's 1 is not kept");
    assert!(
        matches!(&plan.assumptions.sources.survivor_expense_factor, AssumptionSource::Cited { source, .. } if source == "S170")
    );
}

#[test]
fn a_bad_person_field_writes_nothing_and_names_its_path() {
    let mut args = valid();
    args["people"][1]["pack"]["lump_sum_allowance_used"] = json!("lots");
    let (error, paths) = refused(args);
    assert_eq!(error.code(), "invalid_plan");
    assert_eq!(paths, ["people[1].pack.lump_sum_allowance_used"]);
}

#[test]
fn a_bad_plan_field_writes_nothing_and_names_its_path() {
    let mut args = valid();
    args["scenario"]["pack"]["after_freeze"] = json!("sometimes");
    let (_, paths) = refused(args);
    assert_eq!(paths, ["scenario.pack.after_freeze"]);

    let mut args = valid();
    let second = args["people"][1]["id"].as_str().unwrap().to_owned();
    args["scenario"]["people"][&second]["retirement"] = json!({"year": 1900, "month": 1});
    let (_, paths) = refused(args);
    assert_eq!(paths, [format!("scenario.people.{second}.retirement")]);
}

#[test]
fn a_cited_source_that_is_not_the_pack_s_default_is_refused() {
    let mut args = valid();
    args["scenario"]["assumptions"]["inflation"] = json!(0.03);
    let (error, paths) = refused(args);
    assert!(error.issues().iter().all(|i| i.code == "assumption_source_mismatch"), "{:?}", error.issues());
    assert_eq!(paths, ["scenario.assumptions.sources.inflation"]);
}

#[test]
fn a_share_entered_before_a_person_was_removed_is_kept_when_one_is_added_back() {
    let (_dir, session) = folder();
    let mut args = valid();
    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let h = call(&session, "get_household", json!({"household": id})).unwrap()["household"].clone();
    let scenario = h["scenarios"][0]["id"].as_str().unwrap().to_owned();
    let mut a = h["scenarios"][0]["assumptions"].clone();
    a["survivor_expense_factor"] = json!(0.5);
    call(&session, "set_assumptions", json!({"household": id, "scenario": scenario, "assumptions": a})).unwrap();
    let second = h["people"][1].clone();
    let second_id = second["id"].as_str().unwrap().to_owned();
    call(&session, "remove_person", json!({"household": id, "id": second_id, "confirm": true})).unwrap();
    let policy = json!({"retirement": {"year": 2032, "month": 4}, "life_expectancy_age": 90});
    call(&session, "add_person", json!({"household": id, "person": second, "policy": policy})).unwrap();
    let a =
        &call(&session, "get_household", json!({"household": id})).unwrap()["household"]["scenarios"][0]["assumptions"];
    assert_eq!(a["survivor_expense_factor"], json!(0.5), "the user's share is kept");
    assert_eq!(a["sources"]["survivor_expense_factor"], json!("Entered"));
}

#[test]
fn the_published_share_sent_over_an_equal_share_of_ones_own_is_cited() {
    let (_dir, session) = folder();
    let mut args = valid();
    args["scenario"]["survivor_expense_factor"] = json!(UK_SURVIVOR);
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let h = call(&session, "get_household", json!({"household": id})).unwrap()["household"].clone();
    let a = h["scenarios"][0]["assumptions"].clone();
    assert_eq!(a["sources"]["survivor_expense_factor"], json!("Entered"), "given on Create: the user's own");
    let scenario = h["scenarios"][0]["id"].clone();
    // Sent unchanged, it stays the user's own; sent with the pack's citation asked for, it is cited.
    call(&session, "set_assumptions", json!({"household": id, "scenario": scenario, "assumptions": a})).unwrap();
    let kept =
        &call(&session, "get_household", json!({"household": id})).unwrap()["household"]["scenarios"][0]["assumptions"];
    assert_eq!(kept["sources"]["survivor_expense_factor"], json!("Entered"));
    let mut a = a;
    a["sources"]["survivor_expense_factor"] = cite("S170");
    call(&session, "set_assumptions", json!({"household": id, "scenario": scenario, "assumptions": a})).unwrap();
    let after =
        &call(&session, "get_household", json!({"household": id})).unwrap()["household"]["scenarios"][0]["assumptions"];
    assert_eq!(after["sources"]["survivor_expense_factor"]["Cited"]["source"], json!("S170"), "{after}");
}
