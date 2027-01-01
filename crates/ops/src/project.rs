//! `project`: one scenario of one household, projected (docs/07 §9.2 "Projection").
//!
//! It always runs the deterministic path, the scenario's assumptions at the deterministic rate (§7.5), which gives
//! the per-period table. By default it also runs Monte Carlo (§7.5, §7.7): `paths` paths (1,000 unless asked, held
//! to the core's cap) from a fixed seed, so the same input gives the same output (R6). That adds the share of paths
//! that last to the end of the plan, the share of those with a spending cut, and the net-worth percentile bands.
//! With `method: "deterministic"` the Monte Carlo part is left out, and the output says so (`method`).
//!
//! Amounts are rounded to the currency's minor unit (§9.1, P8). With `real` they are in plan-start money: a balance
//! at a period's end is divided by the price level at that end, and a flow by the level at the period's start, where
//! flows land (§7.7).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::assumptions::RunKind;
use retirecraft_core::model::event::Effect;
use retirecraft_core::model::household::{Household, Scenario};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::price_level::PriceLevel;
/// The Monte Carlo limits and the progress and cancel handle a caller passes to [`run_with`] (§7.5).
pub use retirecraft_core::monte_carlo::{DEFAULT_PATHS, MAX_PATHS, RunControl};
use retirecraft_core::monte_carlo::{MonteCarloResult, monte_carlo};
use retirecraft_core::returns::{FixedReturns, StochasticReturns, deterministic_rates};
use retirecraft_core::schema::{CmpOp, FieldSpec, FieldType, FieldValue};
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::sim::{PreparedRun, prepare_run, simulate};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{Date, FiguresTimeline, Jurisdiction, PackData, YearMonth};
use retirecraft_money::Currency;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::OpError;
use crate::packs;
use crate::session::Session;
use crate::warning::{OpWarning, Words};
/// How a pack fills the tax years after its last known one (§6.4): `indexed` or `held`. It comes from the figures
/// timeline the run used (#57).
pub use retirecraft_core::LaterYears;

/// The operation's name.
pub const NAME: &str = "project";

/// What the operation does, for `tools` and MCP. It carries the advice guard (§9.4).
pub const DESCRIPTION: &str = "Project one scenario of one household: net worth, income, spending, tax and any \
     shortfall for each tax year on the deterministic path, with each tax year's net worth in parts \
     (`accounts`, `properties` and `debts`: each one's id and amount at the year's end; their names are in the \
     top-level lists of the same names), the figures' tax years and sources, the warnings and the disclaimer. \
     Each period also has `accounts_total`: every account's balance at the period's end, in the same basis as \
     `net_worth`, which is net worth without property and debts; and `unpaid_so_far`: the running sum of \
     `shortfall` from the plan's start to that period, which in real mode adds each year's amount at that year's \
     start prices, as `shortfall` is. \
     Its `summary` also has key figures of the deterministic path, in the output's money (#638). \
     `retirement_cover_years`: the accounts' total (no property or debts) at the start of the first full tax year in \
     which everyone has retired, divided by that year's spending; a household already retired takes its first full \
     year; null when nobody has a retirement, someone living retires only at or after the plan's end, no full tax year \
     follows the last retirement, or that year's spending is 0. \
     `withdrawals_exceed_income`: the first tax year in which withdrawals from accounts are larger than the year's \
     income, that is `explain_year`'s `income.total` (streams, plus one-off lump sums from events and entitlements; \
     never withdrawals or growth); null if never. \
     `largest_withdrawal`: the largest yearly total withdrawn from accounts and its tax year; null when nothing is \
     withdrawn. \
     `at_milestones`: net worth at the end of the tax year of each person's retirement (not for someone who dies \
     before retiring), of the first assumed death and of the plan's end, in tax-year order, each with its `kind`, its \
     `person` where there is one and its `tax_year`. \
     Unless `method` is `deterministic` it also runs Monte Carlo from a fixed seed: the share of \
     simulated paths that last to the end of the plan, the share of those with a spending cut, and net-worth \
     percentile bands for each tax year. `scenario_pack` replaces the scenario's pack decisions for this run only; nothing is saved. A run that \
     needs an assumption that is not entered (inflation or a used tier's return; for Monte Carlo, or the `Median` \
     deterministic rate, that tier's volatility; for Monte Carlo the correlation) is refused with \
     `assumption_not_entered`, whose data names the `assumption` and the `run`. Results \
     are projections of the user's own assumptions, not advice; present them as such and do not recommend products \
     or actions.";

/// The disclaimer's stable code. The desktop app shows its own translation of [`DISCLAIMER`] for it.
pub const DISCLAIMER_CODE: &str = "not_advice";

