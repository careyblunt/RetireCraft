//! `describe_pack` and the packs' cited defaults through the registry (docs/07 §9.2, §11.8, #401). The expected
//! defaults are the figures of docs/rules/uk.md §21.3 and the sample ages of §22.7, from the cited publications (R21).

use retirecraft_core::model::assumptions::AssumptionSource;
use retirecraft_ops::{OpError, Session, call, sample};
use serde_json::{Value, json};

/// The figures year the UK defaults belong to (uk.md §21.6, §22.7).
const UK_YEAR: i32 = 2026;

fn describe(pack: &str, birth_years: &[i32]) -> Value {
    call(&Session::without_store(), "describe_pack", json!({"pack": pack, "birth_years": birth_years})).unwrap()
}

fn cited(id: &str, value: f64) -> Value {
    json!({"value": value, "source": {"id": id, "figures_year": UK_YEAR}})
}

/// `entry` without its source's title, which is the pack's wording, not a figure.
fn untitled(entry: &Value) -> Value {
    let mut out = entry.clone();
    if let Some(source) = out["source"].as_object_mut() {
        source.remove("title");
    }
    out
}

#[test]
fn describe_pack_uk_gives_the_cited_defaults_for_every_tier() {
    let d = describe("uk", &[]);
    assert_eq!(d["currency"], "GBP");
    assert!(d["regions"].as_array().is_some_and(|r| !r.is_empty()), "the UK pack has regions");
    let defaults = &d["defaults"];
    // uk.md §21.3: inflation 2.0% [S150]; the moderate tier's return 5% [S143].
    assert_eq!(untitled(&defaults["inflation"]), cited("S150", 0.02));
    assert_eq!(untitled(&defaults["returns"]["moderate"]), cited("S143", 0.05));
    assert!(defaults["inflation"]["source"]["title"].as_str().is_some_and(|t| !t.is_empty()));
    // uk.md §24.6, as the lead ruled (#614): every tier has a return [S146], a volatility [S171], and one correlation.
    let tiers = ["very_conservative", "conservative", "moderate", "aggressive", "very_aggressive"];
    let sources = ["S146", "S146", "S143", "S146", "S146"];
    for ((tier, expected), id) in tiers.iter().zip([0.028, 0.039, 0.05, 0.058, 0.065]).zip(sources) {
        assert_eq!(untitled(&defaults["returns"][tier]), cited(id, expected), "{tier}");
    }
    for (tier, expected) in tiers.iter().zip([0.104, 0.113, 0.14, 0.165, 0.193]) {
        assert_eq!(untitled(&defaults["volatility"][tier]), cited("S171", expected), "{tier}");
    }
    assert_eq!(untitled(&defaults["correlation"]), cited("S171", 0.82));
    // Each figure says what it is, and where it is the app's own working, and the JST data's attribution.
    let title = |v: &Value| v["source"]["title"].as_str().unwrap_or_default().to_owned();
    assert!(title(&defaults["returns"]["conservative"]).contains("app's own working"));
    assert!(title(&defaults["volatility"]["moderate"]).contains("JST"));
    assert!(title(&defaults["correlation"]).contains("CC BY-NC-SA 4.0"));
    // A cited return grows the deterministic line at the rate as entered (§21.6 decision 4).
    assert_eq!(defaults["deterministic_rate"], "Arithmetic");
}

/// The names of the fields of `set` in `described` that are, or are not, advanced.
fn named(described: &Value, set: &str, advanced: bool) -> Vec<String> {
    let fields = described[set]["fields"].as_array().cloned().unwrap_or_default();
    fields.iter().filter(|f| f["advanced"] == advanced).filter_map(|f| f["name"].as_str().map(str::to_owned)).collect()
}

