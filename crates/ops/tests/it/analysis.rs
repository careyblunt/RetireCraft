//! The projection group beyond `project`, through the registry (docs/07 §9.2). Every check is a relation between runs or
//! between parts of one result: no figure here is one we chose (rule 28, R20). Monte Carlo and the back-test run few
//! paths and few years, from a seed.

use std::sync::atomic::Ordering;

use retirecraft_core::model::stream::SpendingClass;
use retirecraft_core::spending::{GuardrailMeasure, Restore, SpendingRule};
use retirecraft_ops::project::{Output, RunControl};
use retirecraft_ops::{OpError, Session, call, call_with, sample};
use serde_json::{Value, json};

fn session() -> Session {
    let session = Session::without_store();
    session.hold(sample::household().unwrap()).unwrap();
    session
}

/// The sample, and a second scenario that differs from it only in its inflation.
fn two_scenarios() -> Session {
    let mut h = sample::household().unwrap();
    let mut other = h.scenarios[0].clone();
    other.id = "other".to_owned();
    other.name = "Other".to_owned();
    other.assumptions.inflation = other.assumptions.inflation.map(|i| i + 0.02);
    h.scenarios.push(other);
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

fn args(extra: Value) -> Value {
    let mut base = json!({"household": sample::ID, "scenario": sample::SCENARIO});
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        base.extend(extra.clone());
    }
    base
}

fn cancelled() -> RunControl {
    let control = RunControl::default();
    control.cancel.store(true, Ordering::Relaxed);
    control
}