/// The disclaimer every result carries (R18, §15.2), in English for the CLI and MCP. Its wording is part of the UK
/// wording review (§15.1).
pub const DISCLAIMER: &str = "These results are projections built from your own assumptions and the figures shown. \
     They are not advice. Law and figures change. For advice on your own situation, speak to a regulated adviser.";

/// The arguments.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Args {
    /// The household's id.
    pub household: String,
    /// The scenario's id.
    pub scenario: String,
    /// Amounts in today's money (`true`) or nominal (`false`); the scenario's display setting when left out.
    #[serde(default)]
    pub real: Option<bool>,
    /// The scenario's pack decisions to use instead of the saved ones, for this run only (a form's draft). Nothing is
    /// saved.
    #[serde(default)]
    pub scenario_pack: Option<Value>,
    /// How to project: Monte Carlo (the default) or the deterministic path only.
    #[serde(default)]
    pub method: Option<Method>,
    /// The number of Monte Carlo paths; [`DEFAULT_PATHS`] when left out, held to `1..=`[`MAX_PATHS`].
    #[serde(default)]
    pub paths: Option<u32>,
    /// The Monte Carlo seed; [`DEFAULT_SEED`] when left out, at most [`MAX_SEED`].
    #[serde(default)]
    pub seed: Option<u64>,
}

/// The largest seed accepted: 2^53 − 1, the largest integer every JSON reader holds exactly, so a seed read back from a
/// result gives the same run.
pub const MAX_SEED: u64 = (1 << 53) - 1;

/// The seed a Monte Carlo run uses when the caller gives none. Scenarios carry no seed of their own yet, so every
/// run of the same input draws the same paths (R6).
pub const DEFAULT_SEED: u64 = 0;

/// How the projection was made.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// One path at the deterministic rate: no spread, no probability.
    Deterministic,
    /// The deterministic path for the table, and Monte Carlo for the spread and the share of paths that last.
    MonteCarlo,
}

/// Net worth across the Monte Carlo paths at one period, in the output's money (real or nominal).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BandOut {
    /// The tax year.
    pub tax_year: i32,
    /// Its label.
    pub label: String,
    /// The 10th percentile.
    pub p10: f64,
    /// The 25th percentile.
    pub p25: f64,
    /// The median.
    pub p50: f64,
    /// The 75th percentile.
    pub p75: f64,
    /// The 90th percentile.
    pub p90: f64,
}

/// What the Monte Carlo run found (§7.7). It describes outcomes and ranks nothing (R17).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MonteCarloOut {
    /// The paths that ran.
    pub paths: u32,
    /// The seed they were drawn from.
    pub seed: u64,
    /// The share of paths in which every tax year's spending and tax were paid in full.
    pub success_rate: f64,
    /// Of those paths, the share in which the scenario's spending rule cut spending at least once; `None` when no
    /// path lasted.
    pub cut_share: Option<f64>,
    /// Whether the scenario has a spending rule that can cut spending, so a cut share of 0 is a finding.
    pub spending_rule: bool,
    /// Net-worth percentiles, one entry a period, in the same order as `periods`.
    pub bands: Vec<BandOut>,
}

/// A household or scenario, by id and name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Named {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// The household projected.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HouseholdOut {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Demo data, always labelled as such.
    pub sample: bool,
}

/// A tax year, by the year it starts in and the pack's label for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TaxYear {
    /// The year the tax year starts in.
    pub tax_year: i32,
    /// The pack's label, such as `2026` or `2026-27`.
    pub label: String,
}

/// One period of the projection.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PeriodOut {
    /// The year its tax year starts in.
    pub tax_year: i32,
    /// The pack's label for the tax year.
    pub label: String,
    /// Its first month, `YYYY-MM`.
    pub start: String,
    /// Each person's age in whole years at the period's start, in household order.
    pub ages: Vec<u16>,
    /// Accounts plus property minus debts at the period's end.
    pub net_worth: f64,
    /// Income in the period.
    pub income: f64,
    /// Spending in the period, after any guardrail cut.
    pub expenses: f64,
    /// Tax in the period.
    pub taxes: f64,
    /// Spending that could not be paid.
    pub shortfall: f64,
    /// Every account's balance at the period's end (#661): net worth without property and debts, the sum of
    /// `accounts`. Named `accounts_total` because `accounts` is the list of each one's balance (#534).
    #[serde(default)]
    pub accounts_total: f64,
    /// The spending that could not be paid from the plan's start up to and including this period (#661): the
    /// running sum of `shortfall`. It never falls, and is 0 until spending first goes unpaid (amounts too small to show can add up
    /// before `summary.first_shortfall`).
    #[serde(default)]
    pub unpaid_so_far: f64,
    /// Each account's balance at the period's end, by id (#534). With `properties` less `debts` it sums to
    /// `net_worth`, within rounding.
    #[serde(default)]
    pub accounts: Vec<PartOut>,
    /// Each property's value at the period's end, by id: a property bought later is not here yet, and one sold is 0.
    #[serde(default)]
    pub properties: Vec<PartOut>,
    /// Each debt's balance at the period's end, by id: a debt that starts later is not here yet, and one cleared is 0.
    #[serde(default)]
    pub debts: Vec<PartOut>,
}