#[test]
fn describe_pack_uk_marks_the_four_person_allowance_facts_advanced_and_nothing_required() {
    let d = describe("uk", &[]);
    let fields = |set: &str| d[set]["fields"].as_array().cloned().unwrap_or_default();
    let advanced = |set: &str| named(&d, set, true);
    // The lead's four (#428): kept out of Create, folded away on Income's person editor.
    assert_eq!(
        advanced("person_fields"),
        [
            "lump_sum_allowance_used",
            "lump_sum_and_death_benefit_allowance_used",
            "lifetime_allowance_used_before_2024",
            "mpaa_triggered"
        ]
    );
    // #429's table, as the lead accepted it (#432): the freeze's end is advanced (row 17); Marriage Allowance is asked
    // later, unfolded, so it is not (row 18).
    assert_eq!(advanced("scenario_fields"), ["after_freeze"]);
    assert_eq!(named(&d, "scenario_fields", false), ["marriage_allowance_from"]);
    // Every field says whether it is advanced, so a caller never has to guess.
    for set in ["person_fields", "scenario_fields"] {
        assert!(fields(set).iter().all(|f| f["advanced"].is_boolean()), "{set}");
    }
}

#[test]
fn describe_pack_us_marks_the_technical_person_and_plan_facts_advanced_and_leaves_two_for_later() {
    // #429's table, as the lead accepted it (#432): rows 6 to 10 and 20 are advanced; government pension (row 10) and
    // Marketplace coverage (row 11) are asked later, unfolded, so they stay basic; filing status is required and basic.
    let d = describe("us", &[]);
    assert_eq!(
        named(&d, "person_fields", true),
        [
            "prior_year_wages_over_roth_threshold",
            "active_participant",
            "capital_loss_carryforward",
            "year_to_date",
            "nc_bailey_vested",
        ]
    );
    assert_eq!(named(&d, "person_fields", false), ["government_pension", "buys_marketplace_coverage"]);
    assert_eq!(named(&d, "scenario_fields", true), ["state_income_tax_rate"]);
    assert_eq!(named(&d, "scenario_fields", false), ["filing_status"]);
}

#[test]
fn the_life_expectancy_default_matches_the_rules_table_and_stops_at_its_ages() {
    // uk.md §22.7: 86 at 55, 86 at 60, 87 at 65, 87 at 70 and 88 at 75, for the 2026 figures year.
    let table = [(55, 86), (60, 86), (65, 87), (70, 87), (75, 88)];
    // Outside 18 to 100 there is no default (§22.7).
    let outside = [17, 101];
    let births: Vec<i32> = table.iter().map(|(age, _)| UK_YEAR - age).chain(outside.map(|age| UK_YEAR - age)).collect();
    let d = describe("uk", &births);
    let rows = d["life_expectancy"].as_array().unwrap();
    assert_eq!(rows.len(), births.len());
    for ((age, expected), row) in table.iter().zip(rows) {
        assert_eq!(row["birth_year"], UK_YEAR - age);
        assert_eq!(row["default"]["age"], *expected, "aged {age} in {UK_YEAR}");
        assert_eq!(row["default"]["source"]["id"], "S154");
        assert_eq!(row["default"]["source"]["figures_year"], UK_YEAR);
    }
    for (age, row) in outside.iter().zip(&rows[table.len()..]) {
        assert!(row["default"].is_null(), "aged {age} in {UK_YEAR}: {row}");
    }
}

