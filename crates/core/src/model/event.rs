//! Events: things that happen at a point in the plan, or over a span of it, and change its money
//! (docs/07 §5.9). Issue #29 owns this file and turns events into what the pipeline understands
//! (§7.1 "Before the first period").

use serde::{Deserialize, Serialize};

use std::collections::BTreeSet;

use crate::debt::Repayment;
use crate::income::Character;
use crate::issue::{Issue, Warning};
use crate::model::ids::{AccountId, EventId, LiabilityId, PersonId, PropertyId, StreamId};
use crate::model::plan::Plan;
use crate::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use crate::pack_data::PackData;
use crate::property::PropertyUse;
use crate::time::YearMonth;
use crate::timeline::{Timeline, raw_spans};

/// Grouping and icon only; no behaviour depends on it (§5.9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventCategory {
    /// Education.
    Education,
    /// Care.
    Care,
    /// Work.
    Work,
    /// Home.
    Home,
    /// Debt.
    Debt,
    /// A gift.
    Gift,
    /// An inheritance.
    Inheritance,
    /// Anything else.
    Other,
}

/// How an event ends (§5.9). An event with no end is a single moment.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventEnd {
    /// At a boundary.
    Until(StreamBoundary),
    /// After a number of months.
    For {
        /// The months it lasts.
        months: u32,
    },
}

/// How much of a debt an overpayment pays (§5.9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Overpayment {
    /// A fixed amount.
    Fixed(f64),
    /// The whole balance.
    ClearInFull,
}

/// A property a planned purchase creates (§5.9). Defined in the seam PR (#23); its value at
/// purchase is the price.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlannedProperty {
    /// The new property's id.
    pub id: PropertyId,
    /// Its name.
    pub name: String,
    /// Main home or other.
    pub usage: PropertyUse,
    /// Owners' shares, summing to 1.
    pub owners: Vec<(PersonId, f64)>,
    /// How its value grows.
    pub growth: GrowthRule,
    /// Its pack facts, as on a `Property`.
    pub pack: PackData,
}

/// A loan a planned purchase starts (§5.9). Defined in the seam PR (#23).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlannedLoan {
    /// The new debt's id.
    pub id: LiabilityId,
    /// Its name.
    pub name: String,
    /// The amount borrowed.
    pub amount: f64,
    /// The yearly interest rate, as a fraction.
    pub annual_rate: f64,
    /// How it is repaid.
    pub repayment: Repayment,
}

/// What an event does to the plan's money (§5.9).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Effect {
    /// Income or spending for the event's span.
    Flow {
        /// In or out.
        direction: StreamDirection,
        /// The yearly amount, in plan-start money.
        annual_amount: f64,
        /// How it grows.
        growth: GrowthRule,
        /// For spending: whether a guardrail may cut it.
        class: SpendingClass,
        /// For income: what it is.
        character: Character,
        /// Who pays or receives it outside the household.
        counterparty: Option<Who>,
    },
    /// One amount at the event's start.
    LumpSum {
        /// In or out.
        direction: StreamDirection,
        /// The amount.
        amount: f64,
        /// In today's money, raised with prices to the date.
        real: bool,
        /// For money in: what it is.
        character: Character,
        /// The account it lands in or leaves; for money in, a `Cash` or `Taxable` account.
        account: Option<AccountId>,
        /// Who pays or receives it outside the household.
        counterparty: Option<Who>,
    },
    /// Multiplies a stream for the span; 0 stops it.
    ScaleStream {
        /// The stream.
        stream: StreamId,
        /// The factor.
        factor: f64,
    },
    /// Multiplies the member's own contributions to one account: a flat amount, or a percentage-of-earnings
    /// rate applied to the salary after any `ScaleStream`. The employer's share is not scaled: it follows the
    /// salary, and a match follows what the member pays. 0 pauses the member's contributions and the match
    /// (#50).
    ScaleContribution {
        /// The account.
        account: AccountId,
        /// The factor.
        factor: f64,
    },
    /// Pays off part or all of a debt early.
    Overpay {
        /// The debt.
        liability: LiabilityId,
        /// How much.
        amount: Overpayment,
        /// The account it is paid from; `None` for the drawdown order.
        from: Option<AccountId>,
    },
    /// Sells all or part of a property.
    SellProperty {
        /// The property.
        property: PropertyId,
        /// The share sold, 0 to 1.
        share: f64,
        /// Selling costs.
        costs: f64,
        /// The account the proceeds land in.
        proceeds_to: AccountId,
    },
    /// Buys a property.
    BuyProperty {
        /// The property bought.
        property: PlannedProperty,
        /// The price.
        price: f64,
        /// Buying costs, purchase taxes included.
        costs: f64,
        /// The account it is paid from; `None` for the drawdown order.
        from: Option<AccountId>,
        /// A loan that starts with it.
        loan: Option<PlannedLoan>,
    },
}

