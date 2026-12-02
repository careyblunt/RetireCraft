//! Property (docs/07 §5.7). Illiquid: it changes the plan's cash only through a sale or a
//! purchase. Issue #30 owns this file and adds its growth and the sale arithmetic.

use serde::{Deserialize, Serialize};

use crate::model::ids::{PersonId, PropertyId};
use crate::model::stream::GrowthRule;
use crate::pack_data::PackData;
use crate::time::YearMonth;

/// Whether a property is the household's main home (§5.7). The pack decides what that means for
/// tax on a sale.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum PropertyUse {
    /// The main home.
    MainHome,
    /// Any other property.
    Other,
}

/// A property's value on a date (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ValueObservation {
    /// The month.
    pub as_of: YearMonth,
    /// The value.
    pub value: f64,
}

/// A home or other property: a fact (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Property {
    /// Its id.
    pub id: PropertyId,
    /// Its name.
    pub name: String,
    /// Main home or other.
    pub usage: PropertyUse,
    /// Owners' shares, summing to 1.
    pub owners: Vec<(PersonId, f64)>,
    /// Values over time.
    pub observations: Vec<ValueObservation>,
    /// Needed only to tax the sale of a property that isn't the main home.
    pub cost_basis: Option<f64>,
    /// How its value grows: inflation (the default), fixed or none.
    pub growth: GrowthRule,
    /// Empty at 1.0.
    pub pack: PackData,
}

// The growth and sale arithmetic below is new in this crate (#30). eelozano has no property; it
// follows docs/07 §5.7.

use crate::debt::{DebtObservation, Liability, LiabilityKind, RateStep};
use crate::grid::Period;
use crate::juris::PropertySale;
use crate::model::event::{Overpayment, PlannedLoan, PlannedProperty};
use crate::model::ids::LiabilityId;
use crate::model::price_level::PriceCurve;
use crate::model::stream::growth_factor;

impl Property {
    /// The latest value observation, from which the value grows.
    pub fn latest(&self) -> Option<&ValueObservation> {
        self.observations.iter().max_by_key(|o| o.as_of)
    }
}

/// The value of `p` at the start of `month`: its latest observation grown by its own rule (§5.7).
/// It is the same on every Monte Carlo path (property returns are not drawn at 1.0). An
/// observation dated before `plan_start` is read as the value at `plan_start`, since price curves
/// start there; a month before the observation gives the observed value. No observation is worth
/// nothing.
pub fn property_value_at(p: &Property, month: YearMonth, plan_start: YearMonth, prices: &PriceCurve) -> f64 {
    let Some(obs) = p.latest() else {
        return 0.0;
    };
    let from_month = obs.as_of.max(plan_start);
    if month <= from_month {
        return obs.value;
    }
    let from = plan_start.months_until(from_month) as f64 / 12.0;
    let years = from_month.months_until(month) as f64 / 12.0;
    obs.value * growth_factor(p.growth, prices, from, years)
}

/// The value of `p` at the end of each period.
pub fn property_values(p: &Property, periods: &[Period], plan_start: YearMonth, prices: &PriceCurve) -> Vec<f64> {
    periods.iter().map(|period| property_value_at(p, period.end, plan_start, prices)).collect()
}

/// The debts secured on `property`, in the order given.
pub fn secured_on<'a>(property: &PropertyId, liabilities: &'a [Liability]) -> Vec<&'a Liability> {
    liabilities.iter().filter(|l| l.secured_on.as_ref() == Some(property)).collect()
}

/// What selling a share of a property comes to (§5.7).
#[derive(Clone, Debug, PartialEq)]
pub struct SaleOutcome {
    /// What the pack taxes (§6.1): the share sold, its value and the costs.
    pub sale: PropertySale,
    /// The debt repaid from the sale, by debt.
    pub debt_repaid: Vec<(LiabilityId, f64)>,
    /// What lands in the proceeds account: value × share − costs − debt repaid. Negative when the
    /// sale does not cover the debt; the pipeline then takes the shortfall through settle.
    pub net_proceeds: f64,
}

/// The overpayments that clear the debt secured on a property sold in `month`, to give to
/// [`crate::debt::debt_schedule`]: the whole debt when all of the property is sold
/// (`ClearInFull`), the sold share of its balance otherwise. `balance_at` gives a debt's balance
/// at the start of the month.
pub fn sale_overpayments(
    share: f64,
    secured: &[&Liability],
    balance_at: impl Fn(&LiabilityId) -> f64,
) -> Vec<(LiabilityId, Overpayment)> {
    secured
        .iter()
        .map(|l| {
            let what = if share >= 1.0 {
                Overpayment::ClearInFull
            } else {
                Overpayment::Fixed(balance_at(&l.id) * share.max(0.0))
            };
            (l.id.clone(), what)
        })
        .collect()
}

/// The sale of `share` of `p` in `month` for `costs`. `debt_repaid` is what the secured debts'
/// schedules paid off that month (`DebtSchedule::overpaid_in`). The sale is value × share, so a
/// partial sale of a jointly valued property is the same arithmetic.
pub fn sale_outcome(
    p: &Property,
    share: f64,
    costs: f64,
    month: YearMonth,
    plan_start: YearMonth,
    prices: &PriceCurve,
    debt_repaid: Vec<(LiabilityId, f64)>,
) -> SaleOutcome {
    let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
    let proceeds = property_value_at(p, month, plan_start, prices) * share;
    let repaid: f64 = debt_repaid.iter().map(|(_, a)| a).sum();
    SaleOutcome {
        sale: PropertySale {
            property: p.id.clone(),
            usage: p.usage,
            owners: p.owners.clone(),
            share,
            proceeds,
            costs,
            cost_basis: p.cost_basis,
            pack: p.pack.clone(),
        },
        net_proceeds: proceeds - costs - repaid,
        debt_repaid,
    }
}

/// What buying a property does (§5.7).
#[derive(Clone, Debug, PartialEq)]
pub struct Purchase {
    /// The new property, worth the price from `month`. Its cost basis is the price plus costs,
    /// which the pack uses if it taxes a later sale.
    pub property: Property,
    /// The loan that starts with it, secured on it, owned as the property is.
    pub loan: Option<Liability>,
    /// What leaves the paying account: price + costs − the amount borrowed.
    pub cash_out: f64,
}

/// The purchase of `planned` for `price` and `costs` in `month`, with `loan` if one starts with it.
pub fn purchase(
    planned: &PlannedProperty,
    price: f64,
    costs: f64,
    month: YearMonth,
    loan: Option<&PlannedLoan>,
) -> Purchase {
    let property = Property {
        id: planned.id.clone(),
        name: planned.name.clone(),
        usage: planned.usage,
        owners: planned.owners.clone(),
        observations: vec![ValueObservation { as_of: month, value: price }],
        cost_basis: Some(price + costs),
        growth: planned.growth,
        pack: planned.pack.clone(),
    };
    let liability = loan.map(|l| Liability {
        id: l.id.clone(),
        name: l.name.clone(),
        kind: LiabilityKind::Mortgage,
        owners: planned.owners.clone(),
        observations: vec![DebtObservation { as_of: month, balance: l.amount }],
        rate: vec![RateStep { from: month, annual_rate: l.annual_rate }],
        repayment: l.repayment.clone(),
        secured_on: Some(planned.id.clone()),
    });
    let borrowed = loan.map_or(0.0, |l| l.amount);
    Purchase { property, loan: liability, cash_out: price + costs - borrowed }
}
