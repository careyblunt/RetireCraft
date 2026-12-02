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
    /// Set when the payment does not cover the interest, so the debt may never clear (code
    /// `debt.never_clears`). The pipeline reports it (rule 15).
    pub warning: Option<Issue>,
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

/// The highest yearly rate a debt may carry: 100%. Anything above is a typing mistake or hostile.
pub const MAX_ANNUAL_RATE: f64 = 1.0;

/// What pays a debt down beyond its regular payment, in one month (§5.7). The first two are an
/// `Overpay` effect's amounts; the third is how a part sale repays its share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebtPayoff {
    /// A fixed amount, capped at the balance.
    Fixed(f64),
    /// The whole balance.
    ClearInFull,
    /// This share of the balance as it stands after that month's regular payment and any payoff
    /// before it, so two half-sales together repay three quarters and not all of it.
    ShareOfBalance(f64),
}

impl From<Overpayment> for DebtPayoff {
    fn from(o: Overpayment) -> Self {
        match o {
            Overpayment::Fixed(a) => DebtPayoff::Fixed(a),
            Overpayment::ClearInFull => DebtPayoff::ClearInFull,
        }
    }
}

/// The yearly rate in force in `month`: the last step that has begun, or the first step before any
/// has (the first applies from the observation, §5.7). No steps means no interest.
fn annual_rate_at(steps: &[RateStep], month: YearMonth) -> f64 {
    let mut sorted: Vec<&RateStep> = steps.iter().collect();
    sorted.sort_by_key(|s| s.from);
    sorted.iter().rev().find(|s| s.from <= month).or_else(|| sorted.first()).map_or(0.0, |s| s.annual_rate)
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
/// applies `payoffs` (a month and a [`DebtPayoff`] each) after that month's regular payment, in
/// the order given (§5.7). The schedule stops at `horizon` (the end of the plan's grid), so a debt
/// that outlasts the plan has no cleared month.
///
/// - `Payment { monthly }` pays that amount until the balance is gone.
/// - `Term { ends }` solves the level payment that clears the balance with the payment in `ends`,
///   and solves it again from the current balance and the remaining term wherever the rate steps,
///   even after an overpayment, so a rate cut lowers the payment. Between rate steps an
///   overpayment keeps the payment, so the debt clears earlier.
/// - `InterestOnly { ends }` pays the interest each month. In `ends` the payoffs come first, and
///   what remains falls due as a `balloon` (the pipeline pays it: from a property sale in that
///   period if there is one, otherwise through the drawdown order, §5.7). A sale in a later month
///   of the same period finds nothing to repay, so the pipeline must net the balloon against a
///   sale anywhere in the period it falls due in.
///
/// A `Fixed` payoff is capped at the balance. Payoffs before the schedule starts or after the debt
/// is cleared do nothing. A rate is refused if it is not finite, is negative, or is above
/// [`MAX_ANNUAL_RATE`] (100% a year).
///
/// The result's `warning` is set when the payment does not cover a month's interest (for
/// `Payment`, a payment of at most the interest), so the balance does not fall and may never
/// clear. The schedule is still returned; the caller must surface the warning (rule 15).
///
/// # Errors
/// An [`Issue`] when the debt has no observation, has a balance, payment or rate that is not a
/// usable number, ends before its first month, or its figures overflow.
pub fn debt_schedule(
    l: &Liability,
    payoffs: &[(YearMonth, DebtPayoff)],
    horizon: YearMonth,
) -> Result<DebtSchedule, Issue> {
    let Some(latest) = l.observations.iter().max_by_key(|o| o.as_of) else {
        return Err(issue("debt_no_balance", &l.id, "A debt needs a balance on a date"));
    };
    let start = latest.as_of;
    if !latest.balance.is_finite() || latest.balance < 0.0 {
        return Err(issue("debt_balance_invalid", &l.id, "A debt balance must be zero or more"));
    }
    if l.rate.iter().any(|s| !s.annual_rate.is_finite() || s.annual_rate < 0.0 || s.annual_rate > MAX_ANNUAL_RATE) {
        return Err(issue("debt_rate_invalid", &l.id, "A debt rate must be between 0% and 100% a year"));
    }
    if let Repayment::Payment { monthly } = l.repayment
        && (!monthly.is_finite() || monthly < 0.0)
    {
        return Err(issue("debt_payment_invalid", &l.id, "A debt payment must be zero or more"));
    }
    if let Repayment::Term { ends } | Repayment::InterestOnly { ends } = l.repayment
        && ends < start
    {
        return Err(issue("debt_ends_before_balance", &l.id, "A debt cannot end before its balance date"));
    }
    let opening = latest.balance;
    let mut schedule =
        DebtSchedule { id: l.id.clone(), start, opening, months: Vec::new(), cleared: None, warning: None };
    if opening <= CLEARED {
        schedule.cleared = Some(start);
        return Ok(schedule);
    }

    let mut balance = opening;
    let mut payment = 0.0;
    let mut previous_rate = f64::NAN;
    let months = usize::try_from(start.months_until(horizon)).unwrap_or(0).min(MAX_SCHEDULE_MONTHS);
    for step in 0..months {
        let month = start.add_months(step as i64);
        let annual = annual_rate_at(&l.rate, month);
        let r = annual / 12.0;
        let interest = balance * r;
        let due = balance + interest;
        if !due.is_finite() {
            return Err(issue("debt_not_finite", &l.id, "A debt's figures are too large to schedule"));
        }
        let mut pay = match l.repayment {
            Repayment::Payment { monthly } => monthly,
            Repayment::Term { ends } => {
                if annual != previous_rate {
                    payment = annuity(balance, r, month.months_until(ends) + 1);
                }
                if month >= ends { due } else { payment }
            }
            Repayment::InterestOnly { .. } => interest,
        };
        previous_rate = annual;
        pay = pay.min(due);
        if schedule.warning.is_none()
            && matches!(l.repayment, Repayment::Payment { .. })
            && pay < due
            && pay <= interest
        {
            schedule.warning = Some(issue(
                "debt.never_clears",
                &l.id,
                "The payment does not cover the interest, so the debt never clears",
            ));
        }
        let mut closing = due - pay;
        let mut overpayment = 0.0;
        for (_, what) in payoffs.iter().filter(|(when, _)| *when == month) {
            let amount = match *what {
                DebtPayoff::Fixed(a) if a.is_finite() => a.max(0.0).min(closing),
                DebtPayoff::Fixed(_) => 0.0,
                DebtPayoff::ClearInFull => closing,
                DebtPayoff::ShareOfBalance(s) if s.is_finite() => closing * s.clamp(0.0, 1.0),
                DebtPayoff::ShareOfBalance(_) => 0.0,
            };
            closing -= amount;
            overpayment += amount;
        }
        let mut balloon = 0.0;
        if let Repayment::InterestOnly { ends } = l.repayment
            && month >= ends
        {
            balloon = closing;
            closing = 0.0;
        }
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

/// The schedule of every debt, with each debt's payoffs from `payoffs`, up to `horizon`. A debt
/// that cannot be scheduled is reported and left out; a schedule's `warning` is reported too, and
/// the schedule is kept.
pub fn debt_schedules(
    liabilities: &[Liability],
    payoffs: &BTreeMap<LiabilityId, Vec<(YearMonth, DebtPayoff)>>,
    horizon: YearMonth,
) -> (BTreeMap<LiabilityId, DebtSchedule>, Vec<Issue>) {
    let mut schedules = BTreeMap::new();
    let mut issues = Vec::new();
    for l in liabilities {
        let own = payoffs.get(&l.id).map_or(&[][..], Vec::as_slice);
        match debt_schedule(l, own, horizon) {
            Ok(s) => {
                issues.extend(s.warning.clone());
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
