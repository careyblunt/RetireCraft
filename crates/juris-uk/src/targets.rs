//! The UK fill targets (uk.md §19; docs/07 §7.4): their ids and labels, and the level each one
//! sets on a person's taxable non-savings, non-dividend income, where pension withdrawals land.

use retirecraft_core::model::drawdown::{DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::policy::ConversionRule;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_core::{PersonId, TargetId, TargetScope, TargetSpec, YearMonth};

/// Income up to the personal allowance, after any taper and any Marriage Allowance given up.
pub const PERSONAL_ALLOWANCE: &str = "uk.personal_allowance";
/// The top of the basic-rate band: the rest of the UK's basic rate limit, or the Scottish basic
/// band for a Scottish taxpayer.
pub const BASIC_RATE_TOP: &str = "uk.basic_rate_top";
/// The top of the higher-rate band: where the additional rate (rest of the UK) or the top rate
/// (Scotland) starts.
pub const HIGHER_RATE_TOP: &str = "uk.higher_rate_top";
/// Adjusted net income of £100,000, where the personal allowance taper starts.
pub const TAPER_START: &str = "uk.taper_start";
/// The tax-free cash left: draw only what comes out tax-free (uk.md §3.4).
pub const TAX_FREE_ONLY: &str = "uk.tax_free_only";
/// The top of the Scottish basic-rate band, where the intermediate rate starts.
pub const SCOTTISH_BASIC_TOP: &str = "uk.scottish_basic_top";
/// The top of the Scottish intermediate-rate band, where the Scottish higher rate starts.
pub const SCOTTISH_INTERMEDIATE_TOP: &str = "uk.scottish_intermediate_top";
/// The UK basic rate limit, which governs savings, dividends and gains for every taxpayer.
pub const UK_BASIC_RATE_LIMIT: &str = "uk.uk_basic_rate_limit";
/// The top of the Scottish higher-rate band, where the advanced rate starts.
pub const SCOTTISH_HIGHER_TOP: &str = "uk.scottish_higher_top";

/// Every target, each belonging to a person (uk.md §19: `TargetSpec` per person).
pub fn specs() -> Vec<TargetSpec> {
    let target = |id: &str, label_key| TargetSpec { id: id.to_owned(), scope: TargetScope::Person, label_key };
    vec![
        target(PERSONAL_ALLOWANCE, "Personal allowance"),
        target(BASIC_RATE_TOP, "Top of the basic-rate band"),
        target(HIGHER_RATE_TOP, "Top of the higher-rate band"),
        target(TAPER_START, "Where the personal allowance starts to be withdrawn"),
        target(TAX_FREE_ONLY, "Tax-free cash only"),
        target(SCOTTISH_BASIC_TOP, "Top of the Scottish basic-rate band"),
        target(SCOTTISH_INTERMEDIATE_TOP, "Top of the Scottish intermediate-rate band"),
        target(UK_BASIC_RATE_LIMIT, "UK basic rate limit"),
        target(SCOTTISH_HIGHER_TOP, "Top of the Scottish higher-rate band"),
    ]
}

/// What a target measures a person's NSND income against (uk.md §19).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    /// The personal allowance itself.
    Allowance,
    /// The personal allowance plus this limit on taxable income, which relief-at-source
    /// contributions extend (§5.2).
    AboveAllowance(f64),
    /// The personal allowance plus this limit on taxable income, which relief-at-source
    /// contributions don't extend: the UK basic rate limit for a Scottish taxpayer (§5.2, §9 Q5).
    AboveAllowanceNotExtended(f64),
    /// Adjusted net income of this amount (§2.5).
    AdjustedNetIncome(f64),
}

/// Whether `target` is one of the Scottish targets (uk.md §19), which mean something only for a
/// Scottish taxpayer.
pub fn is_scottish(target: &str) -> bool {
    matches!(target, SCOTTISH_BASIC_TOP | SCOTTISH_INTERMEDIATE_TOP | SCOTTISH_HIGHER_TOP)
}

/// The rest-of-UK target a Scottish target holds at in a period when the person is not a Scottish
/// taxpayer (uk.md §19, Orchestrator ruling on #122): the Scottish basic band's top at the top of
/// the basic-rate band, the Scottish higher band's top at the top of the higher-rate band. The
/// Scottish intermediate band has no rest-of-UK counterpart, so it has none and the target is
/// paused for the period. `None` for any other target.
pub fn rest_of_uk_equivalent(target: &str) -> Option<Option<&'static str>> {
    match target {
        SCOTTISH_BASIC_TOP => Some(Some(BASIC_RATE_TOP)),
        SCOTTISH_HIGHER_TOP => Some(Some(HIGHER_RATE_TOP)),
        SCOTTISH_INTERMEDIATE_TOP => Some(None),
        _ => None,
    }
}

/// A drawdown phase or conversion of the plan that fills a Scottish target, and the months it
/// may be in force: `[from, until)`, each end `None` where the boundary is resolved only by the
/// core's timeline, which the pack then treats as open.
#[derive(Clone, Debug, PartialEq)]
pub struct ScottishFill {
    /// The target.
    pub target: TargetId,
    /// Whose target.
    pub person: Option<PersonId>,
    /// The first month it may be in force.
    pub from: Option<YearMonth>,
    /// The month after the last it may be in force.
    pub until: Option<YearMonth>,
}

impl ScottishFill {
    /// Whether it may be in force in some month of `[start, end)`.
    pub fn overlaps(&self, start: YearMonth, end: YearMonth) -> bool {
        self.from.is_none_or(|f| f < end) && self.until.is_none_or(|u| u > start)
    }
}

/// A month a boundary falls in, where the pack can tell without the timeline.
fn known(plan: &Plan, boundary: &StreamBoundary) -> Option<YearMonth> {
    match boundary {
        StreamBoundary::PlanStart => Some(plan.start),
        StreamBoundary::Date(month) => Some(*month),
        _ => None,
    }
}

/// Every phase and conversion of `plan` that fills a Scottish target.
pub fn scottish_fills(plan: &Plan) -> Vec<ScottishFill> {
    let mut out = Vec::new();
    if let DrawdownPolicy::Phased(phases) = &plan.drawdown {
        let start = |p: &DrawdownPhase| match &p.start {
            PhaseStart::Boundary(b) => known(plan, b),
            PhaseStart::AccessOpens(_) => None,
        };
        for (i, phase) in phases.iter().enumerate() {
            let PhaseRule::FillTarget { target, person } = &phase.rule else { continue };
            if is_scottish(target) {
                out.push(ScottishFill {
                    target: target.clone(),
                    person: person.clone(),
                    from: start(phase),
                    until: phases.get(i + 1).and_then(start),
                });
            }
        }
    }
    for c in &plan.conversions {
        let ConversionRule::FillTarget { target, person } = &c.rule else { continue };
        if is_scottish(target) {
            out.push(ScottishFill {
                target: target.clone(),
                person: person.clone(),
                from: known(plan, &c.start),
                // The conversion runs in the period holding its end, inclusive.
                until: known(plan, &c.end).map(|m| m.add_months(1)),
            });
        }
    }
    out
}
