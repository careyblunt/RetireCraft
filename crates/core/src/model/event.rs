//! Events: things that happen at a point in the plan, or over a span of it, and change its money
//! (docs/07 §5.9). Issue #29 owns this file and turns events into what the pipeline understands
//! (§7.1 "Before the first period").

use serde::{Deserialize, Serialize};

use crate::debt::Repayment;
use crate::income::Character;
use crate::model::ids::{AccountId, EventId, LiabilityId, PersonId, PropertyId, StreamId};
use crate::model::stream::{GrowthRule, SpendingClass, StreamBoundary, StreamDirection, Who};
use crate::pack_data::PackData;
use crate::property::PropertyUse;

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
    /// Multiplies the contributions to one account, the employer's share included.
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
