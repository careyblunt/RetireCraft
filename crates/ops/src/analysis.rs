//! The projection group beyond `project` (docs/07 §9.2 "Projection"): `explain_year`, `explain_purchases`,
//! `monte_carlo`, `backtest`, `compare` and `sustainable_spending`. Each prepares the run as `project` does, from a snapshot of the household
//! taken once and released, so no session lock is held while a run goes on and an edit does not wait for it (§9.1).
//! Each long one stops when its [`RunControl`] is cancelled and then returns `cancelled`, never a part of a result
//! (rule 15).
//!
//! Amounts are rounded once, at the end, to the currency's minor unit (P8). With `real` they are in plan-start money,
//! as in `project`: a balance at a period's end is divided by the price level at that end, and a flow by the level at
//! the period's start. None of them ranks, recommends or names a best scenario or level (R17, §15.1).

use retirecraft_core::historical::{self, BacktestResult, CohortStatus, HistoricalYear, History};
use retirecraft_core::model::assumptions::{Resolved, RunKind, StrategyRates};
use retirecraft_core::model::household::Household;
use retirecraft_core::model::plan::Plan;
use retirecraft_core::monte_carlo::{
    MonteCarloDiagnostics, MonteCarloResult, RunError, SAMPLE_HALF, Spread, monte_carlo as run_monte_carlo,
};
use retirecraft_core::returns::{FixedReturns, StochasticReturns, deterministic_rates};
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::sim::{PreparedRun, simulate};
use retirecraft_core::spending::{
    SearchOutcome, SpendingLevel, SpendingScope, SustainableConfig, sustainable_spending as search,
};
use retirecraft_core::{Jurisdiction, Period, Warning};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::project::{
    DEFAULT_PATHS, DEFAULT_SEED, FiguresOut, MAX_PATHS, MAX_SEED, Method, Named, PartNames, RunControl, disclaimer,
    figures_out, round, run_kind,
};
use crate::queries::{Figs, Need, Prepared, prepare_in};
use crate::session::Session;
use crate::warning::{OpWarning, Words, with_warnings};

/// `explain_year`.
pub const EXPLAIN_YEAR: &str = "explain_year";
/// `explain_purchases`.
pub const EXPLAIN_PURCHASES: &str = "explain_purchases";
/// `monte_carlo`.
pub const MONTE_CARLO: &str = "monte_carlo";
/// `backtest`.
pub const BACKTEST: &str = "backtest";
/// `compare`.
pub const COMPARE: &str = "compare";
/// `sustainable_spending`.
pub const SUSTAINABLE_SPENDING: &str = "sustainable_spending";

/// The sentence every result that gives outcomes carries (§9.4, §15.1).
const NOT_ADVICE: &str = "These are projections of your own assumptions, not advice.";

/// One run, prepared from a snapshot of the household.
struct Ctx<'a> {
    /// The assumptions the run uses, every one it needs entered.
    assumptions: Resolved,
    figs: &'a Figs,
    prepared: Prepared,
    display_real: bool,
    digits: i32,
    household_id: String,
    scenario_name: String,
}

/// A household's snapshot and its figures, taken once. The session's lock is released before anything runs.
struct Snapshot {
    household: Household,
    figs: Figs,
}

impl Snapshot {
    fn take(session: &Session, household: &str) -> Result<Snapshot, OpError> {
        let household = session.household(household)?;
        let figs = Figs::load(session, &household.jurisdiction.pack)?;
        Ok(Snapshot { household, figs })
    }

    /// The run of `scenario`, refused with `assumption_not_entered` unless every assumption a run of `kind` needs is
    /// entered (§11.8).
    fn ctx(&self, scenario: &str, kind: RunKind) -> Result<Ctx<'_>, OpError> {
        let prepared = prepare_in(&self.household, scenario, &self.figs, Need::Run(kind))?;
        let assumptions = prepared.run.plan().resolve_assumptions(kind)?;
        let chosen = self.household.scenarios.iter().find(|s| s.id == scenario);
        Ok(Ctx {
            assumptions,
            figs: &self.figs,
            digits: i32::from(prepared.currency.minor_digits()),
            prepared,
            display_real: chosen.is_some_and(|s| s.display.real),
            household_id: self.household.id.clone(),
            scenario_name: chosen.map(|s| s.name.clone()).unwrap_or_default(),
        })
    }
}

impl Ctx<'_> {
    fn run(&self) -> &PreparedRun {
        &self.prepared.run
    }

    fn pack(&self) -> &'static dyn Jurisdiction {
        self.figs.jurisdiction
    }

    fn label(&self, tax_year: i32) -> String {
        self.pack().tax_year_label(tax_year)
    }

    fn real_default(&self, real: Option<bool>) -> bool {
        // The scenario's own display setting, as `project` does.
        real.unwrap_or(self.display_real)
    }

    /// The deterministic projection: the scenario's rate every year (§7.5).
    fn deterministic(&self) -> Projection {
        let a = &self.assumptions;
        simulate(
            self.run(),
            &FixedReturns::new(deterministic_rates(&a.returns, &a.volatility, a.deterministic_rate)),
            0,
        )
    }

    fn stochastic(&self, seed: u64) -> Result<StochasticReturns, OpError> {
        let a = &self.assumptions;
        StochasticReturns::new(&a.returns, &a.volatility, a.shape, &a.correlation, seed)
            .map_err(|issue| OpError::Invalid(vec![issue]))
    }

    /// The figures behind the result, as `project` gives them (R18).
    fn figures_out(&self) -> FiguresOut {
        Ctx::figures_of(self.figs)
    }

    fn figures_of(figs: &Figs) -> FiguresOut {
        figures_out(figs.jurisdiction, &figs.figures, figs.figures.edited)
    }

    /// What the user's figures changed, and what preparing the run noted (R15).
    fn warnings(&self) -> Vec<OpWarning> {
        self.words().all(self.figs.warnings.iter().chain(self.run().warnings()))
    }

    /// What says this run's warnings: the pack's texts, the plan's names and the tax year of each period.
    fn words(&self) -> Words<'static> {
        Words::of_run(self.pack(), self.run().plan(), self.run().periods())
    }
}