#[test]
fn describe_pack_us_lists_the_cited_defaults_for_every_tier() {
    let d = describe("us", &[]);
    let defaults = &d["defaults"];
    let us = |id: &str, value: f64| json!({"value": value, "source": {"id": id, "figures_year": UK_YEAR}});
    // us.md §20.5, as the lead ruled (#593): inflation 2.4% and the most cautious tier 4.7% [S145], survivor 0.71 [S149].
    assert_eq!(untitled(&defaults["inflation"]), us("S145", 0.024));
    assert_eq!(untitled(&defaults["returns"]["very_conservative"]), us("S145", 0.047));
    assert_eq!(untitled(&defaults["survivor_expense_factor"]), us("S149", 0.71));
    // us.md §22.6, as the lead ruled (#614): the other tiers' returns, every volatility and the correlation [S151].
    let tiers = ["very_conservative", "conservative", "moderate", "aggressive", "very_aggressive"];
    let sources = ["S145", "S151", "S151", "S151", "S151"];
    for ((tier, expected), id) in tiers.iter().zip([0.047, 0.06, 0.074, 0.083, 0.092]).zip(sources) {
        assert_eq!(untitled(&defaults["returns"][tier]), us(id, expected), "{tier}");
    }
    for (tier, expected) in tiers.iter().zip([0.078, 0.079, 0.113, 0.144, 0.178]) {
        assert_eq!(untitled(&defaults["volatility"][tier]), us("S151", expected), "{tier}");
    }
    assert_eq!(untitled(&defaults["correlation"]), us("S151", 0.66));
    // A cited return grows the deterministic line at the rate as entered, as in the UK.
    assert_eq!(defaults["deterministic_rate"], "Arithmetic");
}

#[test]
fn the_us_life_expectancy_default_matches_the_rules_table_and_says_it_is_a_period_figure() {
    // us.md §21.3, Table 1: 81 at 36, 83 at 55, 84 at 60 and 64, 85 at 65, 86 at 70 and 88 at 75, for 2026.
    let table = [(36, 81), (55, 83), (60, 84), (64, 84), (65, 85), (70, 86), (75, 88)];
    let outside = [17, 101];
    let births: Vec<i32> = table.iter().map(|(age, _)| UK_YEAR - age).chain(outside.map(|age| UK_YEAR - age)).collect();
    let d = describe("us", &births);
    let rows = d["life_expectancy"].as_array().unwrap();
    assert_eq!(rows.len(), births.len());
    for ((age, expected), row) in table.iter().zip(rows) {
        assert_eq!(row["default"]["age"], *expected, "aged {age}");
        assert_eq!(row["default"]["source"]["id"], "S147");
        assert!(row["default"]["source"]["title"].as_str().is_some_and(|t| t.contains("period")), "{row}");
    }
    for (age, row) in outside.iter().zip(&rows[table.len()..]) {
        assert!(row["default"].is_null(), "aged {age}: {row}");
    }
}

#[test]
fn the_test_pack_gives_no_defaults() {
    let d = describe("flat", &[UK_YEAR - 65]);
    assert_eq!(d["defaults"], json!({"returns": {}, "volatility": {}}));
    assert!(d["life_expectancy"][0]["default"].is_null());
    assert!(d["currency"].as_str().is_some_and(|c| c.len() == 3));
}

#[test]
fn an_unknown_pack_is_refused() {
    let error = call(&Session::without_store(), "describe_pack", json!({"pack": "nowhere"})).unwrap_err();
    assert_eq!(error.code(), "unknown_pack");
}

/// The England sample, held, and its first scenario as JSON.
fn uk_session() -> (Session, Value) {
    let h = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let scenario = serde_json::to_value(&h.scenarios[0]).unwrap();
    let session = Session::without_store();
    session.hold(h).unwrap();
    (session, scenario)
}

