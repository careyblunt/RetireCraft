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

// The schedule below is new in this crate (#30). eelozano has no debts; it follows docs/07 §5.7.

use std::collections::BTreeMap;

use crate::grid::Period;
use crate::issue::Issue;
use crate::model::event::Overpayment;

/// The most months a schedule runs: 150 fiscal years, the grid's own limit. A payment that never
/// covers its interest stops here with no cleared month.
pub const MAX_SCHEDULE_MONTHS: usize = 150 * 12;

/// A balance this small is taken as cleared, so float residue cannot leave a debt that never ends.
const CLEARED: f64 = 1e-6;

/// One month of a debt's schedule (§5.7). A month's interest is the opening balance times the
/// yearly rate over twelve; the regular payment, then any overpayment, come off after it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DebtMonth {
    /// The month.
    pub month: YearMonth,
    /// Interest charged.
    pub interest: f64,
    /// The regular payment, interest included. For an interest-only debt it is the interest.
    pub payment: f64,
    /// What an overpayment event paid off this month, after the regular payment.
    pub overpayment: f64,
    /// An interest-only balance falling due in full this month; zero otherwise.
    pub balloon: f64,
    /// The balance at the end of the month.
    pub balance: f64,
}

/// A debt's month-by-month schedule (§5.7), independent of returns, so it is worked out once
/// before simulation.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DebtSchedule {
    /// The debt.
    pub id: LiabilityId,
    /// The first month of the schedule: the latest observation's month. The observed balance is
    /// the balance at the start of that month, and the first payment is that month's.
    pub start: YearMonth,
    /// The balance at `start`.
    pub opening: f64,
    /// One entry per month from `start`, up to and including the month the debt is cleared.
    pub months: Vec<DebtMonth>,
    /// The month the balance reaches zero; `None` if the payment never clears it.
    pub cleared: Option<YearMonth>,
}

/// A schedule's figures summed over one period.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct DebtPeriod {
    /// Interest charged.
    pub interest: f64,
    /// Regular payments.
    pub payment: f64,
    /// Overpayments.
    pub overpayment: f64,
    /// An interest-only balance that fell due.
    pub balloon: f64,
    /// The balance at the period's end.
    pub closing_balance: f64,
    /// Whether the debt was cleared in the period.
    pub cleared: bool,
}

impl DebtSchedule {
    /// The balance at the start of `month`.
    pub fn balance_at(&self, month: YearMonth) -> f64 {
        if month <= self.start {
            return self.opening;
        }
        let done = usize::try_from(self.start.months_until(month)).unwrap_or(usize::MAX);
        // `done` months have been paid by the start of `month`, so the last is entry `done - 1`.
        match done.checked_sub(1).and_then(|i| self.months.get(i)) {
            Some(m) => m.balance,
            None => self.months.last().map_or(self.opening, |m| m.balance),
        }
    }

    /// What the schedule's overpayments paid off in `month`.
    pub fn overpaid_in(&self, month: YearMonth) -> f64 {
        self.months.iter().find(|m| m.month == month).map_or(0.0, |m| m.overpayment)
    }

    /// The figures summed over `period`, with the balance at its end.
    pub fn period(&self, period: &Period) -> DebtPeriod {
        let mut out = DebtPeriod { closing_balance: self.balance_at(period.end), ..DebtPeriod::default() };
        for m in self.months.iter().filter(|m| period.contains(m.month)) {
            out.interest += m.interest;
            out.payment += m.payment;
            out.overpayment += m.overpayment;
            out.balloon += m.balloon;
        }
        out.cleared = self.cleared.is_some_and(|c| period.contains(c));
        out
    }
}

fn issue(code: &str, id: &LiabilityId, message: &str) -> Issue {
    Issue { code: code.to_string(), path: format!("liabilities.{id}"), message: message.to_string(), citation: None }
}

/// The yearly rate in force in `month`: the last step that has begun, or the first step before any
/// has (the first applies from the observation, §5.7). No steps means no interest.
fn annual_rate_at(steps: &[RateStep], month: YearMonth) -> f64 {
    let mut sorted: Vec<&RateStep> = steps.iter().collect();
    sorted.sort_by_key(|s| s.from);
    let rate = sorted.iter().rev().find(|s| s.from <= month).or_else(|| sorted.first()).map_or(0.0, |s| s.annual_rate);
    if rate.is_finite() { rate.max(0.0) } else { 0.0 }
}

/// The level payment that clears `balance` in `n` payments at monthly rate `r`.
fn annuity(balance: f64, r: f64, n: i64) -> f64 {
    if n <= 0 {
        return balance;
    }
    if r == 0.0 {
        return balance / n as f64;
    }
    balance * r / (1.0 - (1.0 + r).powf(-(n as f64)))
}