fn run_error(error: RunError) -> OpError {
    match error {
        RunError::Invalid(issues) => OpError::Invalid(issues),
        RunError::Cancelled => OpError::Cancelled,
    }
}

fn check_paths_and_seed(paths: Option<u32>, seed: Option<u64>) -> Result<(), OpError> {
    if let Some(paths) = paths
        && !(1..=MAX_PATHS).contains(&paths)
    {
        return Err(OpError::BadArgs(format!("`paths` must be from 1 to {MAX_PATHS}, not {paths}")));
    }
    if let Some(seed) = seed
        && seed > MAX_SEED
    {
        return Err(OpError::BadArgs(format!("`seed` must be from 0 to {MAX_SEED}, not {seed}")));
    }
    Ok(())
}

/// Where a value that turned out not to be a number was met.
#[derive(Clone, Copy)]
enum At {
    TaxYear(i32),
    StartYear(i32),
    Spending,
}

/// A share the schema bounds, refused here before the core sees it: `0 < x <= 1` for a success rate, `0 <= x <= 1`
/// for a share in stocks.
fn check_share(name: &str, value: f64, zero_ok: bool) -> Result<(), OpError> {
    let in_range = value.is_finite() && value <= 1.0 && (if zero_ok { value >= 0.0 } else { value > 0.0 });
    if in_range {
        return Ok(());
    }
    let low = if zero_ok { "0" } else { "more than 0" };
    Err(OpError::BadArgs(format!("`{name}` must be {low} and at most 1, not {value}")))
}

fn finite(value: f64, at: At) -> Result<f64, OpError> {
    if value.is_finite() {
        return Ok(value);
    }
    Err(match at {
        At::TaxYear(year) => OpError::NotFinite(year),
        At::StartYear(year) => OpError::NotFiniteAt(format!("the back-test from {year}")),
        At::Spending => OpError::NotFiniteAt("the sustainable spending search".to_owned()),
    })
}

fn json_value<T: serde::Serialize>(value: &T) -> Result<Value, OpError> {
    serde_json::to_value(value).map_err(|e| OpError::Internal(format!("the result could not be written as JSON: {e}")))
}

/// Divides by the price level of a period's start (a flow) or end (a balance) when `real`.
struct Money {
    real: bool,
    digits: i32,
}

impl Money {
    fn flow(&self, p: &PeriodSnapshot, v: f64) -> Result<f64, OpError> {
        let v = if self.real { v / p.deflator } else { v };
        Ok(round(finite(v, At::TaxYear(p.tax_year))?, self.digits))
    }