/// One part of net worth at a period's end (#534): an account's balance, a property's value or a debt's balance, in
/// the output's money. Its name is in the output's list of that kind.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PartOut {
    /// The account's, property's or debt's id.
    pub id: String,
    /// The amount at the period's end.
    pub amount: f64,
}

/// One citation of the figures.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceOut {
    /// The document.
    pub document: String,
    /// The part of it.
    pub section: String,
    /// Where it is published, if online.
    pub url: Option<String>,
    /// When it was read, `YYYY-MM-DD`.
    pub read: String,
}

/// One tax year of figures the run used (R18).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FigureYearOut {
    /// The tax year.
    pub tax_year: i32,
    /// The pack's label for it.
    pub label: String,
    /// The built-in revision.
    pub revision: u32,
    /// Where the figures come from.
    pub sources: Vec<SourceOut>,
}

/// How tax years after the last known one get their figures (R18, P6).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LaterYearsOut {
    /// The rule, as a stable code: `indexed` or `held`.
    pub rule: LaterYears,
    /// The last tax year with published figures.
    pub last: TaxYear,
    /// The rule in English, for the CLI and MCP. The desktop app translates by `rule`.
    pub text: String,
}

/// A fixed text with a stable code: English for the CLI and MCP, and the code for the desktop app's translation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TextOut {
    /// The stable code.
    pub code: String,
    /// The English text.
    pub text: String,
}

/// The figures behind the results (R18, §6.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FiguresOut {
    /// Each tax year with published figures.
    pub years: Vec<FigureYearOut>,
    /// How later tax years get theirs; `None` only when the pack has no known year.
    pub later_years: Option<LaterYearsOut>,
    /// True when the user's figures changed anything.
    pub edited: bool,
}

/// What the projection comes to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Summary {
    /// The first tax year.
    pub first: TaxYear,
    /// The last tax year.
    pub last: TaxYear,
    /// Net worth at the end of the last period.
    pub end_net_worth: f64,
    /// The first tax year with spending that could not be paid, if any.
    pub first_shortfall: Option<TaxYear>,
    /// Tax over the whole projection.
    pub total_tax: f64,
    /// How many years of spending the accounts alone would cover when everyone has retired (#638): the accounts' total
    /// at the start of the first full tax year in which every person has retired, divided by that year's spending.
    /// Property and debts are not counted. A household already retired at the plan's start takes its first full year.
    /// `None` when nobody has a retirement, when someone living retires only at or after the plan's end, when no full
    /// tax year follows the last retirement, or when that year's spending is 0. A person who dies before retiring is
    /// not waited for. A number of years, not money.
    #[serde(default)]
    pub retirement_cover_years: Option<f64>,
    /// The first tax year in which the withdrawals from accounts are larger than the year's income (#638): the income
    /// is the period's `income`, as `explain_year`'s `income.total`: streams (pay, pensions, benefits), plus one-off
    /// lump sums from events and entitlements; not withdrawals or investment growth. `None` if that never happens.
    #[serde(default)]
    pub withdrawals_exceed_income: Option<TaxYear>,
    /// The largest yearly total withdrawn from accounts, and its tax year (#638); the earliest if several tie. `None`
    /// when nothing is withdrawn. In the output's money.
    #[serde(default)]
    pub largest_withdrawal: Option<YearAmount>,
    /// Net worth at each person's retirement within the plan, at the first assumed death and at the plan's end, in tax
    /// year order (#638). Each is the net worth at the end of the tax year the milestone falls in, as `periods` shows
    /// it. In the output's money.
    #[serde(default)]
    pub at_milestones: Vec<Milestone>,
}

/// An amount in one tax year (#638).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct YearAmount {
    /// The tax year.
    pub tax_year: TaxYear,
    /// The amount, in the output's money.
    pub amount: f64,
}

/// What a milestone is (#638).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneKind {
    /// A person's retirement.
    Retirement,
    /// The first assumed death.
    FirstDeath,
    /// The end of the plan.
    End,
}

/// Net worth at a milestone of the plan (#638).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Milestone {
    /// What the milestone is.
    pub kind: MilestoneKind,
    /// The person it is about; `None` for the end of the plan.
    pub person: Option<Named>,
    /// The tax year it falls in.
    pub tax_year: TaxYear,
    /// Net worth at the end of that tax year, in the output's money.
    pub net_worth: f64,
}