/// An event (§5.9). It is its dates and its effects.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// Its id.
    pub id: EventId,
    /// Its name.
    pub name: String,
    /// Grouping and icon only.
    pub category: EventCategory,
    /// The person or dependant it is about. A `Flow`'s income is taxed on that person; when it is
    /// not a person, in equal shares on the people alive in each period.
    pub about: Option<Who>,
    /// When it starts.
    pub start: StreamBoundary,
    /// When it ends; `None` for a single moment.
    pub end: Option<EventEnd>,
    /// What it does.
    pub effects: Vec<Effect>,
    /// A note.
    pub note: String,
}

/// A scenario's change to a shared event (§5.9). Anything else is done by detaching the event.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EventOverride {
    /// Switches it on or off.
    pub enabled: Option<bool>,
    /// Moves its start.
    pub start: Option<StreamBoundary>,
    /// Changes its end.
    pub end: Option<EventEnd>,
    /// Multiplies the amounts of its `Flow` and `LumpSum` effects.
    pub scale: Option<f64>,
}

/// A `Flow` effect turned into a stream (§7.1 "Before the first period"). The stream is dated
/// with `Date` boundaries and has the id `"<event id>.<effect index>"`.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LoweredFlow {
    /// The event it came from.
    pub event: EventId,
    /// Who pays or receives it outside the household; a stream has no place for it.
    pub counterparty: Option<Who>,
    /// The stream.
    pub stream: CashFlowStream,
}

/// A dated factor on one stream, from a `ScaleStream` effect. Factors on the same stream that
/// overlap multiply.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct StreamFactor {
    /// The event it came from.
    pub event: EventId,
    /// The stream.
    pub stream: StreamId,
    /// The first month it applies.
    pub from: YearMonth,
    /// The month after the last; `None` from `from` onwards.
    pub until: Option<YearMonth>,
    /// The factor.
    pub factor: f64,
}

/// A dated factor on the contributions to one account, from a `ScaleContribution` effect. Factors
/// on the same account that overlap multiply.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ContributionFactor {
    /// The event it came from.
    pub event: EventId,
    /// The account.
    pub account: AccountId,
    /// The first month it applies.
    pub from: YearMonth,
    /// The month after the last; `None` from `from` onwards.
    pub until: Option<YearMonth>,
    /// The factor.
    pub factor: f64,
}

/// What a one-time item does. The fields are those of the `Effect` it came from.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum OneTimeEffect {
    /// A lump sum, in or out.
    LumpSum {
        /// In or out.
        direction: StreamDirection,
        /// The amount.
        amount: f64,
        /// In today's money, raised with prices to the date.
        real: bool,
        /// For money in: what it is.
        character: Character,
        /// The account it lands in or leaves.
        account: Option<AccountId>,
        /// Who pays or receives it outside the household.
        counterparty: Option<Who>,
    },
    /// A debt overpayment.
    Overpay {
        /// The debt.
        liability: LiabilityId,
        /// How much.
        amount: Overpayment,
        /// The account it is paid from.
        from: Option<AccountId>,
    },
    /// A property sale.
    SellProperty {
        /// The property.
        property: PropertyId,
        /// The share sold.
        share: f64,
        /// Selling costs.
        costs: f64,
        /// The account the proceeds land in.
        proceeds_to: AccountId,
    },
    /// A property purchase.
    BuyProperty {
        /// The property bought.
        property: PlannedProperty,
        /// The price.
        price: f64,
        /// Buying costs.
        costs: f64,
        /// The account it is paid from.
        from: Option<AccountId>,
        /// A loan that starts with it.
        loan: Option<PlannedLoan>,
    },
}

/// A dated one-time item: what happens at an event's start, in the month it falls in.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OneTimeItem {
    /// The event it came from.
    pub event: EventId,
    /// The month it happens.
    pub when: YearMonth,
    /// What happens.
    pub effect: OneTimeEffect,
}

/// What the events of a plan become before the first period (§7.1): streams, dated factors on
/// streams and contributions, and one-time items. The pipeline (#32) reads these and no longer
/// sees an event.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct LoweredEvents {
    /// The streams the `Flow` effects make, in the order of the events.
    pub flows: Vec<LoweredFlow>,
    /// The factors on streams, in the order of the events.
    pub stream_factors: Vec<StreamFactor>,
    /// The factors on contributions, in the order of the events.
    pub contribution_factors: Vec<ContributionFactor>,
    /// The one-time items, in date order, and in the order of the events within a month.
    pub items: Vec<OneTimeItem>,
    /// `event_effects_before_plan_start`: an event that began before the plan, whose one-time
    /// effects are therefore not repeated.
    pub warnings: Vec<Warning>,
}