fn num(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn project(session: &Session) -> Output {
    let out = call(session, "project", args(json!({"method": "deterministic", "real": false}))).unwrap();
    serde_json::from_value(out).unwrap()
}

#[test]
fn every_run_stops_when_cancelled_and_says_so() {
    let session = two_scenarios();
    let history = history(1980, 30, 0.07);
    let runs = [
        ("explain_year", args(json!({"tax_year": 2030}))),
        ("monte_carlo", args(json!({"paths": 20}))),
        ("backtest", args(json!({"history": history, "stock_share": shares(0.6)}))),
        ("sustainable_spending", args(json!({"paths": 20}))),
        ("compare", json!({"household": sample::ID, "scenarios": ["base", "other"], "paths": 20})),
    ];
    for (op, args) in runs {
        let error = call_with(&session, op, args, Some(&cancelled())).unwrap_err();
        assert_eq!(error.code(), "cancelled", "{op}: {error}");
    }
}

#[test]
fn a_scenario_that_cannot_be_prepared_gives_the_codes_project_gives() {
    let session = session();
    for op in ["explain_year", "monte_carlo", "sustainable_spending"] {
        let mut bad = json!({"household": sample::ID, "scenario": "nope"});
        if op == "explain_year" {
            bad["tax_year"] = json!(2030);
        }
        let error = call(&session, op, bad).unwrap_err();
        assert!(matches!(error, OpError::NoScenario { .. }), "{op}: {error}");
        assert_eq!(error.code(), "scenario_not_found");
    }
    let error = call(&session, "monte_carlo", args(json!({"paths": 0}))).unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
}

#[test]
fn explain_year_agrees_with_the_projection_s_own_year_and_its_lines_add_up() {
    let session = session();
    let table = project(&session);
    for period in table.periods.iter().step_by(7) {
        let e = call(&session, "explain_year", args(json!({"tax_year": period.tax_year, "real": false}))).unwrap();
        assert_eq!(num(&e["income"]["total"]), period.income);
        assert_eq!(num(&e["spending"]["total"]), period.expenses);
        assert_eq!(num(&e["tax"]["total"]), period.taxes);
        assert_eq!(num(&e["spending"]["shortfall"]), period.shortfall);
        // Each part is rounded once on its own, so a sum of parts is within one minor unit for each part.
        let parts = |key: &str, list: &str| -> (f64, usize) {
            let items = e[key][list].as_array().unwrap();
            (items.iter().map(|i| num(&i["amount"])).sum(), items.len())
        };
        let (income, n) = parts("income", "by_stream");
        assert!((income - period.income).abs() <= 0.005 * (n as f64 + 1.0), "{income} vs {}", period.income);
        let (spending, n) = parts("spending", "by_stream");
        assert!((spending - period.expenses).abs() <= 0.005 * (n as f64 + 1.0), "{spending} vs {}", period.expenses);
        let (withdrawn, n) = parts("withdrawals", "by_account");
        assert!((withdrawn - num(&e["withdrawals"]["total"])).abs() <= 0.005 * (n as f64 + 1.0));
    }
}

#[test]
fn explain_year_refuses_a_year_the_projection_does_not_cover() {
    let error = call(&session(), "explain_year", args(json!({"tax_year": 1900}))).unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
}

#[test]
fn real_amounts_are_not_more_than_nominal_ones_in_a_year_after_the_start() {
    let session = session();
    let table = project(&session);
    let year = table.periods.last().unwrap().tax_year;
    let nominal = call(&session, "explain_year", args(json!({"tax_year": year, "real": false}))).unwrap();
    let real = call(&session, "explain_year", args(json!({"tax_year": year, "real": true}))).unwrap();
    assert!(num(&real["spending"]["total"]) < num(&nominal["spending"]["total"]));
    assert_eq!(real["real"], json!(true));
}

#[test]
fn monte_carlo_is_reproducible_from_its_seed_and_its_bands_are_ordered() {
    let session = session();
    let run = |seed: u64| call(&session, "monte_carlo", args(json!({"paths": 40, "seed": seed}))).unwrap();
    let (a, b, c) = (run(3), run(3), run(4));
    assert_eq!(a, b, "the same seed gives the same result");
    assert_ne!(a["result"]["bands"], c["result"]["bands"], "another seed draws other paths");
    let rate = num(&a["result"]["success_rate"]);
    assert!((0.0..=1.0).contains(&rate));
    let bands = a["result"]["bands"].as_array().unwrap();
    let table = project(&session);
    assert_eq!(bands.len(), table.periods.len(), "one band for each tax year the projection has");
    for band in bands {
        let p: Vec<f64> = ["p10", "p25", "p50", "p75", "p90"].iter().map(|k| num(&band[*k])).collect();
        assert!(p.windows(2).all(|w| w[0] <= w[1]), "{band}");
    }
    let failed: u64 = a["result"]["diagnostics"]["depletion_by_tax_year"]
        .as_array()
        .unwrap()
        .iter()
        .map(|y| y["paths"].as_u64().unwrap())
        .sum();
    let paths = a["result"]["paths"].as_u64().unwrap();
    let succeeded = a["result"]["succeeded"].as_u64().unwrap();
    assert_eq!(failed + succeeded, paths, "every path either lasted or ran short in one tax year");
}

/// The sample with its living costs discretionary and a guardrail on the planned path, which cuts on the paths that
/// fall behind it.
fn with_a_guardrail() -> Session {
    let mut h = sample::household().unwrap();
    let scenario = &mut h.scenarios[0];
    for stream in scenario.streams.iter_mut().filter(|s| s.id == "living") {
        stream.class = SpendingClass::Discretionary;
    }
    scenario.spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::PlannedPath,
        trigger: 0.9,
        release: 1.0,
        cut: 0.2,
        restore: Restore::AtOnce,
    };
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

#[test]
fn each_tax_year_carries_the_share_of_paths_cut_only_when_a_spending_rule_acts() {
    // #216. Without a rule, no tax year carries a share.
    let plain = call(&session(), "monte_carlo", args(json!({"paths": 40, "seed": 3}))).unwrap();
    for band in plain["result"]["bands"].as_array().unwrap() {
        assert!(band.get("cut_share").is_none(), "{band}");
    }
    let session = with_a_guardrail();
    let run = || call(&session, "monte_carlo", args(json!({"paths": 40, "seed": 3}))).unwrap();
    let out = run();
    let paths = num(&out["result"]["paths"]);
    let bands = out["result"]["bands"].as_array().unwrap();
    for band in bands {
        let share = num(&band["cut_share"]);
        assert!((0.0..=1.0).contains(&share), "{band}");
        assert!(band["tax_year"].is_i64() && band["label"].is_string(), "under its tax year: {band}");
        let cut = share * paths;
        assert!((cut - cut.round()).abs() < 1e-9, "a count of all the paths that ran: {band}");
    }
    assert!(bands.iter().any(|b| num(&b["cut_share"]) > 0.0), "some paths were cut");
    assert_eq!(out, run(), "the same seed gives the same shares (R6)");
}

fn shares(share: f64) -> Value {
    json!({
        "very_aggressive": share, "aggressive": share, "moderate": share, "conservative": share, "very_conservative": share
    })
}

/// `years` consecutive years from `first`, each earning `stocks` on stocks, a little on bonds and 2% inflation.
fn history(first: i32, years: i32, stocks: f64) -> Value {
    let years: Vec<Value> =
        (0..years).map(|i| json!({"year": first + i, "stocks": stocks, "bonds": 0.02, "inflation": 0.02})).collect();
    json!({"source": "a test series", "years": years})
}

#[test]
fn a_backtest_covers_each_start_year_and_a_worse_history_depletes_no_fewer() {
    let session = session();
    let run = |stocks: f64| {
        let out =
            call(&session, "backtest", args(json!({"history": history(1950, 40, stocks), "stock_share": shares(0.6)})))
                .unwrap();
        out["result"].clone()
    };
    let (kind, harsh) = (run(0.08), run(-0.12));
    let cohorts = kind["cohorts"].as_array().unwrap();
    assert_eq!(cohorts.len(), 40);
    let years: Vec<i64> = cohorts.iter().map(|c| c["start_year"].as_i64().unwrap()).collect();
    assert!(years.windows(2).all(|w| w[1] == w[0] + 1), "oldest first, one for each year of history");
    let total: u64 = ["succeeded", "depleted", "in_progress"].iter().map(|k| kind[*k].as_u64().unwrap()).sum();
    assert_eq!(total, 40);
    assert_eq!(kind["source"], json!("a test series"));
    assert!(harsh["depleted"].as_u64() >= kind["depleted"].as_u64());
    // A start year too recent for the whole plan is counted and shown, and left out of the rate.
    assert!(kind["in_progress"].as_u64().unwrap() > 0 || kind["periods"].as_u64().unwrap() <= 1);
}

#[test]
fn a_backtest_refuses_a_history_with_a_gap_and_a_share_that_is_not_a_fraction() {
    let session = session();
    let mut gap = history(1950, 5, 0.05);
    gap["years"][3]["year"] = json!(1960);
    let error = call(&session, "backtest", args(json!({"history": gap, "stock_share": shares(0.6)}))).unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
    let error =
        call(&session, "backtest", args(json!({"history": history(1950, 5, 0.05), "stock_share": shares(1.5)})))
            .unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
}

#[test]
fn comparing_a_scenario_with_itself_shows_no_difference_and_naming_no_best() {
    let session = session();
    let out = call(&session, "compare", json!({"household": sample::ID, "scenarios": ["base", "base"], "paths": 20}))
        .unwrap();
    let rows = out["scenarios"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["results"], rows[1]["results"]);
    let differences = rows[1]["difference_from_first"].as_object().unwrap();
    assert!(!differences.is_empty());
    assert!(differences.values().all(|d| num(d) == 0.0), "{differences:?}");
    let text = out.to_string().to_lowercase();
    assert!(!text.contains("best") && !text.contains("better") && !text.contains("recommend"), "R17");
}

#[test]
fn comparing_two_scenarios_gives_each_one_s_difference_from_the_first() {
    let session = two_scenarios();
    let out = call(
        &session,
        "compare",
        json!({"household": sample::ID, "scenarios": ["base", "other"], "method": "deterministic", "real": false}),
    )
    .unwrap();
    let rows = out["scenarios"].as_array().unwrap();
    let (a, b) = (&rows[0]["results"], &rows[1]["results"]);
    assert!(rows[0]["difference_from_first"].is_null());
    let diff = &rows[1]["difference_from_first"];
    for key in ["end_net_worth", "lifetime_tax", "lifetime_spending", "converted_total"] {
        assert!((num(&b[key]) - num(&a[key]) - num(&diff[key])).abs() < 1e-3, "{key}");
    }
    assert!(diff.as_object().unwrap().values().any(|d| num(d) != 0.0), "other inflation changes something");
    // The first scenario's result is what `project` gives for it.
    let table = project(&session);
    assert_eq!(num(&a["end_net_worth"]), table.summary.end_net_worth);
    // `project` sums its rounded periods; `compare` rounds the sum once (P8), so they agree to a unit a period.
    assert!((num(&a["lifetime_tax"]) - table.summary.total_tax).abs() <= 0.005 * table.periods.len() as f64);
    assert!(out["scenarios"][0]["monte_carlo"].is_null());
}

#[test]
fn compare_needs_two_scenarios() {
    let error = call(&session(), "compare", json!({"household": sample::ID, "scenarios": ["base"]})).unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
}

fn sustainable(session: &Session, extra: Value) -> Value {
    let mut all = args(json!({"paths": 30, "band": [], "seed": 1}));
    if let (Some(all), Some(extra)) = (all.as_object_mut(), extra.as_object()) {
        all.extend(extra.clone());
    }
    call(session, "sustainable_spending", all).unwrap()
}

#[test]
fn more_savings_do_not_lower_sustainable_spending() {
    let run = |factor: f64| {
        let mut h = sample::household().unwrap();
        for account in &mut h.accounts {
            for o in &mut account.observations {
                o.balance *= factor;
            }
        }
        let session = Session::without_store();
        session.hold(h).unwrap();
        sustainable(&session, json!({}))
    };
    let (small, large) = (run(1.0), run(2.0));
    for out in [&small, &large] {
        assert_eq!(out["chosen"]["outcome"], json!("found"), "{out}");
    }
    assert!(num(&large["chosen"]["annual_spending"]) >= num(&small["chosen"]["annual_spending"]));
    // The plan's own spending does not depend on the savings.
    assert_eq!(small["current"]["annual_spending"], large["current"]["annual_spending"]);
}

#[test]
fn a_higher_share_never_gives_higher_spending_and_the_wording_states_a_share_of_paths() {
    let session = session();
    let out = sustainable(&session, json!({"band": [0.6, 0.95]}));
    let spending = |level: &Value| num(&level["annual_spending"]);
    let band = out["band"].as_array().unwrap();
    assert_eq!(band.len(), 2);
    assert!(spending(&band[0]) >= spending(&out["chosen"]) && spending(&out["chosen"]) >= spending(&band[1]));
    let statement = out["chosen"]["statement"].as_str().unwrap();
    assert!(statement.contains("simulated paths last to the end of the plan"), "{statement}");
    assert!(!out.to_string().to_lowercase().contains("safe"), "never \"you can safely spend\" (§7.10)");
}

#[test]
fn a_target_that_is_not_a_share_is_refused_as_a_bad_argument() {
    let error = call(&session(), "sustainable_spending", args(json!({"rate": 1.5, "paths": 10}))).unwrap_err();
    assert_eq!(error.code(), "bad_arguments");
    for bad in [json!({"rate": 0.0}), json!({"band": [0.7, 2.0]}), json!({"band": [-0.1]})] {
        let error = call(&session(), "sustainable_spending", args(bad)).unwrap_err();
        assert_eq!(error.code(), "bad_arguments");
    }
}

/// The sample with a shared event that "other" switches off and "base" scales, an event of "other"'s own, and a
/// third scenario that shows its amounts in today's money.
fn with_overrides() -> Session {
    use retirecraft_core::Character;
    use retirecraft_core::model::event::{Effect, Event, EventCategory, EventEnd, EventOverride};
    use retirecraft_core::model::stream::{GrowthRule, SpendingClass, StreamBoundary, StreamDirection};
    let event = |id: &str| Event {
        id: id.to_owned(),
        name: id.to_owned(),
        category: EventCategory::Other,
        about: None,
        start: StreamBoundary::PlanStart,
        end: Some(EventEnd::For { months: 24 }),
        effects: vec![Effect::Flow {
            direction: StreamDirection::Expense,
            annual_amount: 1000.0,
            growth: GrowthRule::None,
            class: SpendingClass::Discretionary,
            character: Character::Earnings,
            counterparty: None,
        }],
        note: String::new(),
    };
    let mut h = sample::household().unwrap();
    h.events.push(event("shared"));
    let mut other = h.scenarios[0].clone();
    other.id = "other".to_owned();
    other.name = "Other".to_owned();
    other.events.push(event("mine"));
    other.event_overrides.insert("shared".to_owned(), EventOverride { enabled: Some(false), ..Default::default() });
    h.scenarios[0]
        .event_overrides
        .insert("shared".to_owned(), EventOverride { scale: Some(2.0), ..Default::default() });
    h.scenarios.push(other);
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

#[test]
fn compare_lists_each_scenario_s_overrides_switched_off_events_and_own_events() {
    let out = call(
        &with_overrides(),
        "compare",
        json!({"household": sample::ID, "scenarios": ["base", "other"], "method": "deterministic"}),
    )
    .unwrap();
    let rows = out["scenarios"].as_array().unwrap();
    let (base, other) = (&rows[0]["overrides"], &rows[1]["overrides"]);
    assert_eq!(base["event_overrides"][0]["event"], json!("shared"));
    assert_eq!(base["event_overrides"][0]["fields"], json!(["scale"]));
    assert_eq!(base["switched_off"], json!([]));
    assert_eq!(base["own_events"], json!([]));
    assert_eq!(other["event_overrides"][0]["fields"], json!(["enabled"]));
    assert_eq!(other["switched_off"], json!(["shared"]));
    assert_eq!(other["own_events"][0]["id"], json!("mine"));
}

#[test]
fn compare_uses_one_money_for_every_scenario_the_first_one_s_unless_told() {
    let mut h = sample::household().unwrap();
    h.scenarios[0].display.real = false;
    let mut same = h.scenarios[0].clone();
    same.id = "same".to_owned();
    same.display.real = true;
    h.scenarios.push(same);
    let session = Session::without_store();
    session.hold(h).unwrap();
    let compare = |order: [&str; 2], real: Value| {
        let mut a = json!({"household": sample::ID, "scenarios": order, "method": "deterministic"});
        if !real.is_null() {
            a["real"] = real;
        }
        call(&session, "compare", a).unwrap()
    };
    // The two scenarios differ only in how they display, so with one money they show no difference at all.
    let out = compare(["base", "same"], Value::Null);
    assert_eq!(out["real"], json!(false));
    assert!(out["scenarios"][1]["difference_from_first"].as_object().unwrap().values().all(|d| num(d) == 0.0));
    let reversed = compare(["same", "base"], Value::Null);
    assert_eq!(reversed["real"], json!(true));
    assert!(reversed["scenarios"][1]["difference_from_first"].as_object().unwrap().values().all(|d| num(d) == 0.0));
    assert!(
        num(&reversed["scenarios"][0]["results"]["lifetime_spending"])
            < num(&out["scenarios"][0]["results"]["lifetime_spending"])
    );
    assert_eq!(compare(["same", "base"], json!(false))["real"], json!(false));
}

#[test]
fn compare_carries_each_scenario_s_projection_warnings_tagged_with_it() {
    // A scenario that spends far more than its savings runs short, which the projection says.
    let mut h = sample::household().unwrap();
    let mut broke = h.scenarios[0].clone();
    broke.id = "broke".to_owned();
    for stream in &mut broke.streams {
        stream.annual_amount *= 50.0;
    }
    h.scenarios.push(broke);
    let session = Session::without_store();
    session.hold(h).unwrap();
    let out = call(
        &session,
        "compare",
        json!({"household": sample::ID, "scenarios": ["base", "broke"], "method": "deterministic"}),
    )
    .unwrap();
    let warnings = out["warnings"].as_array().unwrap();
    let of = |scenario: &str| -> Vec<String> {
        warnings
            .iter()
            .filter(|w| w["data"]["scenario"] == json!(scenario))
            .map(|w| w["code"].as_str().unwrap().to_owned())
            .collect()
    };
    // Each scenario's warnings are what `project` gives for it, and `compare` says which scenario each is from.
    for id in ["base", "broke"] {
        let args = json!({"household": sample::ID, "scenario": id, "method": "deterministic"});
        let projected = call(&session, "project", args).unwrap();
        let mut expected: Vec<String> =
            projected["warnings"].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap().to_owned()).collect();
        let mut got = of(id);
        expected.sort();
        got.sort();
        assert!(!expected.is_empty(), "the test needs a warning to carry");
        assert_eq!(got, expected, "{id}");
    }
}

#[test]
fn every_result_of_the_group_carries_the_figures_and_the_disclaimer() {
    let session = two_scenarios();
    let history = history(1980, 30, 0.07);
    let runs = [
        ("explain_year", args(json!({"tax_year": 2030}))),
        ("monte_carlo", args(json!({"paths": 10}))),
        ("backtest", args(json!({"history": history, "stock_share": shares(0.6)}))),
        ("sustainable_spending", args(json!({"paths": 10, "band": []}))),
        ("compare", json!({"household": sample::ID, "scenarios": ["base", "other"], "method": "deterministic"})),
    ];
    let projected: Output =
        serde_json::from_value(call(&session, "project", args(json!({"method": "deterministic"}))).unwrap()).unwrap();
    for (op, a) in runs {
        let out = call(&session, op, a).unwrap();
        let years = out["figures"]["years"].as_array().unwrap();
        assert_eq!(years.len(), projected.figures.years.len(), "{op}");
        assert!(years.iter().all(|y| !y["sources"].as_array().unwrap().is_empty()), "{op}: R18");
        assert_eq!(
            out["figures"]["later_years"]["rule"],
            serde_json::to_value(projected.figures.later_years.as_ref().unwrap().rule).unwrap()
        );
        assert_eq!(out["disclaimer"]["code"], json!(projected.disclaimer.code), "{op}");
        assert_eq!(out["disclaimer"]["text"], json!(projected.disclaimer.text), "{op}");
    }
}

#[test]
fn a_sustainable_level_the_search_could_not_name_has_no_factor_and_no_amount() {
    // No savings and only essential spending, which a discretionary-only search cannot scale: the target is out of reach.
    let mut h = sample::household().unwrap();
    for account in &mut h.accounts {
        for o in &mut account.observations {
            o.balance = 0.0;
        }
    }
    let session = Session::without_store();
    session.hold(h).unwrap();
    let out = sustainable(&session, json!({"rate": 1.0, "scope": "discretionary_only"}));
    let chosen = &out["chosen"];
    assert_ne!(chosen["outcome"], json!("found"), "the input must not reach the target: {chosen}");
    assert!(chosen["factor"].is_null() && chosen["annual_spending"].is_null(), "{chosen}");
}

#[test]
fn the_diagnostics_name_each_tax_year_and_the_retirement_by_the_projection_s_own_periods() {
    let session = Session::without_store();
    let household = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let scenario = household.scenarios[0].id.clone();
    session.hold(household).unwrap();
    let of = json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": scenario});
    let mut run = of.clone();
    run["method"] = json!("deterministic");
    let periods = call(&session, "project", run).unwrap()["periods"].as_array().unwrap().clone();
    let mut mc = of;
    mc["paths"] = json!(20);
    let diagnostics = call(&session, "monte_carlo", mc).unwrap()["result"]["diagnostics"].clone();

    // Each bucket of the depletion histogram is the projection's period of the same index.
    let depletion = diagnostics["depletion_by_tax_year"].as_array().unwrap();
    assert_eq!(depletion.len(), periods.len());
    for (bucket, period) in depletion.iter().zip(&periods) {
        assert_eq!(bucket["tax_year"], period["tax_year"]);
    }

    // `retirement` is the first period that starts at or after the first person's retirement.
    let stored = call(&session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
    let first_retirement = stored["household"]["scenarios"][0]["people"]
        .as_object()
        .unwrap()
        .values()
        .map(|p| {
            format!(
                "{:04}-{:02}",
                p["retirement"]["year"].as_i64().unwrap(),
                p["retirement"]["month"].as_i64().unwrap()
            )
        })
        .min()
        .unwrap();
    let expected = periods.iter().find(|p| p["start"].as_str().unwrap() >= first_retirement.as_str()).unwrap();
    assert_eq!(diagnostics["retirement"]["tax_year"], expected["tax_year"], "first retirement {first_retirement}");
}

// The accounts' bands and the sample of whole paths of `monte_carlo` (#662).

fn mc(session: &Session, extra: Value) -> Value {
    let mut a = json!({"paths": 150, "seed": 3});
    a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    call(session, "monte_carlo", args(a)).unwrap()
}

#[test]
fn every_band_has_ordered_accounts_percentiles_and_the_deflator_that_turns_real_into_nominal() {
    let session = session();
    let (real, nominal) = (mc(&session, json!({"real": true})), mc(&session, json!({"real": false})));
    let (real, nominal) = (real["result"]["bands"].as_array().unwrap(), nominal["result"]["bands"].as_array().unwrap());
    assert_eq!(real.len(), nominal.len());
    for (r, n) in real.iter().zip(nominal) {
        let p: Vec<f64> =
            ["p2", "p10", "p25", "p50", "p75", "p90", "p98"].iter().map(|k| num(&r["accounts"][*k])).collect();
        assert!(p.windows(2).all(|w| w[0] <= w[1]), "{r}");
        assert!(r["at_zero"].is_u64() && r["at_zero"] == n["at_zero"], "{r}");
        let deflator = num(&r["deflator_end"]);
        assert!(deflator > 0.0 && deflator == num(&n["deflator_end"]), "the same in either basis: {r}");
        let (real_mid, nominal_mid) = (num(&r["accounts"]["p50"]), num(&n["accounts"]["p50"]));
        assert!((real_mid * deflator - nominal_mid).abs() <= 1.0 + deflator * 0.5, "{r} {n}");
    }
    assert!(real.iter().any(|b| num(&b["deflator_end"]) > 1.0), "prices rise over the plan");
}

#[test]
fn the_sample_is_only_given_when_asked_for_and_leaves_the_rest_of_the_result_as_it_was() {
    let session = session();
    let without = mc(&session, json!({}));
    assert!(without["result"].get("sample").is_none());
    assert_eq!(without, mc(&session, json!({"sample": false})));
    let mut with = mc(&session, json!({"sample": true}));
    assert!(with["result"]["sample"].is_object());
    with["result"].as_object_mut().unwrap().remove("sample");
    assert_eq!(with, without);
}

#[test]
fn the_sample_lines_up_with_the_bands_and_names_the_year_a_path_first_ran_short() {
    let session = session();
    let out = mc(&session, json!({"sample": true, "real": false, "paths": 300}));
    let bands = out["result"]["bands"].as_array().unwrap();
    let sample = &out["result"]["sample"];
    let paths = sample["paths"].as_array().unwrap();
    assert!(!paths.is_empty() && paths.len() <= 200);
    assert_eq!(paths.len() as u64, sample["even"].as_u64().unwrap() + sample["ran_short"].as_u64().unwrap());
    assert!(sample["rule"].as_str().is_some_and(|r| !r.is_empty()));
    let ranks: Vec<u64> = paths.iter().map(|p| p["rank"].as_u64().unwrap()).collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]));
    assert_eq!((ranks.first(), ranks.last()), (Some(&1), Some(&300)));
    assert!(paths.iter().any(|p| !p["ran_short"].is_null()), "a path ran short, so that branch is read");
    for path in paths {
        let (accounts, withdrawn) =
            (path["accounts"].as_array().unwrap(), path["withdrawn_so_far"].as_array().unwrap());
        assert_eq!((accounts.len(), withdrawn.len()), (bands.len(), bands.len()));
        let w: Vec<f64> = withdrawn.iter().map(num).collect();
        assert!(w.windows(2).all(|p| p[0] <= p[1]), "a running sum never falls: {path}");
        // Nominal, a path's balance sits within the bands' outer pair only by rank, but never below zero.
        assert!(accounts.iter().all(|a| num(a) >= 0.0));
        if !path["ran_short"].is_null() {
            let year = &path["ran_short"]["tax_year"];
            let at = bands.iter().position(|b| &b["tax_year"] == year).expect("a tax year of the bands");
            assert!(num(&accounts[at]) <= 0.0, "empty by the year it ran short: {path}");
            assert!(path["ran_short"]["label"].is_string());
        }
    }
}