/// A comparison in a field's `shown_when`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConditionOut {
    /// The other field's name.
    pub field: String,
    /// `eq`, `ne`, `lt`, `le`, `gt` or `ge`.
    pub op: String,
    /// The value compared with.
    pub value: Value,
}

/// One option of a choice field.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChoiceOut {
    /// The code stored.
    pub code: String,
    /// The English label, which is the translation key.
    pub label: String,
}

/// One field of the pack's form for the scenario's decisions (§5.6, §11.3).
///
/// This is the wire shape of a core `FieldSpec`, and `ops` owns it by design (R22, #56): the core's schema types are
/// statics a pack declares and only ever leave the core, so they are not deserializable. `ops` maps each `FieldSpec`
/// to a `FieldOut`, with its texts as English catalogue keys.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FieldOut {
    /// The key in the scenario's `pack`.
    pub name: String,
    /// The English label, which is the translation key (§12.5).
    pub label: String,
    /// `money`, `rate`, `integer`, `bool`, `choice`, `year_month`, `date`, `group`, `text`, or `person`: the id of one
    /// of the household's people (#434).
    pub kind: String,
    /// The lowest value allowed, for a number.
    pub min: Option<f64>,
    /// The highest value allowed, for a number.
    pub max: Option<f64>,
    /// Whether a value must be given.
    pub required: bool,
    /// Whether the field is advanced (§11.3, #428): a technical fact most users won't know offhand. A form that creates a
    /// household asks none, and every other form folds them away under "Advanced". Never `true` with `required`.
    #[serde(default)]
    pub advanced: bool,
    /// The regions the field applies to, by region code (§5.6, #626); empty for every region. A household in none of
    /// them is not asked the field, and a value already stored for it is kept, not deleted.
    #[serde(default)]
    pub regions: Vec<String>,
    /// The options of a choice.
    pub choices: Vec<ChoiceOut>,
    /// The fields of a group.
    pub fields: Vec<FieldOut>,
    /// When the field is shown, if not always.
    pub shown_when: Option<ConditionOut>,
    /// Help shown with the field, in English, which is the translation key (§11.3).
    pub help: Option<String>,
    /// The unit shown after the value, in English, which is the translation key, where the kind doesn't imply one.
    pub unit: Option<String>,
}

/// The result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Output {
    /// The household.
    pub household: HouseholdOut,
    /// The scenario.
    pub scenario: Named,
    /// The pack's id.
    pub pack: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Amounts in today's money (`true`) or nominal (`false`).
    pub real: bool,
    /// The engine version (§8.4).
    pub engine_version: String,
    /// How the projection was made.
    pub method: Method,
    /// The Monte Carlo result, when `method` is `monte_carlo`.
    pub monte_carlo: Option<MonteCarloOut>,
    /// The people, in household order; `PeriodOut::ages` follows it.
    pub people: Vec<Named>,
    /// Each account in any period's `accounts`, in the plan's order, by id and name (#534).
    #[serde(default)]
    pub accounts: Vec<Named>,
    /// Each property in any period's `properties`, those a purchase brings included, in the plan's order (#534).
    #[serde(default)]
    pub properties: Vec<Named>,
    /// Each debt in any period's `debts`, the loans purchases start included, in the plan's order (#534).
    #[serde(default)]
    pub debts: Vec<Named>,
    /// Each period.
    pub periods: Vec<PeriodOut>,
    /// What it comes to.
    pub summary: Summary,
    /// The figures behind it.
    pub figures: FiguresOut,
    /// The figures' warnings, then the run's (§7.6), in the shape of every ops result.
    pub warnings: Vec<OpWarning>,
    /// The pack's form for the scenario's decisions: the fields that apply in the scenario's regions, where it lives
    /// and each region it moves to (`regions` on each; #626). `describe_pack` lists every field.
    pub scenario_fields: Vec<FieldOut>,
    /// The scenario's pack decisions this run used.
    pub scenario_pack: Value,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
}

/// The arguments' JSON schema.
pub fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["household", "scenario"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "scenario": {"type": "string", "description": "The scenario's id."},
            "real": {
                "type": "boolean",
                "description": "Amounts in today's money (true) or nominal (false); the scenario's own setting when left out."
            },
            "scenario_pack": {
                "type": "object",
                "description": "The scenario's pack decisions for this run only, in place of the saved ones. Nothing is saved."
            },
            "method": {
                "type": "string",
                "enum": ["monte_carlo", "deterministic"],
                "description": "monte_carlo (the default) adds the spread and the share of paths that last; deterministic runs the one path only."
            },
            "paths": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_PATHS,
                "description": "The number of Monte Carlo paths; 1,000 when left out."
            },
            "seed": {
                "type": "integer",
                "minimum": 0,
                "maximum": MAX_SEED,
                "description": "The Monte Carlo seed; 0 when left out. The same seed and input give the same result."
            }
        }
    })
}

