//! Read-only questions about a scenario's dates and debts (docs/07 §9.2, §5.9): the pack's milestones, the timeline of
//! every dated thing resolved to months, and a debt's schedule. They prepare the run as `project` does, so they give the
//! dates the projection uses, and they change nothing.

use retirecraft_core::debt::debt_schedule as schedule_of;
use retirecraft_core::model::assumptions::RunKind;
use retirecraft_core::model::event::Effect;
use retirecraft_core::model::household::{Household, compose};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::sim::{PreparedRun, prepare_run};
use retirecraft_core::{FiguresTimeline, Jurisdiction, Label, Warning};
use retirecraft_money::Currency;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs::{self, pack};
use crate::project::{RunControl, round};
use crate::session::Session;
use crate::warning::{OpWarning, Words, with_warnings};

/// `list_milestones`.
pub const LIST_MILESTONES: &str = "list_milestones";
/// `list_timeline`.
pub const LIST_TIMELINE: &str = "list_timeline";
/// `debt_schedule`.
pub const DEBT_SCHEDULE: &str = "debt_schedule";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfScenario {
    household: String,
    scenario: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfDebt {
    household: String,
    scenario: String,
    liability: String,
}

pub(crate) struct Prepared {
    pub(crate) run: PreparedRun,
    pub(crate) currency: Currency,
    /// Prepared for dates with inflation not entered, so at none: amounts in its warnings assume no inflation.
    pub(crate) no_inflation: bool,
}

impl Prepared {
    /// The note a read prepared for dates gives when inflation is not entered (§11.8): its dates are right, and the
    /// amounts its warnings name assume no inflation (rule 15).
    pub(crate) fn notes(&self) -> Vec<OpWarning> {
        if !self.no_inflation {
            return Vec::new();
        }
        vec![
            OpWarning::new(
                "inflation_not_entered",
                "Amounts in these warnings assume no inflation: inflation is not entered.",
            )
            .at("assumptions.inflation".to_owned()),
        ]
    }
}

/// A household's pack and the figures its runs use.
pub(crate) struct Figs {
    pub(crate) jurisdiction: &'static dyn Jurisdiction,
    pub(crate) figures: FiguresTimeline,
    /// What the user's figures files changed, which a result says (R15).
    pub(crate) warnings: Vec<Warning>,
}

impl Figs {
    /// The pack `pack_id` and its figures, with the user's files applied.
    pub(crate) fn load(session: &Session, pack_id: &str) -> Result<Figs, OpError> {
        let jurisdiction = pack(pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.to_owned()))?;
        let files = session.figures_files(pack_id)?;
        let (figures, warnings) = packs::figures(jurisdiction, &files).map_err(OpError::Invalid)?;
        Ok(Figs { jurisdiction, figures, warnings })
    }
}

/// What a caller of [`prepare_in`] reads from the prepared run, and so which assumptions it needs entered (§11.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    /// Dates, labels and a debt's own schedule, which no assumption changes: inflation is used if it is entered, and
    /// none is needed. Without it, money a warning names assumes none, and [`Prepared::notes`] says so.
    Dates,
    /// A run of this kind, which is refused with `assumption_not_entered` unless every assumption it needs is entered.
    Run(RunKind),
}

/// Prepares the run of one scenario of `h`, as `project` does. Pure: it reads `h` and `figs` only.
pub(crate) fn prepare_in(h: &Household, scenario: &str, figs: &Figs, need: Need) -> Result<Prepared, OpError> {
    let chosen =
        h.scenarios.iter().find(|s| s.id == scenario).ok_or_else(|| crate::scenarios::no_scenario(h, scenario))?;
    let currency = Currency::from_code(&h.currency).map_err(|_| OpError::UnknownCurrency(h.currency.clone()))?;
    let plan = compose(h, chosen).map_err(OpError::Invalid)?;
    let issues = figs.jurisdiction.validate(&plan, &figs.figures);
    if !issues.is_empty() {
        return Err(OpError::Invalid(issues));
    }
    // A run refuses here when it needs an assumption that is not entered. The back-test does not need inflation (its
    // history gives it), and a read of dates needs nothing: each prepares at no inflation and says so.
    if let Need::Run(kind) = need {
        plan.resolve_assumptions(kind)?;
    }
    let no_inflation = plan.assumptions.inflation.is_none();
    let inflation = plan.assumptions.inflation.unwrap_or(0.0);
    let prices = PriceLevel::Constant(inflation);
    let run = prepare_run(&plan, figs.jurisdiction, &figs.figures, &prices).map_err(OpError::Invalid)?;
    Ok(Prepared { run, currency, no_inflation })
}

fn prepare(session: &Session, household: &str, scenario: &str) -> Result<(Figs, Prepared), OpError> {
    let h = session.household(household)?;
    let figs = Figs::load(session, &h.jurisdiction.pack)?;
    let prepared = prepare_in(&h, scenario, &figs, Need::Dates)?;
    Ok((figs, prepared))
}

