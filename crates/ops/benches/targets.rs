//! Times the operations behind the performance targets of docs/07 §14.7 (#35): `project`, `monte_carlo` and
//! `sustainable_spending`, and the operation half of `what_if`. The screen half is in `retirecraft-ui`'s `what_if`
//! bench. Run it through `cargo xtask bench`, which builds in release and prints one table.
//!
//! The household is `fixtures/households/bench-60.yaml`: one person, 60 periods, the flat test pack. Seeds are fixed
//! (R6), so every repetition does the same work. Only the time varies.

#[path = "harness/mod.rs"]
mod harness;

use std::error::Error;
use std::path::Path;

use harness::Measure;
use retirecraft_core::model::assumptions::RunKind;
use retirecraft_core::model::household::{Household, compose};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::monte_carlo::{DEFAULT_PATHS, monte_carlo};
use retirecraft_core::returns::{FixedReturns, StochasticReturns, deterministic_rates};
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::spending::{SustainableConfig, sustainable_spending};
use retirecraft_ops::packs::{figures, pack};
use retirecraft_ops::{Session, call_with};
use serde_json::{Value, json};

const TEXT: &str = include_str!("../../../fixtures/households/bench-60.yaml");
const SEED: u64 = 0;

fn household() -> Result<Household, Box<dyn Error>> {
    Ok(retirecraft_store::format::decode(TEXT, Path::new("bench-60.yaml"))?.household)
}

fn main() -> Result<(), Box<dyn Error>> {
    let household = household()?;
    let scenario = household.scenarios.first().ok_or("the bench household has no scenario")?.clone();
    let jurisdiction = pack(&household.jurisdiction.pack).ok_or("the flat pack is not built in")?;
    let (figures, _) =
        figures(jurisdiction, &[]).map_err(|issues| format!("the built-in figures do not build: {issues:?}"))?;
    let plan =
        compose(&household, &scenario).map_err(|issues| format!("the household does not compose: {issues:?}"))?;
    let assumptions = plan
        .resolve_assumptions(RunKind::MonteCarlo)
        .map_err(|refused| format!("an assumption is not entered: {refused:?}"))?;
    let prices = PriceLevel::Constant(assumptions.inflation);
    let stochastic = StochasticReturns::new(
        &assumptions.returns,
        &assumptions.volatility,
        assumptions.shape,
        &assumptions.correlation,
        SEED,
    )
    .map_err(|issue| format!("returns: {issue:?}"))?;
    let fixed = FixedReturns::new(deterministic_rates(
        &assumptions.returns,
        &assumptions.volatility,
        assumptions.deterministic_rate,
    ));

    let session = Session::without_store();
    session.hold(household.clone())?;
    let base = json!({"household": household.id, "scenario": scenario.id});
    let with = |extra: Value| -> Value {
        let mut args = base.clone();
        if let (Value::Object(args), Value::Object(extra)) = (&mut args, extra) {
            args.extend(extra);
        }
        args
    };
    // A different draft each run, as a slider gives: the flat pack's one decision is its tax rate.
    let draft = |i: u32| json!({"rate": 0.15 + f64::from(i % 20) / 100.0});

    // The 60 periods really are 60: the target names that size.
    let probe = call_with(&session, "project", with(json!({"method": "deterministic"})), None)?;
    let periods = probe.get("periods").and_then(Value::as_array).map_or(0, Vec::len);
    if periods != 60 {
        return Err(format!("the bench household projects {periods} periods, not 60").into());
    }

    // 1. `project`, one scenario of 60 periods: the deterministic path, through the registry as JSON.
    Measure { name: "project", target_ms: Some(10.0), warmup: 50, reps: 300 }
        .run(|_| call_with(&session, "project", with(json!({"method": "deterministic"})), None))?;
    // The same without the registry, the JSON and the rounding: the engine's own cost.
    Measure { name: "project_core", target_ms: None, warmup: 50, reps: 300 }.run(|_| {
        let run = prepare_run(&plan, jurisdiction, &figures, &prices).map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>(simulate(&run, &fixed, 0))
    })?;
    // 2. `monte_carlo`, 1,000 paths, on a run prepared once, as the operation does it.
    let run = prepare_run(&plan, jurisdiction, &figures, &prices).map_err(|e| format!("{e:?}"))?;
    Measure { name: "monte_carlo", target_ms: Some(2000.0), warmup: 3, reps: 30 }
        .run(|_| monte_carlo(&run, &stochastic, DEFAULT_PATHS, None))?;
    // 3. `sustainable_spending`, default settings: the chosen target, the band and 1,000 paths a run.
    Measure { name: "sustainable_spending", target_ms: Some(30_000.0), warmup: 1, reps: 7 }.run(|_| {
        sustainable_spending(&plan, jurisdiction, &figures, &prices, &stochastic, &SustainableConfig::default(), None)
    })?;
    // 4. The operation half of `what_if`: one edit of the scenario's pack decisions, as a slider gives, applied to a
    // copy and projected on the deterministic path, rounded and written as JSON. The fan's Monte Carlo runs apart.
    Measure { name: "what_if_ops", target_ms: None, warmup: 3, reps: 30 }.run(|i| {
        let edit = json!({"op": "set_scenario_pack", "args": {"scenario": scenario.id, "pack": draft(i)}});
        call_with(&session, "what_if", with(json!({"edits": [edit], "method": "deterministic"})), None)
    })?;
    Ok(())
}