/// Runs the operation from JSON, as the registry does.
pub fn run_json(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Args = serde_json::from_value(args).map_err(|e| OpError::BadArgs(e.to_string()))?;
    let output = run_with(session, &args, control)?;
    serde_json::to_value(output).map_err(|e| OpError::Internal(format!("the result could not be written as JSON: {e}")))
}

/// The checks the schema states and serde does not make: the path count and the seed's range.
fn check(args: &Args) -> Result<(), OpError> {
    if let Some(paths) = args.paths
        && !(1..=MAX_PATHS).contains(&paths)
    {
        return Err(OpError::BadArgs(format!("`paths` must be from 1 to {MAX_PATHS}, not {paths}")));
    }
    if let Some(seed) = args.seed
        && seed > MAX_SEED
    {
        return Err(OpError::BadArgs(format!("`seed` must be from 0 to {MAX_SEED}, not {seed}")));
    }
    Ok(())
}

/// Runs the operation.
pub fn run(session: &Session, args: &Args) -> Result<Output, OpError> {
    run_with(session, args, None)
}

/// Runs the operation, adding each finished Monte Carlo path to `control`'s progress and stopping when it is
/// cancelled.
pub fn run_with(session: &Session, args: &Args, control: Option<&RunControl>) -> Result<Output, OpError> {
    let Ran { mut output, warnings, .. } = run_warned(session, args, control)?;
    output.warnings = warnings;
    Ok(output)
}

/// One `project` run with what it was made from, for `what_if`'s parts (#189): the parts are read from this run, not
/// from a second one.
pub(crate) struct Ran {
    /// The result, with `warnings` left empty: they are in [`Ran::warnings`].
    pub(crate) output: Output,
    /// The figures' warnings, then the run's, in the shape of every ops result.
    pub(crate) warnings: Vec<OpWarning>,
    /// The deterministic path.
    pub(crate) projection: Projection,
    /// The prepared run: its plan and periods.
    pub(crate) run: PreparedRun,
    /// The Monte Carlo result, when `method` is `monte_carlo`.
    pub(crate) monte_carlo: Option<MonteCarloResult>,
    /// The household's pack.
    pub(crate) pack: &'static dyn Jurisdiction,
    /// The currency's minor digits, to which amounts are rounded.
    pub(crate) digits: i32,
}

/// Runs the operation as [`run_with`] does, and keeps what the run was made from.
pub(crate) fn run_warned(session: &Session, args: &Args, control: Option<&RunControl>) -> Result<Ran, OpError> {
    check(args)?;
    let household = session.household(&args.household)?;
    let mut scenario = household.scenarios.iter().find(|s| s.id == args.scenario).cloned().ok_or_else(|| {
        let known: Vec<&str> = household.scenarios.iter().map(|s| s.id.as_str()).collect();
        OpError::NoScenario {
            household: household.id.clone(),
            scenario: args.scenario.clone(),
            known: known.join(", "),
        }
    })?;
    if let Some(draft) = &args.scenario_pack {
        if !draft.is_object() {
            return Err(OpError::BadArgs("`scenario_pack` must be an object of named fields".to_owned()));
        }
        scenario.pack = PackData(draft.clone());
    }
    let jurisdiction = packs::find(&household.jurisdiction.pack)?;
    let currency =
        Currency::from_code(&household.currency).map_err(|_| OpError::UnknownCurrency(household.currency.clone()))?;

    let plan = retirecraft_core::model::household::compose(&household, &scenario).map_err(OpError::Invalid)?;
    let files = session.figures_files(&household.jurisdiction.pack)?;
    let (figures, figure_warnings) = packs::figures(jurisdiction, &files).map_err(OpError::Invalid)?;
    let issues = retirecraft_core::validation::validate_plan(jurisdiction, &plan, &figures);
    if !issues.is_empty() {
        return Err(OpError::Invalid(issues));
    }
    let method = args.method.unwrap_or(Method::MonteCarlo);
    // Refused before anything runs when an assumption the run needs is not entered (§11.8, rule 15).
    let assumptions = plan.resolve_assumptions(run_kind(method))?;
    let prices = PriceLevel::Constant(assumptions.inflation);
    let run = prepare_run(&plan, jurisdiction, &figures, &prices).map_err(OpError::Invalid)?;
    let returns = FixedReturns::new(deterministic_rates(
        &assumptions.returns,
        &assumptions.volatility,
        assumptions.deterministic_rate,
    ));
    let projection = simulate(&run, &returns, 0);
    let seed = args.seed.unwrap_or(DEFAULT_SEED);
    let result = match method {
        Method::Deterministic => None,
        Method::MonteCarlo => {
            let stochastic = StochasticReturns::new(
                &assumptions.returns,
                &assumptions.volatility,
                assumptions.shape,
                &assumptions.correlation,
                seed,
            )
            .map_err(|issue| OpError::Invalid(vec![issue]))?;
            let paths = args.paths.unwrap_or(DEFAULT_PATHS);
            Some(monte_carlo(&run, &stochastic, paths, control).map_err(|_| OpError::Cancelled)?)
        }
    };

    let real = args.real.unwrap_or(scenario.display.real);
    let digits = i32::from(currency.minor_digits());
    let words = Words::of_run(jurisdiction, &plan, run.periods());
    let mut out = output(&household, &scenario, jurisdiction, &figures, &projection, real, digits)?;
    crate::key_figures::fill(&mut out.summary, &run, &projection, jurisdiction, real, digits)?;
    let warnings = words.all(figure_warnings.iter().chain(&projection.warnings));
    out.method = method;
    let names = PartNames::of(&plan);
    out.accounts = PartNames::held(&names.accounts, &out.periods, |p| &p.accounts);
    out.properties = PartNames::held(&names.properties, &out.periods, |p| &p.properties);
    out.debts = PartNames::held(&names.debts, &out.periods, |p| &p.debts);
    out.monte_carlo = result.as_ref().map(|r| monte_carlo_out(r, seed, &out.periods, real, digits)).transpose()?;
    if let Some(mc) = &mut out.monte_carlo {
        mc.spending_rule = !matches!(scenario.spending_rule, SpendingRule::None);
    }
    Ok(Ran { output: out, warnings, projection, run, monte_carlo: result, pack: jurisdiction, digits })
}

