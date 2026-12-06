//! Assumptions that are not entered, and where each came from (docs/07 §11.8, #401).

use std::collections::BTreeSet;

use retirecraft_core::model::assumptions::{
    Assumption, AssumptionSource, AssumptionSources, Assumptions, Correlation, DeterministicRate, NotEntered, RunKind,
    StrategyRates, Tier,
};

fn entered() -> Assumptions {
    let rates = StrategyRates {
        very_aggressive: 0.08,
        aggressive: 0.07,
        moderate: 0.05,
        conservative: 0.04,
        very_conservative: 0.03,
    };
    let spread = StrategyRates {
        very_aggressive: 0.2,
        aggressive: 0.15,
        moderate: 0.1,
        conservative: 0.06,
        very_conservative: 0.03,
    };
    let mut a = Assumptions::entered(0.02, rates, spread, Correlation::Uniform(0.5));
    a.deterministic_rate = DeterministicRate::Arithmetic;
    a
}

fn cited(source: &str) -> AssumptionSource {
    AssumptionSource::Cited { pack: "pack".into(), source: source.into(), figures_year: 2026 }
}

/// The assumption each run kind refuses for, `None` where it runs.
fn refusals(a: &Assumptions, tiers: &BTreeSet<Tier>) -> [Option<Assumption>; 3] {
    [RunKind::Projection, RunKind::MonteCarlo, RunKind::Backtest].map(|run| match a.resolve(tiers, run) {
        Ok(_) => None,
        Err(NotEntered { assumption, run: refused }) => {
            assert_eq!(refused, run, "a refusal names the run refused");
            Some(assumption)
        }
    })
}

#[test]
fn each_run_kind_refuses_exactly_for_the_assumptions_it_needs() {
    use Assumption::*;
    let tiers: BTreeSet<Tier> = [Tier::Moderate].into();
    type Edit = fn(&mut Assumptions);
    // Each case takes one assumption away; the runs are the single projection, Monte Carlo and the back-test, whose
    // tiers are those its spending rule's reference path uses (here, as with a rule).
    let cases: [(&str, Edit, [Option<Assumption>; 3]); 9] = [
        ("inflation", |a| a.inflation = None, [Some(Inflation), Some(Inflation), None]),
        ("a used tier's return", |a| a.returns.moderate = None, [Some(Return(Tier::Moderate)); 3]),
        ("an unused tier's return", |a| a.returns.aggressive = None, [None; 3]),
        ("a used tier's volatility", |a| a.volatility.moderate = None, [None, Some(Volatility(Tier::Moderate)), None]),
        ("an unused tier's volatility", |a| a.volatility.aggressive = None, [None; 3]),
        ("the correlation", |a| a.correlation = None, [None, Some(Correlation), None]),
        (
            "a used tier's volatility, at the median rate the single path works out from it",
            |a| {
                a.volatility.moderate = None;
                a.deterministic_rate = DeterministicRate::Median;
            },
            [Some(Volatility(Tier::Moderate)); 3],
        ),
        ("nothing", |_| {}, [None; 3]),
        (
            "everything an unused tier has",
            |a| {
                a.returns.very_conservative = None;
                a.volatility.very_conservative = None;
            },
            [None; 3],
        ),
    ];
    for (what, edit, expected) in cases {
        let mut a = entered();
        edit(&mut a);
        assert_eq!(refusals(&a, &tiers), expected, "with {what} not entered");
    }
}

#[test]
fn a_refusal_names_inflation_before_a_return_and_a_return_before_a_spread() {
    let mut a = entered();
    a.inflation = None;
    a.returns.moderate = None;
    a.volatility.moderate = None;
    let tiers: BTreeSet<Tier> = [Tier::Moderate].into();
    assert_eq!(refusals(&a, &tiers)[1], Some(Assumption::Inflation));
    a.inflation = Some(0.02);
    assert_eq!(refusals(&a, &tiers)[1], Some(Assumption::Return(Tier::Moderate)));
}

#[test]
fn a_resolved_run_uses_the_values_entered() {
    let a = entered();
    let tiers: BTreeSet<Tier> = Tier::ALL.into();
    let resolved = a.resolve(&tiers, RunKind::MonteCarlo).expect("every assumption is entered");
    assert_eq!(Some(resolved.inflation), a.inflation);
    assert_eq!(Some(resolved.returns), a.returns.complete());
    assert_eq!(Some(resolved.volatility), a.volatility.complete());
    assert_eq!(Some(resolved.correlation), a.correlation);
}

#[test]
fn an_edit_marks_a_changed_value_entered_and_keeps_the_source_of_one_unchanged() {
    let mut before = entered();
    before.sources.inflation = cited("S1");
    before.sources.returns.moderate = cited("S2");
    before.sources.volatility.moderate = cited("S3");
    let mut after = before.clone();
    after.returns.moderate = after.returns.moderate.map(|r| r + 0.01);
    after.volatility.moderate = None;
    // What the caller says the sources are is not used: they are worked out from the values.
    after.sources = AssumptionSources::entered();
    after.sources.returns.moderate = cited("S9");
    after.restamp_from(&before);
    assert_eq!(after.sources.inflation, cited("S1"), "an unchanged value keeps its citation");
    assert_eq!(after.sources.returns.moderate, AssumptionSource::Entered, "a changed value is the user's own");
    assert_eq!(after.sources.volatility.moderate, AssumptionSource::NotEntered, "a value taken away is not entered");
    assert_eq!(after.sources.returns.aggressive, before.sources.returns.aggressive);
}

#[test]
fn assumptions_read_without_sources_take_them_from_the_values() {
    let mut a = entered();
    a.correlation = None;
    a.returns.aggressive = None;
    let mut json = serde_json::to_value(&a).expect("assumptions write as JSON");
    json.as_object_mut().expect("an object").remove("sources");
    let read: Assumptions = serde_json::from_value(json).expect("assumptions without sources read");
    for assumption in Assumption::all() {
        let expected = if a.is_entered(assumption) { AssumptionSource::Entered } else { AssumptionSource::NotEntered };
        assert_eq!(*read.source(assumption), expected, "{}", assumption.path());
    }
}

#[test]
fn a_key_left_out_at_any_level_reads_as_not_entered_as_null_does() {
    let mut json = serde_json::to_value(entered()).expect("assumptions write as JSON");
    let map = json.as_object_mut().expect("an object");
    map.remove("sources");
    map.remove("inflation");
    map.remove("correlation");
    map["returns"].as_object_mut().expect("returns by tier").remove("aggressive");
    map["volatility"].as_object_mut().expect("volatility by tier").remove("moderate");
    let left_out: Assumptions = serde_json::from_value(json).expect("assumptions with keys left out read");

    let mut nulls = entered();
    nulls.inflation = None;
    nulls.correlation = None;
    nulls.returns.aggressive = None;
    nulls.volatility.moderate = None;
    nulls.sources = nulls.sources_from_values();
    assert_eq!(left_out, nulls);
    for assumption in [
        Assumption::Inflation,
        Assumption::Correlation,
        Assumption::Return(Tier::Aggressive),
        Assumption::Volatility(Tier::Moderate),
    ] {
        assert_eq!(*left_out.source(assumption), AssumptionSource::NotEntered, "{}", assumption.path());
    }
}