/// Works out a debt's schedule from its latest observation, its rate steps and its repayment, and
/// applies `overpayments` (a month and an amount each) after that month's regular payment (§5.7).
///
/// - `Payment { monthly }` pays that amount until the balance is gone.
/// - `Term { ends }` solves the level payment that clears the balance with the payment in `ends`,
///   and solves it again where the rate steps. An overpayment keeps the payment and so clears the
///   debt earlier; a later rate step never lowers a payment once the debt has been overpaid.
/// - `InterestOnly { ends }` pays the interest each month, and the balance falls due in `ends`
///   as a `balloon` (the pipeline pays it, §5.7).
///
/// A `Fixed` overpayment is capped at the balance; `ClearInFull` pays what is left. Overpayments
/// before the schedule starts or after the debt is cleared do nothing.
///
/// # Errors
/// An [`Issue`] when the debt has no observation, or its `ends` is before its first month.
pub fn debt_schedule(l: &Liability, overpayments: &[(YearMonth, Overpayment)]) -> Result<DebtSchedule, Issue> {
    let Some(latest) = l.observations.iter().max_by_key(|o| o.as_of) else {
        return Err(issue("debt_no_balance", &l.id, "A debt needs a balance on a date"));
    };
    let start = latest.as_of;
    let opening = if latest.balance.is_finite() { latest.balance.max(0.0) } else { 0.0 };
    let ends = match l.repayment {
        Repayment::Term { ends } | Repayment::InterestOnly { ends } => Some(ends),
        Repayment::Payment { .. } => None,
    };
    if ends.is_some_and(|e| e < start) {
        return Err(issue("debt_ends_before_balance", &l.id, "A debt cannot end before its balance date"));
    }
    let mut schedule = DebtSchedule { id: l.id.clone(), start, opening, months: Vec::new(), cleared: None };
    if opening <= CLEARED {
        schedule.cleared = Some(start);
        return Ok(schedule);
    }

    let mut balance = opening;
    let mut payment = 0.0;
    let mut overpaid = false;
    let mut previous_rate = f64::NAN;
    for step in 0..MAX_SCHEDULE_MONTHS {
        let month = start.add_months(step as i64);
        let annual = annual_rate_at(&l.rate, month);
        let r = annual / 12.0;
        let interest = balance * r;
        let due = balance + interest;
        let mut balloon = 0.0;
        let mut pay = match l.repayment {
            Repayment::Payment { monthly } => {
                if monthly.is_finite() {
                    monthly.max(0.0)
                } else {
                    0.0
                }
            }
            Repayment::Term { ends } => {
                if annual != previous_rate {
                    let solved = annuity(balance, r, month.months_until(ends) + 1);
                    payment = if overpaid { solved.max(payment) } else { solved };
                }
                if month >= ends { due } else { payment }
            }
            Repayment::InterestOnly { .. } => interest,
        };
        previous_rate = annual;
        pay = pay.min(due);
        let mut closing = due - pay;
        if let Repayment::InterestOnly { ends } = l.repayment
            && month >= ends
        {
            balloon = closing;
            closing = 0.0;
        }
        let mut overpayment = 0.0;
        for (_, what) in overpayments.iter().filter(|(when, _)| *when == month) {
            let amount = match what {
                Overpayment::Fixed(a) if a.is_finite() => a.max(0.0).min(closing),
                Overpayment::Fixed(_) => 0.0,
                Overpayment::ClearInFull => closing,
            };
            closing -= amount;
            overpayment += amount;
        }
        overpaid |= overpayment > 0.0;
        if closing <= CLEARED {
            closing = 0.0;
        }
        schedule.months.push(DebtMonth { month, interest, payment: pay, overpayment, balloon, balance: closing });
        balance = closing;
        if balance == 0.0 {
            schedule.cleared = Some(month);
            break;
        }
    }
    Ok(schedule)
}

/// The schedule of every debt, with each debt's overpayments from `overpayments`. A debt that
/// cannot be scheduled is reported and left out.
pub fn debt_schedules(
    liabilities: &[Liability],
    overpayments: &BTreeMap<LiabilityId, Vec<(YearMonth, Overpayment)>>,
) -> (BTreeMap<LiabilityId, DebtSchedule>, Vec<Issue>) {
    let mut schedules = BTreeMap::new();
    let mut issues = Vec::new();
    for l in liabilities {
        let own = overpayments.get(&l.id).map_or(&[][..], Vec::as_slice);
        match debt_schedule(l, own) {
            Ok(s) => {
                schedules.insert(l.id.clone(), s);
            }
            Err(i) => issues.push(i),
        }
    }
    (schedules, issues)
}

/// The month each debt is cleared, for `resolve_timeline`'s `DebtCleared` boundaries (§5.4). A
/// debt that is never cleared has no entry.
pub fn cleared_dates(schedules: &BTreeMap<LiabilityId, DebtSchedule>) -> BTreeMap<LiabilityId, YearMonth> {
    schedules.iter().filter_map(|(id, s)| s.cleared.map(|c| (id.clone(), c))).collect()
}
