//! The key figures of `project`'s summary (#638, an approved contract change, R22): retirement cover, the first year
//! withdrawals exceed income, the largest withdrawal, and net worth at the plan's milestones.
//!
//! Each is worked out once, here, from the deterministic path's period snapshots, the same ones `project`'s periods
//! and `explain_year` are made from, so the figures agree with what the screens show. Money is converted to the
//! output's money as `project` converts a period's (flows by the price level at the period's start, balances by the
//! level at its end) and rounded once, at the output boundary (P8); the cover is a number of years and is not rounded.

use retirecraft_core::sim::PreparedRun;
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::{Jurisdiction, YearMonth};

use crate::error::OpError;
use crate::project::{Milestone, MilestoneKind, Named, Summary, TaxYear, YearAmount, round};

/// The period of `periods` that holds `month`.
fn holding(periods: &[PeriodSnapshot], month: YearMonth) -> Option<&PeriodSnapshot> {
    periods.iter().find(|p| p.start <= month && month < p.end)
}

/// Sets the summary's key figures from the run's deterministic projection.
pub(crate) fn fill(
    summary: &mut Summary,
    run: &PreparedRun,
    projection: &Projection,
    pack: &dyn Jurisdiction,
    real: bool,
    digits: i32,
) -> Result<(), OpError> {
    let periods = &projection.periods;
    let year = |p: &PeriodSnapshot| TaxYear { tax_year: p.tax_year, label: pack.tax_year_label(p.tax_year) };
    let flow_scale = |p: &PeriodSnapshot| if real { p.deflator } else { 1.0 };
    let money = |amount: f64, scale: f64, p: &PeriodSnapshot| -> Result<f64, OpError> {
        let v = amount / scale;
        if v.is_finite() { Ok(round(v, digits)) } else { Err(OpError::NotFinite(p.tax_year)) }
    };
    let withdrawn = |p: &PeriodSnapshot| -> f64 { p.withdrawals.values().sum() };

    // The first year in which the withdrawals from accounts are larger than the income lines.
    summary.withdrawals_exceed_income = periods.iter().find(|p| withdrawn(p) > p.income).map(year);

    // The largest yearly withdrawal in the output's money, so in real terms the largest in today's money; the earliest
    // year wins a tie.
    let mut largest: Option<(&PeriodSnapshot, f64)> = None;
    for p in periods {
        // Compared as rounded into the output's money, so the earliest year wins a tie as the amounts show it.
        let w = round(withdrawn(p) / flow_scale(p), digits);
        if w > 0.0 && largest.is_none_or(|(_, best)| w > best) {
            largest = Some((p, w));
        }
    }
    summary.largest_withdrawal = match largest {
        Some((p, w)) => Some(YearAmount { tax_year: year(p), amount: money(w, 1.0, p)? }),
        None => None,
    };

    // Each person's retirement, the first death and the end, in tax-year order (stable within a year).
    let plan = run.plan();
    let mut milestones: Vec<Milestone> = Vec::new();
    let mut milestone = |kind, person: Option<Named>, p: &PeriodSnapshot| -> Result<(), OpError> {
        let scale = if real { p.deflator_end } else { 1.0 };
        milestones.push(Milestone { kind, person, tax_year: year(p), net_worth: money(p.net_worth, scale, p)? });
        Ok(())
    };
    let deaths = |person: &retirecraft_core::model::plan::PlanPerson| {
        person.person.birth.month_reaching_age(person.policy.life_expectancy_age)
    };
    let index_of = |month: YearMonth| periods.iter().position(|p| p.start <= month && month < p.end);
    // Someone whose death falls in an earlier tax year than their retirement dies first: they do not retire in the plan.
    // Compared by tax year, as the Net worth screen does, so the figures match it.
    let dies_first = |person: &retirecraft_core::model::plan::PlanPerson| {
        let Some(died) = deaths(person).and_then(index_of) else { return false };
        match index_of(person.policy.retirement) {
            Some(retired) => died < retired,
            None => person.policy.retirement >= periods.last().map_or(person.policy.retirement, |p| p.end),
        }
    };
    for person in &plan.people {
        if dies_first(person) {
            continue;
        }
        if let Some(p) = holding(periods, person.policy.retirement) {
            let who = Named { id: person.person.id.clone(), name: person.person.name.clone() };
            milestone(MilestoneKind::Retirement, Some(who), p)?;
        }
    }
    let first_death = plan.people.iter().filter_map(|p| deaths(p).map(|d| (d, p))).min_by_key(|(d, _)| *d);
    if let Some((month, person)) = first_death
        && let Some(p) = holding(periods, month)
    {
        let who = Named { id: person.person.id.clone(), name: person.person.name.clone() };
        milestone(MilestoneKind::FirstDeath, Some(who), p)?;
    }
    if let Some(last) = periods.last() {
        milestone(MilestoneKind::End, None, last)?;
    }
    milestones.sort_by_key(|m| m.tax_year.tax_year);
    summary.at_milestones = milestones;

    // Retirement cover: the accounts at the start of the first full tax year in which everyone has retired. A person
    // who retires before the plan starts has retired; one who dies before retiring is not waited for. `None` when
    // nobody has a retirement, when someone living retires only at or after the plan's end, when no full tax year
    // follows the last retirement, or when that year's spending is 0.
    let Some(end) = periods.last().map(|p| p.end) else { return Ok(()) };
    let mut latest: Option<YearMonth> = None;
    let mut everyone = true;
    for person in plan.people.iter().filter(|p| !dies_first(p)) {
        let retirement = person.policy.retirement;
        everyone &= retirement < end;
        latest = latest.max(Some(retirement));
    }
    summary.retirement_cover_years = match latest {
        Some(latest) if everyone => {
            periods.iter().enumerate().find(|(_, p)| p.start >= latest && p.start.months_until(p.end) == 12).and_then(
                |(i, p)| {
                    let accounts: f64 = match i.checked_sub(1).and_then(|before| periods.get(before)) {
                        Some(before) => before.balances.values().sum(),
                        None => opening_accounts(run),
                    };
                    (p.expenses > 0.0 && accounts.is_finite()).then(|| accounts / p.expenses)
                },
            )
        }
        _ => None,
    };
    Ok(())
}

/// The accounts' total as the run opens: each account's latest observation at or before the plan's start, as the
/// projection takes it. This mirrors core's opening rule (`sim/mod.rs`, where each account's `balance` is set up), so
/// the two must change together.
fn opening_accounts(run: &PreparedRun) -> f64 {
    let plan = run.plan();
    plan.accounts
        .iter()
        .filter_map(|a| a.account.observations.iter().filter(|o| o.as_of <= plan.start).max_by_key(|o| o.as_of))
        .map(|o| if o.balance.is_finite() { o.balance.max(0.0) } else { 0.0 })
        .sum()
}