/// The figures' warnings (what the user's figures files changed, R15), in the shape of every ops result, and the note
/// that inflation is not entered.
fn figures_warnings(figs: &Figs, p: &Prepared) -> Vec<OpWarning> {
    let mut warnings = Words::of_run(figs.jurisdiction, p.run.plan(), p.run.periods()).all(&figs.warnings);
    warnings.extend(p.notes());
    warnings
}

/// A label as ops gives it (#102): `{key, args, text}`, where `text` is the English rendering, each argument as
/// `LabelArg::plain` gives it (dates as ISO `yyyy-mm-dd`).
pub fn label_out(label: &Label) -> Value {
    json!({ "key": label.key, "args": label.args, "text": label.english() })
}

/// `list_milestones`: the dated ages the pack sets for each person, each label as `{key, args, text}`, and the figures'
/// warnings.
pub fn list_milestones(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfScenario { household, scenario } = parse(args)?;
    let (figs, p) = prepare(session, &household, &scenario)?;
    let milestones: Vec<Value> = figs
        .jurisdiction
        .milestones(p.run.plan(), &figs.figures)
        .iter()
        .map(|m| {
            let changes: Vec<Value> =
                m.changes.iter().map(|c| json!({ "when": c.when, "label": label_out(&c.label) })).collect();
            json!({
                "who": m.who, "code": m.code, "when": m.when, "label": label_out(&m.label),
                "citation": m.citation, "changes": changes,
            })
        })
        .collect();
    Ok(with_warnings(json!({ "milestones": milestones }), figures_warnings(&figs, &p)))
}

/// `list_timeline`: every dated entry of the scenario, and each event's span, resolved to months; with the figures'
/// warnings and those preparing the run raised.
pub fn list_timeline(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfScenario { household, scenario } = parse(args)?;
    let (figs, p) = prepare(session, &household, &scenario)?;
    let words = Words::of_run(figs.jurisdiction, p.run.plan(), p.run.periods());
    let timeline = p.run.timeline();
    Ok(json!({
        "start": timeline.start,
        "end": timeline.end,
        "entries": timeline.entries,
        "events": timeline.events,
        "warnings": words.all(figs.warnings.iter().chain(p.run.warnings())).into_iter().chain(p.notes()).collect::<Vec<_>>(),
    }))
}

/// `debt_schedule`: one debt's month-by-month interest, payment and balance, and the month it is cleared, as its own
/// terms give them. Overpayments that events make are not in it: the timeline has the date the plan uses.
pub fn debt_schedule(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfDebt { household, scenario, liability } = parse(args)?;
    let (figs, p) = prepare(session, &household, &scenario)?;
    let debt = p
        .run
        .plan()
        .liabilities
        .iter()
        .find(|l| l.id == liability)
        .ok_or_else(|| OpError::BadArgs(format!("there is no debt with the id {liability:?}")))?;
    let horizon = p.run.periods().last().map_or(p.run.plan().start, |period| period.end);
    let schedule = schedule_of(debt, &[], horizon).map_err(|issue| OpError::Invalid(vec![issue]))?;
    let digits = i32::from(p.currency.minor_digits());
    let months: Vec<Value> = schedule
        .months
        .iter()
        .map(|m| {
            json!({
                "month": m.month,
                "interest": round(m.interest, digits),
                "payment": round(m.payment, digits),
                "balloon": round(m.balloon, digits),
                "balance": round(m.balance, digits),
            })
        })
        .collect();
    // Rule 15: what is left out is said in the result, as a warning the GUI shows, whenever an event would change it.
    let overpaid = p
        .run
        .plan()
        .events
        .iter()
        .any(|e| e.effects.iter().any(|x| matches!(x, Effect::Overpay { liability: l, .. } if *l == debt.id)));
    let mut warnings: Vec<OpWarning> = figures_warnings(&figs, &p);
    if overpaid {
        warnings.push(
            OpWarning::new(
                "debt_schedule_without_overpayments",
                "An event overpays this debt; the schedule shows the debt's own terms, without the overpayment.",
            )
            .with_data(json!({ "debt": debt.id })),
        );
    }
    if let Some(issue) = &schedule.warning {
        warnings.push(OpWarning::new(&issue.code, issue.message.clone()).at(issue.path.clone()));
    }
    Ok(json!({
        "debt": schedule.id,
        "warnings": warnings,
        "currency": p.currency.code(),
        "opening": round(schedule.opening, digits),
        "cleared": schedule.cleared,
        "months": months,
        "overpayments_included": false,
    }))
}

/// The schema of `list_milestones` and `list_timeline`.
pub fn of_scenario_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household", "scenario"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "scenario": {"type": "string", "description": "The scenario's id."}
        }
    })
}
/// The schema of `debt_schedule`.
pub fn debt_schedule_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household", "scenario", "liability"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "scenario": {"type": "string", "description": "The scenario the plan is read in."},
            "liability": {"type": "string", "description": "The debt's id."}
        }
    })
}