/// Turns each event of `plan` into what the pipeline understands (§7.1): a `Flow` into a stream,
/// a scaling into a dated factor, the rest into one-time items at the event's start. `timeline` is
/// the one [`crate::timeline::resolve_timeline`] gave for `plan`. An event the timeline left out
/// gives nothing. Amounts are used as given: `compose` has already applied a scenario's `scale`.
///
/// An event that began before the plan did has already paid its one-time effects: the balances
/// the plan starts from include them, so they are not repeated; its `Flow` and scaling still apply
/// from the plan's start. The warning `event_effects_before_plan_start` names the event, so the
/// user can check the household's facts hold what it did (a sale, a purchase, a loan).
///
/// An `Issue` is returned for a `Flow` on an event with no end (validation catches it earlier) or
/// a timeline that does not match the plan.
pub fn lower_events(plan: &Plan, timeline: &Timeline) -> Result<LoweredEvents, Vec<Issue>> {
    let raws = raw_spans(plan, timeline)?;
    let mut out = LoweredEvents::default();
    let mut issues = Vec::new();
    let mut seen = BTreeSet::new();
    for ((idx, event), raw) in plan.events.iter().enumerate().zip(&raws) {
        let (Some(span), Some(raw)) = (timeline.events.get(&event.id), raw) else { continue };
        if !seen.insert(event.id.as_str()) {
            continue;
        }
        let happens_in_plan = raw.start >= timeline.start;
        let one_time = |e: &Effect| {
            matches!(
                e,
                Effect::LumpSum { .. }
                    | Effect::Overpay { .. }
                    | Effect::SellProperty { .. }
                    | Effect::BuyProperty { .. }
            )
        };
        if !happens_in_plan && event.effects.iter().any(one_time) {
            out.warnings.push(Warning {
                code: "event_effects_before_plan_start",
                period: None,
                person: None,
                account: None,
                data: serde_json::json!({ "event": event.id, "name": event.name }),
            });
        }
        let item = |effect: OneTimeEffect| OneTimeItem { event: event.id.clone(), when: span.start, effect };
        for (j, effect) in event.effects.iter().enumerate() {
            match effect {
                Effect::Flow { direction, annual_amount, growth, class, character, counterparty } => {
                    let Some(stop) = span.end else {
                        issues.push(Issue {
                            code: "flow_without_end".to_string(),
                            path: format!("events[{idx}].effects[{j}]"),
                            message: "A flow needs an event that has an end.".to_string(),
                            citation: None,
                        });
                        continue;
                    };
                    let owner = match &event.about {
                        Some(Who::Person(id)) => Some(id.clone()),
                        _ => None,
                    };
                    out.flows.push(LoweredFlow {
                        event: event.id.clone(),
                        counterparty: counterparty.clone(),
                        stream: CashFlowStream {
                            id: format!("{}.{j}", event.id),
                            name: event.name.clone(),
                            owner,
                            direction: *direction,
                            annual_amount: *annual_amount,
                            start: StreamBoundary::Date(span.start),
                            end: StreamBoundary::Date(stop),
                            growth: *growth,
                            survivor_percentage: None,
                            kind: StreamKind::General,
                            character: character.clone(),
                            class: *class,
                        },
                    });
                }
                Effect::ScaleStream { stream, factor } => out.stream_factors.push(StreamFactor {
                    event: event.id.clone(),
                    stream: stream.clone(),
                    from: span.start,
                    until: span.end,
                    factor: *factor,
                }),
                Effect::ScaleContribution { account, factor } => out.contribution_factors.push(ContributionFactor {
                    event: event.id.clone(),
                    account: account.clone(),
                    from: span.start,
                    until: span.end,
                    factor: *factor,
                }),
                _ if !happens_in_plan => {}
                Effect::LumpSum { direction, amount, real, character, account, counterparty } => {
                    out.items.push(item(OneTimeEffect::LumpSum {
                        direction: *direction,
                        amount: *amount,
                        real: *real,
                        character: character.clone(),
                        account: account.clone(),
                        counterparty: counterparty.clone(),
                    }))
                }
                Effect::Overpay { liability, amount, from } => out.items.push(item(OneTimeEffect::Overpay {
                    liability: liability.clone(),
                    amount: *amount,
                    from: from.clone(),
                })),
                Effect::SellProperty { property, share, costs, proceeds_to } => {
                    out.items.push(item(OneTimeEffect::SellProperty {
                        property: property.clone(),
                        share: *share,
                        costs: *costs,
                        proceeds_to: proceeds_to.clone(),
                    }))
                }
                Effect::BuyProperty { property, price, costs, from, loan } => {
                    out.items.push(item(OneTimeEffect::BuyProperty {
                        property: property.clone(),
                        price: *price,
                        costs: *costs,
                        from: from.clone(),
                        loan: loan.clone(),
                    }))
                }
            }
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    out.items.sort_by_key(|i| i.when);
    Ok(out)
}