#[test]
fn a_real_sample_is_the_nominal_one_over_each_years_prices() {
    let session = session();
    let nominal = mc(&session, json!({"sample": true, "real": false}));
    let real = mc(&session, json!({"sample": true, "real": true}));
    let bands = nominal["result"]["bands"].as_array().unwrap();
    let (n, r) = (
        nominal["result"]["sample"]["paths"].as_array().unwrap(),
        real["result"]["sample"]["paths"].as_array().unwrap(),
    );
    assert_eq!(n.len(), r.len());
    for (n, r) in n.iter().zip(r) {
        for (i, band) in bands.iter().enumerate() {
            let deflator = num(&band["deflator_end"]);
            assert!((num(&r["accounts"][i]) * deflator - num(&n["accounts"][i])).abs() <= 1.0 + deflator * 0.5);
        }
        // Each year's real increment, at that year's start prices (the year before's end prices; 1 at the start),
        // is its nominal increment, within rounding.
        for i in 0..bands.len() {
            let start = if i == 0 { 1.0 } else { num(&bands[i - 1]["deflator_end"]) };
            let step = |p: &Value| {
                num(&p["withdrawn_so_far"][i]) - if i == 0 { 0.0 } else { num(&p["withdrawn_so_far"][i - 1]) }
            };
            assert!((step(r) * start - step(n)).abs() <= 1.0 + start * 0.5, "year {i}: {r} {n}");
        }
        let last = bands.len() - 1;
        assert!(
            num(&r["withdrawn_so_far"][last]) <= num(&n["withdrawn_so_far"][last]) + 1e-9,
            "today's money is never more"
        );
    }
}
