//! Debts (docs/07 §5.7). The schedule is worked out, not typed, once before simulation, because it
//! does not depend on returns. Issue #30 owns this file and adds the schedule.

use serde::{Deserialize, Serialize};

use crate::model::ids::{LiabilityId, PersonId, PropertyId};
use crate::time::YearMonth;

/// What a debt is (§5.7).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum LiabilityKind {
    /// Secured on a home.
    Mortgage,
    /// A loan.
    Loan,
    /// Anything else.
    Other,
}

/// A debt's balance on a date (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DebtObservation {
    /// The month.
    pub as_of: YearMonth,
    /// The balance owed.
    pub balance: f64,
}

/// An interest rate from a month on (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RateStep {
    /// The month it applies from.
    pub from: YearMonth,
    /// The yearly rate, as a fraction.
    pub annual_rate: f64,
}

/// How a debt is repaid (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Repayment {
    /// A fixed monthly payment; the schedule gives the cleared date.
    Payment {
        /// The monthly payment.
        monthly: f64,
    },
    /// Cleared by a date; the schedule gives the payment.
    Term {
        /// The month it is cleared.
        ends: YearMonth,
    },
    /// Interest only, with the balance due in full at `ends`.
    InterestOnly {
        /// The month the balance falls due.
        ends: YearMonth,
    },
}

/// A mortgage or loan: a fact (§5.7). Unlike an account, it may be jointly owned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Liability {
    /// Its id.
    pub id: LiabilityId,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: LiabilityKind,
    /// Owners' shares, summing to 1.
    pub owners: Vec<(PersonId, f64)>,
    /// Balances over time.
    pub observations: Vec<DebtObservation>,
    /// Interest rates; the first applies from `as_of`.
    pub rate: Vec<RateStep>,
    /// How it is repaid.
    pub repayment: Repayment,
    /// The property it is secured on, cleared from that property's sale.
    pub secured_on: Option<PropertyId>,
}
