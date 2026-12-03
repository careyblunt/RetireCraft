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
    /// Its pack facts, checked against the pack's `property_schema` (§5.6, #104). Optional on
    /// disk: a file written before #104 has none, which reads as empty.
    #[serde(default)]
    pub pack: PackData,
}

// The growth and sale arithmetic below is new in this crate (#30). eelozano has no property; it
// follows docs/07 §5.7.

use crate::debt::{DebtObservation, DebtPayoff, Liability, LiabilityKind, RateStep};
use crate::grid::Period;
use crate::issue::Issue;
use crate::juris::PropertySale;
use crate::model::event::{PlannedLoan, PlannedProperty};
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
/// observation dated before `plan_start` grows from its own date under `Fixed` and `None`, as a
/// debt amortises from its own date. `Inflation` has no price data before the plan start, so it
/// grows from `plan_start` (a stated limitation: the value is then the plan-start value). A month
/// before the observation gives the observed value. No observation is worth nothing.
pub fn property_value_at(p: &Property, month: YearMonth, plan_start: YearMonth, prices: &PriceCurve) -> f64 {
    let Some(obs) = p.latest() else {
        return 0.0;
    };
    let from_month = match p.growth {
        GrowthRule::Inflation { .. } => obs.as_of.max(plan_start),
        GrowthRule::Fixed(_) | GrowthRule::None => obs.as_of,
    };
    if month <= from_month {
        return obs.value;
    }
    let from = plan_start.months_until(from_month).max(0) as f64 / 12.0;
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

/// The payoffs that repay the debt secured on a property sold in some month, to give to
/// [`crate::debt::debt_schedule`] dated that month: the whole debt when all of the property is
/// sold (`ClearInFull`), the sold share of the balance as the schedule then stands otherwise
/// (`ShareOfBalance`), so the schedule works the amount out itself and two part sales never repay
/// more than the debt.
pub fn sale_payoffs(share: f64, secured: &[&Liability]) -> Vec<(LiabilityId, DebtPayoff)> {
    let what = if share >= 1.0 { DebtPayoff::ClearInFull } else { DebtPayoff::ShareOfBalance(share) };
    secured.iter().map(|l| (l.id.clone(), what)).collect()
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
///
/// # Errors
/// An [`Issue`] (`purchase_loan_exceeds_cost`) when the loan is larger than price plus costs:
/// that would pay cash out of the purchase, which is equity release, not modelled (§5.7). A price,
/// costs or loan that is negative or not finite is refused too (`purchase_amount_invalid`).
pub fn purchase(
    planned: &PlannedProperty,
    price: f64,
    costs: f64,
    month: YearMonth,
    loan: Option<&PlannedLoan>,
) -> Result<Purchase, Issue> {
    let at = format!("properties.{}", planned.id);
    let amounts = [price, costs, loan.map_or(0.0, |l| l.amount)];
    if amounts.iter().any(|a| !a.is_finite() || *a < 0.0) {
        return Err(Issue {
            code: "purchase_amount_invalid".to_string(),
            path: at,
            message: "A price, costs and loan must be zero or more".to_string(),
            citation: None,
        });
    }
    if amounts[2] > price + costs {
        return Err(Issue {
            code: "purchase_loan_exceeds_cost".to_string(),
            path: at,
            message: "A loan cannot be larger than the price and costs; borrowing against a home is not modelled"
                .to_string(),
            citation: None,
        });
    }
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
    Ok(Purchase { property, loan: liability, cash_out: price + costs - borrowed })
}
