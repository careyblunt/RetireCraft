// Ported from `crates/engine/src/model/stream.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: `Pension` becomes `DefinedBenefit`; boundaries gain the event variants of docs/07 §5.4;
// `GrowthRule::Inflation` gains a floor and a cap (C7); streams gain `character` and `class`.
//
//! Cash-flow streams and the boundaries that date them (docs/07 §5.4). This file also holds how a
//! stream accrues in a period: its overlap with the period and how its amount grows. Boundary
//! resolution is the timeline's (#29).

use serde::{Deserialize, Serialize};

use crate::income::Character;
use crate::model::ids::{DependantId, EventId, LiabilityId, MilestoneCode, PersonId, StreamId};
use crate::model::price_level::PriceCurve;
use crate::time::YearMonth;

/// Whether money comes in or goes out (§5.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StreamDirection {
    /// Money in.
    Income,
    /// Money out.
    Expense,
}

/// Whose age or life a boundary follows (§5.4, §5.9).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Who {
    /// One of the household's planners.
    Person(PersonId),
    /// A dependant (§5.8).
    Dependant(DependantId),
}

/// Which end of an event a boundary is relative to (§5.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventEdge {
    /// The month the event starts.
    Start,
    /// The month the event ends.
    End,
}

/// When something turns on or off (§5.4). Every boundary resolves to a month through the timeline
/// before simulation (§5.9).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StreamBoundary {
    /// The plan's first month.
    PlanStart,
    /// The plan's last month.
    PlanEnd,
    /// A fixed month.
    Date(YearMonth),
    /// The month a person retires (their `PersonPolicy`).
    AtRetirement(PersonId),
    /// The month a person dies (their life expectancy age).
    AtDeath(PersonId),
    /// The month a person or dependant reaches a whole-year age.
    AtAge(Who, u8),
    /// A number of months before a person's death.
    BeforeDeath {
        /// The person.
        who: PersonId,
        /// Months before the death.
        months: u32,
    },
    /// A dated age the pack derives (`Jurisdiction::milestones`).
    Milestone {
        /// The person.
        who: PersonId,
        /// The pack's milestone code.
        code: MilestoneCode,
    },
    /// The month a debt's schedule ends (§5.7).
    DebtCleared(LiabilityId),
    /// A point relative to another event.
    Event {
        /// The event.
        id: EventId,
        /// Its start or its end.
        edge: EventEdge,
        /// Months after (positive) or before (negative) that edge.
        offset_months: i32,
    },
}

/// How an amount grows over time (§5.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub enum GrowthRule {
    /// With the price level. Each period's rate is held between `floor` and `cap` when they are
    /// given (C7), which expresses indexation the law caps or floors.
    Inflation {
        /// The lowest yearly rate applied.
        floor: Option<f64>,
        /// The highest yearly rate applied.
        cap: Option<f64>,
    },
    /// A fixed yearly rate, as a fraction.
    Fixed(f64),
    /// Flat in nominal money.
    #[default]
    None,
}

/// What a stream stands for, where that changes how its amount is read (§5.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StreamKind {
    /// Earnings, spending, other income: the amount is in plan-start money and grows from the
    /// plan start.
    #[default]
    General,
    /// A defined-benefit pension or an annuity: the amount is the first payment, and growth runs
    /// from the stream's start.
    DefinedBenefit,
}

/// Whether spending can be cut by a guardrail (§5.4, §7.9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum SpendingClass {
    /// Never cut.
    #[default]
    Essential,
    /// Cut by a guardrail spending rule.
    Discretionary,
}

/// A dated cash flow: earnings, spending, a pension in payment, other income (§5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CashFlowStream {
    /// Its id, which events refer to.
    pub id: StreamId,
    /// Its name, shown in the cash-flow lines.
    pub name: String,
    /// The person it belongs to; `None` for the household, whose income is taxed in equal shares on
    /// the people alive in each period. A survivor's continuation is taxed on the survivor.
    pub owner: Option<PersonId>,
    /// In or out.
    pub direction: StreamDirection,
    /// The yearly amount; see [`StreamKind`] for the money it is in.
    pub annual_amount: f64,
    /// When it starts.
    pub start: StreamBoundary,
    /// When it ends.
    pub end: StreamBoundary,
    /// How it grows.
    pub growth: GrowthRule,
    /// The share that continues to the household after the owner dies; `None` ends it at `end`.
    pub survivor_percentage: Option<f64>,
    /// What the stream stands for.
    pub kind: StreamKind,
    /// For income: what it is, so the pack can tax it (§6.2). Ignored for expenses. Defined in the
    /// seam PR (#23): eelozano treated all stream income as earnings.
    pub character: Character,
    /// For expenses: whether a guardrail may cut it.
    pub class: SpendingClass,
}

/// The share of the period `[period_start, period_end)` that the window `[window_start,
/// window_end)` covers, which is how much of the period's amount a stream accrues. Zero for an empty period or a window that misses it.
pub fn overlap_fraction(
    period_start: YearMonth,
    period_end: YearMonth,
    window_start: YearMonth,
    window_end: YearMonth,
) -> f64 {
    let period_len = period_start.months_until(period_end);
    if period_len <= 0 {
        return 0.0;
    }
    let overlap_start = period_start.max(window_start);
    let overlap_end = period_end.min(window_end);
    let overlap = overlap_start.months_until(overlap_end).max(0);
    overlap as f64 / period_len as f64
}

/// A period's return, compounded to the share of a year the period covers, so a four-month stub
/// earns four months of growth rather than a full year of it.
///
/// A whole period is returned untouched rather than raised to the power 1: the full-year grid is
/// then exactly the yearly rate. A rate at or below -100% (reachable only as a wild Monte Carlo
/// draw) would leave a non-positive base, whose fractional power is `NaN`; it is read as a total
/// loss.
pub fn compound(rate: f64, fraction: f64) -> f64 {
    if fraction == 1.0 {
        return rate;
    }
    (1.0 + rate).max(0.0).powf(fraction) - 1.0
}

/// How much `rule` grows an amount over `years`, starting `from` years after the plan start.
/// `Inflation` reads the price curve, with each period's yearly rate held between its `floor` and
/// `cap` where they are given (C7).
pub fn growth_factor(rule: GrowthRule, prices: &PriceCurve, from: f64, years: f64) -> f64 {
    match rule {
        GrowthRule::Inflation { floor, cap } => prices.growth_held(from, years, floor, cap),
        GrowthRule::Fixed(rate) => (1.0 + rate).powf(years),
        GrowthRule::None => 1.0,
    }
}

/// The month a stream's `growth` compounds from. A defined-benefit amount is its first payment,
/// so its growth starts there (`resolved_start`), or at the plan start for a benefit already in
/// payment. Every other stream is in plan-start money. A start that could not be resolved falls
/// back to the plan start; the stream itself already warns.
pub fn growth_anchor(kind: StreamKind, resolved_start: Option<YearMonth>, plan_start: YearMonth) -> YearMonth {
    match kind {
        StreamKind::General => plan_start,
        StreamKind::DefinedBenefit => resolved_start.map_or(plan_start, |first_payment| first_payment.max(plan_start)),
    }
}