/// The kind of run a method makes, as a refusal for an assumption not entered names it.
pub(crate) fn run_kind(method: Method) -> RunKind {
    match method {
        Method::Deterministic => RunKind::Projection,
        Method::MonteCarlo => RunKind::MonteCarlo,
    }
}

/// The Monte Carlo result in the output's money, rounded once (P8). Its periods are the deterministic path's, so
/// each band takes its tax year from the period of the same index.
fn monte_carlo_out(
    result: &MonteCarloResult,
    seed: u64,
    periods: &[PeriodOut],
    real: bool,
    digits: i32,
) -> Result<MonteCarloOut, OpError> {
    let bands = result
        .percentiles
        .iter()
        .zip(periods)
        .map(|(p, period)| {
            // Net worth is an end-of-period balance, so real terms divide by the price level at the period's end.
            let scale = if real && p.deflator_end > 0.0 { p.deflator_end } else { 1.0 };
            let amount = |v: f64| {
                let v = v / scale;
                if v.is_finite() { Ok(round(v, digits)) } else { Err(OpError::NotFinite(period.tax_year)) }
            };
            Ok(BandOut {
                tax_year: period.tax_year,
                label: period.label.clone(),
                p10: amount(p.p10)?,
                p25: amount(p.p25)?,
                p50: amount(p.p50)?,
                p75: amount(p.p75)?,
                p90: amount(p.p90)?,
            })
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    Ok(MonteCarloOut {
        paths: result.n_paths,
        seed,
        success_rate: result.success_rate,
        cut_share: result.cut_share,
        spending_rule: false,
        bands,
    })
}

/// Rounds `amount` to `digits` decimals (P8: once, at the boundary).
pub(crate) fn round(amount: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    // Adding zero turns a negative zero into zero, so a tiny negative amount prints as 0, not -0.
    (amount * scale).round() / scale + 0.0
}

fn tax_year(pack: &dyn Jurisdiction, year: i32) -> TaxYear {
    TaxYear { tax_year: year, label: pack.tax_year_label(year) }
}

/// Whole years from `birth` to the first of `month`.
fn age_at(birth: Date, month: YearMonth) -> u16 {
    let years = month.year - birth.year - i32::from(month.month < birth.month);
    u16::try_from(years.max(0)).unwrap_or(u16::MAX)
}

fn date(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn period_out(
    p: &PeriodSnapshot,
    household: &Household,
    pack: &dyn Jurisdiction,
    real: bool,
    digits: i32,
    unpaid: &mut f64,
) -> Result<PeriodOut, OpError> {
    let (at_start, at_end) = if real { (p.deflator, p.deflator_end) } else { (1.0, 1.0) };
    let amounts =
        [p.net_worth / at_end, p.income / at_start, p.expenses / at_start, p.taxes / at_start, p.shortfall / at_start];
    if amounts.iter().any(|a| !a.is_finite()) {
        return Err(OpError::NotFinite(p.tax_year));
    }
    let [net_worth, income, expenses, taxes, shortfall] = amounts.map(|a| round(a, digits));
    // The running sums are of unrounded amounts and rounded once, as shown (P8).
    *unpaid += p.shortfall / at_start;
    let accounts_total = p.balances.values().sum::<f64>() / at_end;
    if !unpaid.is_finite() || !accounts_total.is_finite() {
        return Err(OpError::NotFinite(p.tax_year));
    }
    let part = |map: &BTreeMap<String, f64>| -> Result<Vec<PartOut>, OpError> {
        map.iter()
            .map(|(id, v)| {
                let v = v / at_end;
                if v.is_finite() {
                    Ok(PartOut { id: id.clone(), amount: round(v, digits) })
                } else {
                    Err(OpError::NotFinite(p.tax_year))
                }
            })
            .collect()
    };
    Ok(PeriodOut {
        tax_year: p.tax_year,
        label: pack.tax_year_label(p.tax_year),
        start: p.start.to_string(),
        ages: household.people.iter().map(|person| age_at(person.birth, p.start)).collect(),
        net_worth,
        income,
        expenses,
        taxes,
        shortfall,
        accounts_total: round(accounts_total, digits),
        unpaid_so_far: round(*unpaid, digits),
        accounts: part(&p.balances)?,
        properties: part(&p.property)?,
        debts: part(&p.liabilities)?,
    })
}

/// The names of everything that can be a part of net worth in `plan` (#534): its accounts, its properties and those a
/// purchase brings, and its debts and the loans purchases start, each kind in the plan's order.
pub(crate) struct PartNames {
    pub(crate) accounts: Vec<Named>,
    pub(crate) properties: Vec<Named>,
    pub(crate) debts: Vec<Named>,
}

impl PartNames {
    pub(crate) fn of(plan: &Plan) -> PartNames {
        let named = |id: &str, name: &str| Named { id: id.to_owned(), name: name.to_owned() };
        let mut properties: Vec<Named> = plan.properties.iter().map(|p| named(&p.id, &p.name)).collect();
        let mut debts: Vec<Named> = plan.liabilities.iter().map(|d| named(&d.id, &d.name)).collect();
        for effect in plan.events.iter().flat_map(|e| &e.effects) {
            if let Effect::BuyProperty { property, loan, .. } = effect {
                properties.push(named(&property.id, &property.name));
                if let Some(loan) = loan {
                    debts.push(named(&loan.id, &loan.name));
                }
            }
        }
        PartNames {
            accounts: plan.accounts.iter().map(|a| named(&a.account.id, &a.account.name)).collect(),
            properties,
            debts,
        }
    }

    /// The name of `id` in `list`; its id when the plan does not name it.
    pub(crate) fn name(list: &[Named], id: &str) -> String {
        list.iter().find(|n| n.id == id).map_or_else(|| id.to_owned(), |n| n.name.clone())
    }

    /// Of `list`, those that some period holds, in `list`'s order, then any a period holds that `list` does not name.
    fn held(list: &[Named], periods: &[PeriodOut], of: fn(&PeriodOut) -> &[PartOut]) -> Vec<Named> {
        let held: BTreeSet<&str> = periods.iter().flat_map(|p| of(p).iter().map(|part| part.id.as_str())).collect();
        let mut out: Vec<Named> = Vec::new();
        for n in list {
            if held.contains(n.id.as_str()) && !out.iter().any(|o| o.id == n.id) {
                out.push(n.clone());
            }
        }
        for id in held {
            if !out.iter().any(|o| o.id == id) {
                out.push(Named { id: id.to_owned(), name: id.to_owned() });
            }
        }
        out
    }
}

/// The figures behind a result: each tax year with published figures and its sources, and how later years get theirs
/// (R18, §6.4). Every result of the projection group carries it.
pub(crate) fn figures_out(pack: &dyn Jurisdiction, figures: &FiguresTimeline, edited: bool) -> FiguresOut {
    FiguresOut {
        years: figures
            .known
            .values()
            .map(|f| FigureYearOut {
                tax_year: f.tax_year,
                label: pack.tax_year_label(f.tax_year),
                revision: f.revision,
                sources: f
                    .sources
                    .iter()
                    .map(|c| SourceOut {
                        document: c.document.clone(),
                        section: c.section.clone(),
                        url: c.url.clone(),
                        read: date(c.read),
                    })
                    .collect(),
            })
            .collect(),
        later_years: figures.known.keys().next_back().map(|last| {
            let rule = figures.later_years;
            let label = pack.tax_year_label(*last);
            let text = match rule {
                LaterYears::Indexed => format!("Later tax years use {label}'s figures, indexed for inflation."),
                LaterYears::Held => format!("Later tax years use {label}'s figures, unchanged."),
            };
            LaterYearsOut { rule, last: tax_year(pack, *last), text }
        }),
        edited,
    }
}

/// The disclaimer every result carries (R18, §15.2).
pub(crate) fn disclaimer() -> TextOut {
    TextOut { code: DISCLAIMER_CODE.to_owned(), text: DISCLAIMER.to_owned() }
}

fn output(
    household: &Household,
    scenario: &Scenario,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    projection: &Projection,
    real: bool,
    digits: i32,
) -> Result<Output, OpError> {
    let mut unpaid = 0.0;
    let periods = projection
        .periods
        .iter()
        .map(|p| period_out(p, household, pack, real, digits, &mut unpaid))
        .collect::<Result<Vec<_>, _>>()?;
    let (first, last) = match (periods.first(), periods.last()) {
        (Some(first), Some(last)) => (tax_year(pack, first.tax_year), tax_year(pack, last.tax_year)),
        _ => {
            return Err(OpError::Invalid(vec![retirecraft_core::Issue {
                code: "no_periods".to_owned(),
                path: String::new(),
                message: "The plan has no periods to project: everyone's life expectancy is before its start"
                    .to_owned(),
                citation: None,
            }]));
        }
    };
    let summary = Summary {
        first,
        last,
        end_net_worth: periods.last().map_or(0.0, |p| p.net_worth),
        first_shortfall: periods.iter().find(|p| p.shortfall > 0.0).map(|p| tax_year(pack, p.tax_year)),
        total_tax: round(periods.iter().map(|p| p.taxes).sum(), digits),
        // The key figures (#638) need the run's plan, so `run_warned` fills them in.
        retirement_cover_years: None,
        withdrawals_exceed_income: None,
        largest_withdrawal: None,
        at_milestones: Vec::new(),
    };
    let figures_out = figures_out(pack, figures, projection.figures_edited);
    Ok(Output {
        household: HouseholdOut { id: household.id.clone(), name: household.name.clone(), sample: household.sample },
        scenario: Named { id: scenario.id.clone(), name: scenario.name.clone() },
        pack: pack.id().to_owned(),
        currency: household.currency.clone(),
        real,
        engine_version: projection.engine_version.to_owned(),
        method: Method::Deterministic,
        monte_carlo: None,
        people: household.people.iter().map(|p| Named { id: p.id.clone(), name: p.name.clone() }).collect(),
        accounts: Vec::new(),
        properties: Vec::new(),
        debts: Vec::new(),
        periods,
        summary,
        figures: figures_out,
        warnings: Vec::new(),
        // A field this scenario's plan is out of region for is not asked, and a stored value for it is kept (#626).
        scenario_fields: pack
            .scenario_fields()
            .in_regions(&household.scenario_regions(scenario))
            .fields
            .iter()
            .map(FieldOut::from)
            .collect(),
        scenario_pack: scenario.pack.0.clone(),
        disclaimer: disclaimer(),
    })
}

impl From<&FieldSpec> for FieldOut {
    fn from(spec: &FieldSpec) -> Self {
        field_out(spec)
    }
}

fn field_out(spec: &FieldSpec) -> FieldOut {
    let mut out = FieldOut {
        name: spec.name.to_owned(),
        label: spec.label_key.to_owned(),
        kind: String::new(),
        min: None,
        max: None,
        required: spec.required,
        advanced: spec.advanced,
        regions: spec.regions.iter().map(|r| (*r).to_owned()).collect(),
        help: spec.help_key.map(str::to_owned),
        unit: spec.unit_key.map(str::to_owned),
        choices: Vec::new(),
        fields: Vec::new(),
        shown_when: spec.shown_when.as_ref().map(|c| ConditionOut {
            field: c.field.to_owned(),
            op: match c.op {
                CmpOp::Eq => "eq",
                CmpOp::Ne => "ne",
                CmpOp::Lt => "lt",
                CmpOp::Le => "le",
                CmpOp::Gt => "gt",
                CmpOp::Ge => "ge",
            }
            .to_owned(),
            value: match &c.value {
                FieldValue::Number(n) => json!(n),
                FieldValue::Bool(b) => json!(b),
                FieldValue::Choice(code) => json!(code),
            },
        }),
    };
    out.kind = match &spec.ty {
        FieldType::Money { min, max } | FieldType::Rate { min, max } => {
            (out.min, out.max) = (*min, *max);
            if matches!(spec.ty, FieldType::Money { .. }) { "money" } else { "rate" }
        }
        FieldType::Integer { min, max } => {
            // A bound past 2^53 loses precision as f64; no pack's integer field comes near it.
            (out.min, out.max) = (min.map(|v| v as f64), max.map(|v| v as f64));
            "integer"
        }
        FieldType::Bool => "bool",
        FieldType::Choice(choices) => {
            out.choices =
                choices.iter().map(|c| ChoiceOut { code: c.code.to_owned(), label: c.label_key.to_owned() }).collect();
            "choice"
        }
        FieldType::YearMonth => "year_month",
        FieldType::Date => "date",
        FieldType::Group { fields, .. } => {
            out.fields = fields.fields.iter().map(field_out).collect();
            "group"
        }
        FieldType::Text => "text",
        FieldType::Person => "person",
    }
    .to_owned();
    out
}