fn scenario_count(session: &Session) -> usize {
    let got = call(session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
    got["household"]["scenarios"].as_array().unwrap().len()
}

/// `scenario` as a new scenario `id` whose inflation is `inflation` with the source `source`.
fn create(session: &Session, scenario: &Value, id: &str, inflation: f64, source: Value) -> Result<Value, OpError> {
    let mut s = scenario.clone();
    s["id"] = json!(id);
    s["assumptions"]["inflation"] = json!(inflation);
    s["assumptions"]["sources"]["inflation"] = source;
    call(session, "create_scenario", json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": s}))
}

fn cite(pack: &str, source: &str, year: i32) -> Value {
    json!({"Cited": {"pack": pack, "source": source, "figures_year": year}})
}

#[test]
fn a_cited_source_is_accepted_only_as_the_pack_s_own_default() {
    let (session, scenario) = uk_session();
    let before = scenario_count(&session);
    let forged = [
        ("another value", 0.03, cite("uk", "S150", UK_YEAR)),
        ("another source", 0.02, cite("uk", "S143", UK_YEAR)),
        ("another figures year", 0.02, cite("uk", "S150", UK_YEAR - 1)),
        ("another pack", 0.02, cite("us", "S150", UK_YEAR)),
    ];
    for (what, value, source) in forged {
        let error = create(&session, &scenario, "forged", value, source).unwrap_err();
        assert_eq!(error.code(), "invalid_plan", "{what}");
        assert!(
            error
                .issues()
                .iter()
                .any(|i| i.code == "assumption_source_mismatch" && i.path.ends_with("sources.inflation")),
            "{what}: {:?}",
            error.issues()
        );
        assert_eq!(scenario_count(&session), before, "{what}: nothing is written");
    }
    create(&session, &scenario, "cited", 0.02, cite("uk", "S150", UK_YEAR)).unwrap();
    // A value a form works out from typed text may differ from the default in its last bits.
    create(&session, &scenario, "typed", 2.0 * 0.01 + 1e-15, cite("uk", "S150", UK_YEAR)).unwrap();
    assert_eq!(scenario_count(&session), before + 2);
}

#[test]
fn an_unchanged_value_at_the_default_keeps_its_own_source() {
    let mut h = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let a = &mut h.scenarios[0].assumptions;
    a.inflation = Some(0.02);
    a.sources.inflation = AssumptionSource::Entered;
    let scenario = h.scenarios[0].id.clone();
    let session = Session::without_store();
    session.hold(h).unwrap();
    let read = || {
        let got = call(&session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
        got["household"]["scenarios"][0]["assumptions"].clone()
    };
    let mut a = read();
    a["returns"]["moderate"] = json!(0.06);
    call(
        &session,
        "set_assumptions",
        json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "assumptions": a}),
    )
    .unwrap();
    // Only the return changed, so inflation is still the user's own figure, though it equals the default.
    assert_eq!(read()["sources"]["inflation"], json!("Entered"));
}

#[test]
fn typing_the_default_back_restores_its_citation() {
    let (session, _) = uk_session();
    let read = || {
        let got = call(&session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
        got["household"]["scenarios"][0]["assumptions"].clone()
    };
    let set = |assumptions: &Value| {
        let id = read_id(&session);
        call(
            &session,
            "set_assumptions",
            json!({"household": sample::UK_ENGLAND_COUPLE, "scenario": id, "assumptions": assumptions}),
        )
        .unwrap();
    };
    let mut a = read();
    // The sample's own figures are not the defaults, so they are the user's.
    assert_eq!(a["sources"]["inflation"], json!("Entered"));
    a["inflation"] = json!(0.02);
    a["returns"]["moderate"] = json!(0.05);
    a["volatility"]["moderate"] = json!(0.05);
    set(&a);
    let after = read();
    let source = |v: &Value| serde_json::from_value::<AssumptionSource>(v.clone()).unwrap();
    let cited_as = |id: &str| AssumptionSource::Cited { pack: "uk".into(), source: id.into(), figures_year: UK_YEAR };
    assert_eq!(source(&after["sources"]["inflation"]), cited_as("S150"));
    assert_eq!(source(&after["sources"]["returns"]["moderate"]), cited_as("S143"));
    // 5% is the default for the moderate return, not for its volatility, whose default is 14.0%.
    assert_eq!(source(&after["sources"]["volatility"]["moderate"]), AssumptionSource::Entered);

    let mut away = after.clone();
    away["inflation"] = json!(0.03);
    set(&away);
    assert_eq!(source(&read()["sources"]["inflation"]), AssumptionSource::Entered);
    set(&after);
    assert_eq!(source(&read()["sources"]["inflation"]), cited_as("S150"), "and back again");
}

fn read_id(session: &Session) -> String {
    let got = call(session, "get_household", json!({"household": sample::UK_ENGLAND_COUPLE})).unwrap();
    got["household"]["scenarios"][0]["id"].as_str().unwrap().to_owned()
}