    fn balance(&self, p: &PeriodSnapshot, v: f64) -> Result<f64, OpError> {
        let v = if self.real { v / p.deflator_end } else { v };
        Ok(round(finite(v, At::TaxYear(p.tax_year))?, self.digits))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// explain_year
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExplainArgs {
    household: String,
    scenario: String,
    tax_year: i32,
    #[serde(default)]
    real: Option<bool>,
}

/// `explain_year`: where one tax year's income, spending and tax came from, on the deterministic path (§6.2, §7.3).
/// It is the envelope, [`explain_period`]'s body and the year's warnings.
pub fn explain_year(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let ExplainArgs { household, scenario, tax_year, real } = parse(args)?;
    cancelled_before(control)?;
    let snapshot = Snapshot::take(session, &household)?;
    let ctx = snapshot.ctx(&scenario, RunKind::Projection)?;
    let projection = ctx.deterministic();
    let p = period_of(&projection, tax_year)?;
    cancelled_before(control)?;
    let real = ctx.real_default(real);
    let mut result = explain_period(ctx.pack(), ctx.run().plan(), &projection, p, real, ctx.digits)?;
    // A warning with no period is about the whole run, so it belongs to every year.
    let this_year = projection.warnings.iter().filter(|w| w.period.is_none_or(|i| i == p.period));
    let warnings = ctx.words().all(ctx.figs.warnings.iter().chain(this_year));
    if let Some(map) = result.as_object_mut() {
        map.insert("household".to_owned(), json!(ctx.household_id));
        map.insert("scenario".to_owned(), json!({"id": scenario, "name": ctx.scenario_name}));
        map.insert("currency".to_owned(), json!(ctx.prepared.currency.code()));
        map.insert("real".to_owned(), json!(real));
        map.insert("method".to_owned(), json!(Method::Deterministic));
        map.insert("figures".to_owned(), json_value(&ctx.figures_out())?);
        map.insert("disclaimer".to_owned(), json_value(&disclaimer())?);
    }
    Ok(with_warnings(result, warnings))
}

/// The period of `projection` in `tax_year`, or `bad_arguments` naming the years it has.
pub(crate) fn period_of(projection: &Projection, tax_year: i32) -> Result<&PeriodSnapshot, OpError> {
    projection.periods.iter().find(|p| p.tax_year == tax_year).ok_or_else(|| {
        let years: Vec<i32> = projection.periods.iter().map(|p| p.tax_year).collect();
        OpError::BadArgs(format!(
            "the projection has no tax year {tax_year}; it runs from {} to {}",
            years.first().copied().unwrap_or(tax_year),
            years.last().copied().unwrap_or(tax_year)
        ))
    })
}

/// The body of `explain_year` for period `p` of `projection`: its tax year and everything in it, without the envelope
/// (household, scenario, currency, `real`, method, figures, disclaimer) or the warnings. `what_if`'s `years` part is a
/// list of these (#189).
pub(crate) fn explain_period(
    pack: &dyn Jurisdiction,
    plan: &Plan,
    projection: &Projection,
    p: &PeriodSnapshot,
    real: bool,
    digits: i32,
) -> Result<Value, OpError> {
    let m = Money { real, digits };
    let name_of =
        |id: &str| projection.streams.iter().find(|s| s.id == id).map_or_else(|| id.to_owned(), |s| s.name.clone());

    let by_stream = |map: &std::collections::BTreeMap<String, f64>| -> Result<Vec<Value>, OpError> {
        map.iter()
            .map(|(id, amount)| Ok(json!({"id": id, "name": name_of(id), "amount": m.flow(p, *amount)?})))
            .collect()
    };
    let by_account = |map: &std::collections::BTreeMap<String, f64>| -> Result<Vec<Value>, OpError> {
        map.iter().map(|(id, amount)| Ok(json!({"account": id, "amount": m.flow(p, *amount)?}))).collect()
    };
    // Each part of net worth at the year's end, by id and name, as `project`'s periods hold it (#534).
    let names = PartNames::of(plan);
    let parts = |map: &std::collections::BTreeMap<String, f64>, names: &[Named]| -> Result<Vec<Value>, OpError> {
        map.iter()
            .map(|(id, v)| Ok(json!({"id": id, "name": PartNames::name(names, id), "amount": m.balance(p, *v)?})))
            .collect()
    };
    let lines = p
        .tax_lines
        .iter()
        .map(|l| {
            Ok(json!({"label": l.label_key, "person": l.person, "base": m.flow(p, l.base)?, "amount": m.flow(p, l.amount)?}))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    let margins = p
        .margins
        .iter()
        .map(|(person, margin)| {
            let next = margin.next_threshold.map(|t| m.flow(p, t)).transpose()?;
            Ok(json!({"person": person, "marginal_rate": margin.marginal_rate, "next_threshold": next}))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    // The pack's own figures, such as an allowance remaining, are given as the pack holds them: nominal, whatever `real` is.
    let pack_state = p
        .pack_state
        .iter()
        .map(|s| {
            let value = round(finite(s.value, At::TaxYear(p.tax_year))?, digits);
            Ok(json!({"label": s.label_key, "person": s.person, "account": s.account, "value": value}))
        })
        .collect::<Result<Vec<_>, OpError>>()?;

    Ok(json!({
        "tax_year": {"tax_year": p.tax_year, "label": pack.tax_year_label(p.tax_year)},
        "start": p.start.to_string(),
        "income": {"total": m.flow(p, p.income)?, "by_stream": by_stream(&p.income_by_stream)?},
        "spending": {
            "total": m.flow(p, p.expenses)?,
            "by_stream": by_stream(&p.expenses_by_stream)?,
            "cut_share": p.spending_cut,
            "shortfall": m.flow(p, p.shortfall)?,
        },
        "tax": {
            "total": m.flow(p, p.taxes)?,
            "on_withdrawals": m.flow(p, p.withdrawal_taxes)?,
            "access_penalties": m.flow(p, p.access_penalties)?,
            "lines": lines,
            "margins": margins,
        },
        "withdrawals": {"total": m.flow(p, p.withdrawals.values().sum())?, "by_account": by_account(&p.withdrawals)?},
        "required_withdrawals": m.flow(p, p.required_withdrawals)?,
        "contributions": {"total": m.flow(p, p.contributions)?, "by_account": by_account(&p.contributions_by_account)?},
        "conversion": {"converted": m.flow(p, p.converted)?, "tax": m.flow(p, p.conversion_tax)?},
        "surplus": m.flow(p, p.surplus)?,
        "net_worth": m.balance(p, p.net_worth)?,
        "accounts": parts(&p.balances, &names.accounts)?,
        "properties": parts(&p.property, &names.properties)?,
        "debts": parts(&p.liabilities, &names.debts)?,
        "events_active": p.events_active,
        "pack_state": pack_state,
        "pack_state_real": false,
    }))
}

// ---------------------------------------------------------------------------------------------------------------
// explain_purchases
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PurchasesArgs {
    household: String,
    #[serde(default)]
    scenario: Option<String>,
}

/// `explain_purchases`: what each annuity purchase did on the deterministic path (§7.11, #203), as the projection
/// recorded it. A purchase the pack refused has no row, and its warning is in `warnings`; one whose amount came to
/// nothing has no row and no warning. Amounts are nominal: a purchase is made in the money of its month.
pub fn explain_purchases(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let PurchasesArgs { household, scenario } = parse(args)?;
    cancelled_before(control)?;
    let snapshot = Snapshot::take(session, &household)?;
    let scenario = match scenario {
        Some(id) => id,
        None => snapshot
            .household
            .scenarios
            .first()
            .map(|s| s.id.clone())
            .ok_or_else(|| crate::scenarios::no_scenario(&snapshot.household, ""))?,
    };
    let ctx = snapshot.ctx(&scenario, RunKind::Projection)?;
    let projection = ctx.deterministic();
    cancelled_before(control)?;
    let digits = ctx.digits;
    let purchases = projection
        .annuity_purchases
        .iter()
        .map(|a| {
            let tax_year = projection.periods.get(a.period).map_or(a.month.year, |p| p.tax_year);
            let amount = |v: f64| Ok::<f64, OpError>(round(finite(v, At::TaxYear(tax_year))?, digits));
            Ok(json!({
                "event": a.index,
                "account": a.account,
                "month": a.month.to_string(),
                "tax_year": {"tax_year": tax_year, "label": ctx.label(tax_year)},
                "pot_before": amount(a.pot_before)?,
                "used": amount(a.premium + a.tax_free_cash)?,
                "premium": amount(a.premium)?,
                "tax_free_cash": amount(a.tax_free_cash)?,
                "pot_after": amount(a.pot_after)?,
                "income_per_year": amount(a.annual_income)?,
                "money": "nominal",
            }))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    let warnings = ctx.words().all(ctx.figs.warnings.iter().chain(&projection.warnings));
    let result = json!({
        "household": ctx.household_id,
        "scenario": {"id": scenario, "name": ctx.scenario_name},
        "currency": ctx.prepared.currency.code(),
        "real": false,
        "method": Method::Deterministic,
        "purchases": purchases,
        "figures": ctx.figures_out(),
        "disclaimer": disclaimer(),
    });
    Ok(with_warnings(result, warnings))
}

// ---------------------------------------------------------------------------------------------------------------
// monte_carlo
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MonteCarloArgs {
    household: String,
    scenario: String,
    #[serde(default)]
    real: Option<bool>,
    #[serde(default)]
    paths: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
    /// Whether to give the sample of whole paths (#662); false when left out.
    #[serde(default)]
    sample: bool,
}

fn spread_json(s: &Spread, digits: i32) -> Value {
    json!({"p10": round(s.p10, digits), "p50": round(s.p50, digits), "p90": round(s.p90, digits)})
}

/// The Monte Carlo result as the operation gives it. Net-worth bands follow `real`; the diagnostics' amounts are
/// nominal, each taken at a different period, and the result says so.
fn monte_carlo_json(
    result: &MonteCarloResult,
    ctx: &Ctx,
    seed: u64,
    real: bool,
    with_sample: bool,
) -> Result<Value, OpError> {
    let digits = ctx.digits;
    let bands = result
        .percentiles
        .iter()
        .map(|p| {
            let tax_year = ctx.run().periods().get(p.period).map_or(0, |period| period.tax_year);
            let scale = if real && p.deflator_end > 0.0 { p.deflator_end } else { 1.0 };
            let at = |v: f64| finite(v / scale, At::TaxYear(tax_year)).map(|v| round(v, digits));
            let mut band = json!({
                "tax_year": tax_year, "label": ctx.label(tax_year),
                "p10": at(p.p10)?, "p25": at(p.p25)?, "p50": at(p.p50)?, "p75": at(p.p75)?, "p90": at(p.p90)?,
                "accounts": {
                    "p2": at(p.accounts.p2)?, "p10": at(p.accounts.p10)?, "p25": at(p.accounts.p25)?,
                    "p50": at(p.accounts.p50)?, "p75": at(p.accounts.p75)?, "p90": at(p.accounts.p90)?,
                    "p98": at(p.accounts.p98)?,
                },
                "at_zero": p.at_zero,
                "deflator_end": finite(p.deflator_end, At::TaxYear(tax_year))?,
            });
            // Present only when a spending rule acts, as in the core (§7.9).
            if let (Some(share), Some(map)) = (p.cut_share, band.as_object_mut()) {
                map.insert("cut_share".to_owned(), json!(finite(share, At::TaxYear(tax_year))?));
            }
            Ok(band)
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    let mut out = json!({
        "paths": result.n_paths,
        "seed": seed,
        "success_rate": result.success_rate,
        "succeeded": result.succeeded,
        "cut_share": result.cut_share,
        "periods_cut": result.periods_cut.as_ref().map(|s| json!({"p10": s.p10, "p50": s.p50, "p90": s.p90})),
        "real": real,
        "bands": bands,
        "diagnostics": diagnostics_json(&result.diagnostics, ctx.pack(), ctx.run().periods(), digits),
    });
    if let (true, Some(map)) = (with_sample, out.as_object_mut()) {
        map.insert("sample".to_owned(), sample_json(result, ctx, real)?);
    }
    Ok(out)
}

/// The sample rule, in words, as the result states it (#662).
const SAMPLE_RULE: &str = "Up to 100 paths spread evenly from the lowest end balance to the highest, and up to 100 of the paths that ran short.";

/// The sample of whole paths (#662). `accounts` follows `real` as the bands do (each period's end balance over its
/// `deflator_end`); `withdrawn_so_far` is the running sum of the period's withdrawals, in real terms each over its own
/// period's start `deflator`, rounded once at output, as `unpaid_so_far` is.
fn sample_json(result: &MonteCarloResult, ctx: &Ctx, real: bool) -> Result<Value, OpError> {
    let digits = ctx.digits;
    let periods = ctx.run().periods();
    let year_of = |i: usize| periods.get(i).map_or(0, |p| p.tax_year);
    let even = SAMPLE_HALF.min(result.n_paths as usize).min(result.sample.len());
    let mut paths = Vec::with_capacity(result.sample.len());
    for path in &result.sample {
        let mut so_far = 0.0;
        let mut accounts = Vec::with_capacity(path.accounts.len());
        let mut withdrawn = Vec::with_capacity(path.accounts.len());
        for (i, p) in result.percentiles.iter().enumerate() {
            let at = At::TaxYear(year_of(i));
            let (at_start, at_end) = if real { (p.deflator, p.deflator_end) } else { (1.0, 1.0) };
            let (at_start, at_end) =
                (if at_start > 0.0 { at_start } else { 1.0 }, if at_end > 0.0 { at_end } else { 1.0 });
            accounts.push(round(finite(path.accounts.get(i).copied().unwrap_or(0.0) / at_end, at)?, digits));
            so_far += path.withdrawals.get(i).copied().unwrap_or(0.0) / at_start;
            withdrawn.push(round(finite(so_far, at)?, digits));
        }
        let ran_short = path.first_short.map(|i| json!({"tax_year": year_of(i), "label": ctx.label(year_of(i))}));
        paths.push(json!({
            "rank": path.rank,
            "ran_short": ran_short,
            "accounts": accounts,
            "withdrawn_so_far": withdrawn,
        }));
    }
    Ok(json!({
        "even": even,
        "ran_short": result.sample.len() - even,
        "rule": SAMPLE_RULE,
        "paths": paths,
    }))
}

/// What the failed and the lasting paths had in common (§7.7), as `monte_carlo` gives it in `result.diagnostics` and
/// `what_if` in its `diagnostics` part (#189). Its amounts are nominal, each taken at a different period, and it says so.
pub(crate) fn diagnostics_json(
    d: &MonteCarloDiagnostics,
    pack: &dyn Jurisdiction,
    periods: &[Period],
    digits: i32,
) -> Value {
    let year_of = |p: &Period| json!({"tax_year": p.tax_year, "label": pack.tax_year_label(p.tax_year)});
    let depletion = d
        .depletion_histogram
        .iter()
        .zip(periods)
        .map(|(n, p)| json!({"tax_year": p.tax_year, "label": pack.tax_year_label(p.tax_year), "paths": n}))
        .collect::<Vec<_>>();
    let group = |g: &Option<retirecraft_core::monte_carlo::PathGroupStats>| {
        g.as_ref().map(|g| {
            json!({
                "paths": g.n,
                "end_net_worth": spread_json(&g.end_net_worth, digits),
                "min_net_worth": spread_json(&g.min_net_worth, digits),
                "early_retirement_return": g.early_retirement_return.as_ref().map(|s| json!({"p10": s.p10, "p50": s.p50, "p90": s.p90})),
                "withdrawal_rate_at_retirement": g.withdrawal_rate_at_retirement.as_ref().map(|s| json!({"p10": s.p10, "p50": s.p50, "p90": s.p90})),
            })
        })
    };
    json!({
        "amounts_real": false,
        "early_window_years": d.early_window_years,
        "retirement": d.retirement_period.and_then(|i| periods.get(i)).map(year_of),
        "depletion_by_tax_year": depletion,
        "early_failures": d.early_failures,
        "late_failures": d.late_failures,
        "failed": group(&d.failed),
        "succeeded": group(&d.succeeded),
        "median_withdrawal_rate_at_retirement": d.median_withdrawal_rate_at_retirement,
        "note": "Each year's returns are drawn independently, which under-produces a run of bad years in a row; a back-test replays the years that happened.",
    })
}

/// `monte_carlo`: the share of simulated paths that last to the end of the plan, the net-worth percentiles, the share of
/// paths cut in each tax year by the spending rule, and what the failed paths had in common (§7.5, §7.7, §7.9). The same seed and input give the same result (R6).
pub fn monte_carlo(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let MonteCarloArgs { household, scenario, real, paths, seed, sample } = parse(args)?;
    check_paths_and_seed(paths, seed)?;
    let snapshot = Snapshot::take(session, &household)?;
    let ctx = snapshot.ctx(&scenario, RunKind::MonteCarlo)?;
    let seed = seed.unwrap_or(DEFAULT_SEED);
    let returns = ctx.stochastic(seed)?;
    let result = run_monte_carlo(ctx.run(), &returns, paths.unwrap_or(DEFAULT_PATHS), control)
        .map_err(|_| OpError::Cancelled)?;
    let real = ctx.real_default(real);
    let out = json!({
        "household": ctx.household_id,
        "scenario": {"id": scenario, "name": ctx.scenario_name},
        "currency": ctx.prepared.currency.code(),
        "engine_version": retirecraft_core::ENGINE_VERSION,
        "result": monte_carlo_json(&result, &ctx, seed, real, sample)?,
        "figures": ctx.figures_out(),
        "disclaimer": disclaimer(),
    });
    Ok(with_warnings(out, ctx.warnings()))
}

// ---------------------------------------------------------------------------------------------------------------
// backtest
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryArg {
    /// Where the series came from, shown on the result (§7.5).
    source: String,
    years: Vec<HistoricalYear>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BacktestArgs {
    household: String,
    scenario: String,
    history: HistoryArg,
    stock_share: StrategyRates,
}

fn status_code(status: CohortStatus) -> &'static str {
    match status {
        CohortStatus::Succeeded => "succeeded",
        CohortStatus::Depleted => "depleted",
        CohortStatus::InProgress => "in_progress",
    }
}

fn backtest_json(result: &BacktestResult, ctx: &Ctx) -> Result<Value, OpError> {
    let digits = ctx.digits;
    let periods = ctx.run().periods();
    let cohorts = result
        .cohorts
        .iter()
        .map(|c| {
            let series = c
                .net_worth_real
                .iter()
                .map(|v| finite(*v, At::StartYear(c.start_year)).map(|v| round(v, digits)))
                .collect::<Result<Vec<_>, _>>()?;
            let depleted = c.depleted_period.and_then(|i| periods.get(i as usize)).map(|p| p.tax_year);
            Ok(json!({
                "start_year": c.start_year,
                "status": status_code(c.status),
                "periods_covered": c.periods_covered,
                "depleted_tax_year": depleted,
                "periods_cut": c.periods_cut,
                "end_net_worth": round(finite(c.end_net_worth_real, At::StartYear(c.start_year))?, digits),
                "min_net_worth": round(finite(c.min_net_worth_real, At::StartYear(c.start_year))?, digits),
                "net_worth": series,
            }))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    Ok(json!({
        "source": result.source,
        "first_year": result.data_first_year,
        "last_year": result.data_last_year,
        "periods": result.n_periods,
        "succeeded": result.succeeded,
        "depleted": result.depleted,
        "in_progress": result.in_progress,
        "success_rate": result.success_rate,
        "historical_real_return": json_value(&result.historical_real_return)?,
        "cohorts": cohorts,
    }))
}

/// `backtest`: the plan run from each start year of the user's own history (§7.5). Amounts are in plan-start money,
/// deflated by each start year's own inflation, so the result is always `real: true`. A start year still going when
/// history ends has no outcome yet and is left out of the success rate, and the result counts it as `in_progress`.
pub fn backtest(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let BacktestArgs { household, scenario, history, stock_share } = parse(args)?;
    let tiers = [
        ("very_aggressive", stock_share.very_aggressive),
        ("aggressive", stock_share.aggressive),
        ("moderate", stock_share.moderate),
        ("conservative", stock_share.conservative),
        ("very_conservative", stock_share.very_conservative),
    ];
    for (tier, share) in tiers {
        check_share(&format!("stock_share.{tier}"), share, true)?;
    }
    let history = History::new(history.source, history.years)
        .map_err(|issue| OpError::BadArgs(format!("`history.{}`: {}", issue.path, issue.message)))?;
    let snapshot = Snapshot::take(session, &household)?;
    let ctx = snapshot.ctx(&scenario, RunKind::Backtest)?;
    let result = historical::backtest(ctx.run().plan(), ctx.pack(), &ctx.figs.figures, &history, stock_share, control)
        .map_err(run_error)?;
    let out = json!({
        "household": ctx.household_id,
        "scenario": {"id": scenario, "name": ctx.scenario_name},
        "currency": ctx.prepared.currency.code(),
        "real": true,
        "result": backtest_json(&result, &ctx)?,
        "figures": ctx.figures_out(),
        "disclaimer": disclaimer(),
    });
    let mut warnings = ctx.warnings();
    warnings.extend(ctx.prepared.notes());
    Ok(with_warnings(out, warnings))
}

// ---------------------------------------------------------------------------------------------------------------
// compare
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompareArgs {
    household: String,
    scenarios: Vec<String>,
    #[serde(default)]
    real: Option<bool>,
    #[serde(default)]
    method: Option<Method>,
    #[serde(default)]
    paths: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

/// The key results of one scenario's deterministic path, summed unrounded and rounded once (P8).
fn key_results(projection: &Projection, m: &Money) -> Result<Vec<(&'static str, f64)>, OpError> {
    let sum = |f: &dyn Fn(&PeriodSnapshot) -> f64| -> Result<f64, OpError> {
        let mut total = 0.0;
        for p in &projection.periods {
            let v = f(p);
            total += finite(if m.real { v / p.deflator } else { v }, At::TaxYear(p.tax_year))?;
        }
        Ok(round(total, m.digits))
    };
    let end = projection.periods.last().map_or(Ok(0.0), |p| m.balance(p, p.net_worth))?;
    Ok(vec![
        ("end_net_worth", end),
        ("lifetime_income", sum(&|p| p.income)?),
        ("lifetime_spending", sum(&|p| p.expenses)?),
        ("lifetime_tax", sum(&|p| p.taxes)?),
        ("converted_total", sum(&|p| p.converted)?),
        ("conversion_tax_total", sum(&|p| p.conversion_tax)?),
        ("shortfall_total", sum(&|p| p.shortfall)?),
    ])
}

/// `compare`: several scenarios of one household, key results side by side, with each one's difference from the first
/// listed (§9.2). It reports differences and nothing else: it does not say which is better (R17, §9.4). Monte Carlo
/// adds each scenario's success rate and cut share, from the same seed.
pub fn compare(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let CompareArgs { household, scenarios, real, method, paths, seed } = parse(args)?;
    check_paths_and_seed(paths, seed)?;
    if scenarios.len() < 2 {
        return Err(OpError::BadArgs("`scenarios` needs at least two plan ids to compare".to_owned()));
    }
    let snapshot = Snapshot::take(session, &household)?;
    let h = &snapshot.household;
    let figs = &snapshot.figs;
    let seed = seed.unwrap_or(DEFAULT_SEED);
    let method = method.unwrap_or(Method::MonteCarlo);
    // One money for every scenario, or a difference would subtract today's money from nominal: the first scenario's
    // own display setting unless the caller says.
    let first = scenarios.first().map_or("", String::as_str);
    let real_used = real.unwrap_or_else(|| h.scenarios.iter().find(|s| s.id == first).is_some_and(|s| s.display.real));
    let mut rows: Vec<Value> = Vec::new();
    let mut baseline: Option<Vec<(&'static str, f64)>> = None;
    let mut warnings: Vec<OpWarning> = Words::new(figs.jurisdiction).all(&figs.warnings);
    let mut currency = String::new();
    for (index, id) in scenarios.iter().enumerate() {
        cancelled_before(control)?;
        let ctx = snapshot.ctx(id, run_kind(method))?;
        currency = ctx.prepared.currency.code().to_owned();
        let m = Money { real: real_used, digits: ctx.digits };
        let projection = ctx.deterministic();
        let mut results = key_results(&projection, &m)?;
        let mut monte = Value::Null;
        if method == Method::MonteCarlo {
            let returns = ctx.stochastic(seed)?;
            let r = run_monte_carlo(ctx.run(), &returns, paths.unwrap_or(DEFAULT_PATHS), control)
                .map_err(|_| OpError::Cancelled)?;
            monte = json!({"paths": r.n_paths, "success_rate": r.success_rate, "cut_share": r.cut_share});
            results.push(("success_rate", r.success_rate));
            if let Some(cut) = r.cut_share {
                results.push(("cut_share", cut));
            }
        }
        // The projection carries what preparing the run noted too (R15): each warning says which scenario it is from.
        let words = ctx.words();
        warnings.extend(projection.warnings.iter().map(|w: &Warning| tagged(words.warning(w), id)));
        let mut values = serde_json::Map::new();
        let mut differences = serde_json::Map::new();
        for (k, v) in &results {
            values.insert((*k).to_owned(), json!(v));
            if let Some(reference) = baseline.as_ref().and_then(|b| b.iter().find(|(bk, _)| bk == k)) {
                differences.insert((*k).to_owned(), json!(round(v - reference.1, 6)));
            }
        }
        rows.push(json!({
            "scenario": {"id": id, "name": ctx.scenario_name},
            "results": values,
            "difference_from_first": if index > 0 { Value::Object(differences) } else { Value::Null },
            "monte_carlo": monte,
            "overrides": overrides_of(h, id),
        }));
        if baseline.is_none() {
            baseline = Some(results);
        }
    }
    let figures = Ctx::figures_of(figs);
    let out = json!({
        "household": h.id,
        "currency": currency,
        "real": real_used,
        "method": method,
        "seed": seed,
        "compared_with": scenarios.first(),
        "scenarios": rows,
        "note": "Differences are from the first plan listed. They describe what each plan's assumptions give; they do not say which to choose. Success rates are shares of simulated paths, not forecasts.",
        "figures": figures,
        "disclaimer": disclaimer(),
    });
    Ok(with_warnings(out, warnings))
}

/// A warning marked with the scenario it came from: into its `data` when that is an object, else beside it.
fn tagged(mut w: OpWarning, scenario: &str) -> OpWarning {
    w.data = Some(match w.data.take() {
        Some(Value::Object(mut map)) => {
            map.insert("scenario".to_owned(), json!(scenario));
            Value::Object(map)
        }
        Some(other) => json!({"scenario": scenario, "value": other}),
        None => json!({"scenario": scenario}),
    });
    w
}

/// What one scenario does to the household's shared events and what it adds (§5.9): the overrides it sets, with the
/// fields each changes, the shared events it switches off, and its own events. These are among the differences
/// between scenarios, so `compare` lists them (§5.9). The shapes are `list_events`': an override as stored, an event as
/// stored.
fn overrides_of(h: &Household, scenario: &str) -> Value {
    let Some(s) = h.scenarios.iter().find(|s| s.id == scenario) else { return Value::Null };
    let overrides: Vec<Value> = s
        .event_overrides
        .iter()
        .map(|(event, over)| {
            let fields: Vec<&str> = [
                ("enabled", over.enabled.is_some()),
                ("start", over.start.is_some()),
                ("end", over.end.is_some()),
                ("scale", over.scale.is_some()),
            ]
            .iter()
            .filter(|(_, set)| *set)
            .map(|(name, _)| *name)
            .collect();
            json!({"event": event, "fields": fields, "override": over})
        })
        .collect();
    let switched_off: Vec<&str> =
        s.event_overrides.iter().filter(|(_, over)| over.enabled == Some(false)).map(|(id, _)| id.as_str()).collect();
    json!({"event_overrides": overrides, "switched_off": switched_off, "own_events": s.events})
}

// ---------------------------------------------------------------------------------------------------------------
// sustainable_spending
// ---------------------------------------------------------------------------------------------------------------

/// The scope of the spending factor, as the argument gives it.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ScopeArg {
    All,
    DiscretionaryOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SustainableArgs {
    household: String,
    scenario: String,
    #[serde(default)]
    rate: Option<f64>,
    #[serde(default)]
    band: Option<Vec<f64>>,
    #[serde(default)]
    scope: Option<ScopeArg>,
    #[serde(default)]
    paths: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

fn outcome_code(outcome: SearchOutcome) -> &'static str {
    match outcome {
        SearchOutcome::Found => "found",
        SearchOutcome::TargetUnreachable => "target_unreachable",
        SearchOutcome::AboveSearchRange => "above_search_range",
    }
}

fn level_json(level: &SpendingLevel, digits: i32) -> Result<Value, OpError> {
    let found = level.outcome == SearchOutcome::Found;
    // The wording of §7.10: what happens at this level, never what is safe.
    let statement = match level.outcome {
        SearchOutcome::Found => format!(
            "At this spending level, {:.0}% of simulated paths last to the end of the plan.",
            level.success_rate * 100.0
        ),
        SearchOutcome::TargetUnreachable => {
            "Even with the scaled spending at zero, the plan does not reach this share of simulated paths.".to_owned()
        }
        SearchOutcome::AboveSearchRange => {
            "The plan still reaches this share at the largest spending level the search tries, so no level is named."
                .to_owned()
        }
    };
    Ok(json!({
        "target": level.target,
        "outcome": outcome_code(level.outcome),
        "factor": if found { json!(level.factor) } else { Value::Null },
        "annual_spending": if found { json!(round(finite(level.annual_spending, At::Spending)?, digits)) } else { Value::Null },
        "success_rate": level.success_rate,
        "statement": statement,
    }))
}

/// `sustainable_spending`: the yearly spending at which a chosen share of simulated paths last to the end of the plan,
/// with the levels at other shares beside it and the plan's own spending and share (§7.10). The defaults are settings,
/// not recommendations. Amounts are in plan-start money (`real: true`).
pub fn sustainable_spending(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let SustainableArgs { household, scenario, rate, band, scope, paths, seed } = parse(args)?;
    check_paths_and_seed(paths, seed)?;
    if let Some(rate) = rate {
        check_share("rate", rate, false)?;
    }
    for share in band.iter().flatten() {
        check_share("band", *share, false)?;
    }
    let snapshot = Snapshot::take(session, &household)?;
    let ctx = snapshot.ctx(&scenario, RunKind::MonteCarlo)?;
    let seed = seed.unwrap_or(DEFAULT_SEED);
    let defaults = SustainableConfig::default();
    let config = SustainableConfig {
        target: rate.unwrap_or(defaults.target),
        band: band.unwrap_or(defaults.band),
        paths: paths.unwrap_or(defaults.paths),
        scope: match scope {
            None | Some(ScopeArg::All) => SpendingScope::All,
            Some(ScopeArg::DiscretionaryOnly) => SpendingScope::DiscretionaryOnly,
        },
        tolerance: defaults.tolerance,
    };
    let returns = ctx.stochastic(seed)?;
    let plan = ctx.run().plan();
    let found = search(plan, ctx.pack(), &ctx.figs.figures, ctx.run().price_level(), &returns, &config, control)
        .map_err(run_error)?;
    let digits = ctx.digits;
    let out = json!({
        "household": ctx.household_id,
        "scenario": {"id": scenario, "name": ctx.scenario_name},
        "currency": ctx.prepared.currency.code(),
        "real": true,
        "seed": seed,
        "paths": found.paths,
        "runs": found.runs,
        "scope": match config.scope { SpendingScope::All => "all", SpendingScope::DiscretionaryOnly => "discretionary_only" },
        "chosen": level_json(&found.chosen, digits)?,
        "band": found.band.iter().map(|l| level_json(l, digits)).collect::<Result<Vec<_>, _>>()?,
        "current": {
            "annual_spending": round(finite(found.current_spending, At::Spending)?, digits),
            "success_rate": found.current_success_rate,
            "first_month": found.first_month.map(|m| m.to_string()),
        },
        "settings_not_recommendations": "The share and the band are settings you can change, not recommendations.",
        "note": NOT_ADVICE,
        "figures": ctx.figures_out(),
        "disclaimer": disclaimer(),
    });
    Ok(with_warnings(out, ctx.warnings()))
}

pub(crate) fn cancelled_before(control: Option<&RunControl>) -> Result<(), OpError> {
    if control.is_some_and(|c| c.cancel.load(std::sync::atomic::Ordering::Relaxed)) {
        return Err(OpError::Cancelled);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// schemas
// ---------------------------------------------------------------------------------------------------------------

fn base_properties() -> serde_json::Map<String, Value> {
    let Value::Object(map) = json!({
        "household": {"type": "string", "description": "The household's id."},
        "scenario": {"type": "string", "description": "The scenario's id."},
    }) else {
        return serde_json::Map::new();
    };
    map
}

fn schema_of(required: &[&str], extra: Value) -> Value {
    let mut properties = base_properties();
    if let Value::Object(more) = extra {
        properties.extend(more);
    }
    json!({"type": "object", "additionalProperties": false, "required": required, "properties": properties})
}

fn paths_seed() -> Value {
    json!({
        "paths": {"type": "integer", "minimum": 1, "maximum": MAX_PATHS, "description": "The number of Monte Carlo paths; 1,000 when left out."},
        "seed": {"type": "integer", "minimum": 0, "maximum": MAX_SEED, "description": "The seed; 0 when left out. The same seed and input give the same result."},
    })
}

/// The schema of `explain_year`.
pub fn explain_year_schema() -> Value {
    schema_of(
        &["household", "scenario", "tax_year"],
        json!({
            "tax_year": {"type": "integer", "description": "The year the tax year starts in."},
            "real": {"type": "boolean", "description": "Amounts in today's money (true) or nominal (false); the scenario's own setting when left out."},
        }),
    )
}

/// The schema of `explain_purchases`.
pub fn explain_purchases_schema() -> Value {
    let mut properties = base_properties();
    properties.insert(
        "scenario".to_owned(),
        json!({"type": "string", "description": "The scenario's id; the household's first scenario when left out."}),
    );
    json!({"type": "object", "additionalProperties": false, "required": ["household"], "properties": properties})
}

/// The schema of `monte_carlo`.
pub fn monte_carlo_schema() -> Value {
    let mut extra = paths_seed();
    if let Value::Object(map) = &mut extra {
        map.insert("real".to_owned(), json!({"type": "boolean", "description": "Net-worth and account percentiles, and the sample's amounts, in today's money (true) or nominal (false)."}));
        map.insert("sample".to_owned(), json!({"type": "boolean", "description": "Also give a sample of whole paths in `result.sample` (default false): up to 100 spread evenly by end balance and up to 100 that ran short, each with its accounts' balance and withdrawals so far for every band."}));
    }
    schema_of(&["household", "scenario"], extra)
}

/// The schema of `backtest`.
pub fn backtest_schema() -> Value {
    let tier = json!({"type": "number", "minimum": 0, "maximum": 1});
    schema_of(
        &["household", "scenario", "history", "stock_share"],
        json!({
            "history": {
                "type": "object", "additionalProperties": false, "required": ["source", "years"],
                "description": "The user's own returns history, already read from their file: where it came from and one entry for each consecutive year.",
                "properties": {
                    "source": {"type": "string"},
                    "years": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false, "required": ["year", "stocks", "bonds", "inflation"],
                        "properties": {"year": {"type": "integer"}, "stocks": {"type": "number"}, "bonds": {"type": "number"}, "inflation": {"type": "number"}}
                    }},
                },
            },
            "stock_share": {
                "type": "object", "additionalProperties": false,
                "required": ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"],
                "description": "Each risk tier's share in stocks, the rest in bonds.",
                "properties": {"very_aggressive": tier, "aggressive": tier, "moderate": tier, "conservative": tier, "very_conservative": tier},
            },
        }),
    )
}

/// The schema of `compare`.
pub fn compare_schema() -> Value {
    let mut extra = paths_seed();
    if let Value::Object(map) = &mut extra {
        map.insert("scenarios".to_owned(), json!({"type": "array", "minItems": 2, "items": {"type": "string"}, "description": "The scenarios' ids; each is compared with the first."}));
        map.insert("real".to_owned(), json!({"type": "boolean", "description": "Amounts in today's money (true) or nominal (false); the first scenario's own setting when left out."}));
        map.insert("method".to_owned(), json!({"type": "string", "enum": ["monte_carlo", "deterministic"], "description": "monte_carlo (the default) adds each scenario's success rate; deterministic leaves it out."}));
    }
    let mut schema = schema_of(&["household", "scenarios"], extra);
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        properties.remove("scenario");
    }
    schema
}

/// The schema of `sustainable_spending`.
pub fn sustainable_spending_schema() -> Value {
    let mut extra = paths_seed();
    if let Value::Object(map) = &mut extra {
        map.insert("rate".to_owned(), json!({"type": "number", "exclusiveMinimum": 0, "maximum": 1, "description": "The share of simulated paths that should last to the end of the plan; 0.80 when left out."}));
        map.insert("band".to_owned(), json!({"type": "array", "items": {"type": "number", "exclusiveMinimum": 0, "maximum": 1}, "description": "Other shares to show beside it; 0.70 and 0.95 when left out."}));
        map.insert("scope".to_owned(), json!({"type": "string", "enum": ["all", "discretionary_only"], "description": "Which expense streams the search scales; all when left out."}));
    }
    schema_of(&["household", "scenario"], extra)
}
