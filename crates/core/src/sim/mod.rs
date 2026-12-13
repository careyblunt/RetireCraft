// Ported from `crates/engine/src/sim/mod.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the work done once per run moves into `prepare_run` and a `PreparedRun` that Monte
// Carlo shares; periods are fiscal years from `grid` (§5.1); boundaries resolve through the
// timeline (#29), not `resolve_boundary`; streams come from the plan, the pack's entitlements,
// lowered events and survivor continuations; one-time items, debt schedules, property sales and
// purchases, moves, conversions and annuity purchases are resolved here; stress sequences are
// laid over the price level and wrap the return model; a phased policy's starts are resolved
// through the timeline and the pack's `access`; a boundary that cannot be resolved is a warning
// with a code, where eelozano had a `SimWarning` variant; eelozano's public-pension streams come
// from the pack's `entitlement_streams`.
//
//! The simulation: the period pipeline over the fiscal-year grid (docs/07 §7.1, P1).
//!
//! [`prepare_run`] does the work that is once for a run, not once per path (§7.1 "Before the
//! first period"): `Jurisdiction::prepare`, the milestones, the debt schedules, the timeline, the
//! lowered events, the stress price level and the grid. [`PreparedRun`] is `Sync`, so Monte Carlo
//! shares one across paths; each path keeps its own copy of pack state. [`simulate`] runs one
//! path and is deterministic for a given run, return model and path (R26).
//!
//! Conventions fixed here, each user-visible (§7.7):
//! - Nobody is alive after `Timeline::end`, so no stream accrues there, and no debt payment falls
//!   due there, even in the months of the last period that run on to the end of its fiscal year.
//!   Fees and growth still run to the period's end; they move balances, not cash.
//! - Every income and spending line has an id: a stream's own id, a debt's id for its payments,
//!   an event's id for its one-time cash, an entitlement's id for its lump sum. Every id is
//!   listed in `Projection::streams`.

pub mod period;
pub mod projection;
pub mod survivor;

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::debt::{DebtPayoff, DebtSchedule, Liability, cleared_dates, debt_schedules};
use crate::drawdown::phased::{PhasedDrawdown, first_month_where};
use crate::figures::FiguresTimeline;
use crate::grid::{Period, grid, period_index};
use crate::income::Character;
use crate::issue::{Issue, Warning};
use crate::juris::{Access, EntitlementLump, Jurisdiction, Milestone, PeriodCtx, Rules};
use crate::model::account::{AllocationRef, ContributionRule, Role};
use crate::model::drawdown::PhaseStart;
use crate::model::event::{ContributionFactor, Effect, LoweredEvents, OneTimeEffect, StreamFactor, lower_events};
use crate::model::ids::{AccountId, ContributionId, EventId, KindId, LiabilityId, PersonId, RegionId, StreamId};
use crate::model::plan::Plan;
use crate::model::price_level::{PriceCurve, PriceLevel};
use crate::model::stream::{CashFlowStream, GrowthRule, StreamDirection, Who, growth_anchor};
use crate::pack_data::{PackEffects, PackState};
use crate::property::{Property, Purchase, SaleOutcome, purchase, sale_outcome, sale_payoffs, secured_on};
use crate::returns::{ResolvedStress, ReturnModel, ScriptedReturns, StressStart, stress_price_level};
use crate::solve::DrawAccount;
use crate::spending::{self, GuardrailRun};
use crate::time::{FiscalYear, YearMonth};
use crate::timeline::{Timeline, TimelineEntry, TimelineItem, resolve_timeline_with_warnings};

use projection::{Projection, StreamInfo};

/// A stream with its dates resolved, ready for the period loop to accrue (ported
/// `ResolvedStream`).
#[derive(Clone, Debug)]
pub(crate) struct ResolvedStream {
    /// The stream. A survivor's continuation is owned by the survivor.
    pub(crate) stream: CashFlowStream,
    /// The first month it pays.
    pub(crate) start: YearMonth,
    /// The month after the last, never past `Timeline::end`.
    pub(crate) end: YearMonth,
    /// The month its growth compounds from.
    pub(crate) growth_from: YearMonth,
    /// For a survivor's continuation, the stream it continues: event factors on that stream
    /// scale it too, and the household's expense step-down does not apply to it.
    pub(crate) continues: Option<StreamId>,
}

/// A recurring contribution with its dates resolved.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedContribution {
    /// Index into the plan's accounts.
    pub(crate) account: usize,
    pub(crate) rule: ContributionRule,
    pub(crate) start: YearMonth,
    pub(crate) end: YearMonth,
}

/// A one-time contribution with its month resolved (ported `ResolvedOneTime`).
#[derive(Clone, Debug)]
pub(crate) struct ResolvedOneTime {
    pub(crate) account: usize,
    pub(crate) id: ContributionId,
    pub(crate) name: String,
    pub(crate) amount: f64,
    pub(crate) growth: GrowthRule,
    pub(crate) month: YearMonth,
}

/// What a one-time event item does, with its amount worked out before the first period.
#[derive(Clone, Debug)]
pub(crate) enum ItemKind {
    /// Money in, to an account or, with none, as cash in the period.
    LumpIn { amount: f64, character: Character, account: Option<usize> },
    /// Money out, from an account or, with none, through settle.
    LumpOut { amount: f64, account: Option<usize> },
    /// A debt overpayment: what the schedule paid off for this item.
    Overpay { amount: f64, from: Option<usize> },
    /// A property sale: what it comes to, and where the proceeds land.
    Sale { outcome: Box<SaleOutcome>, proceeds_to: Option<usize> },
    /// A property purchase: the cash that leaves, price and costs less any loan.
    Buy { cash_out: f64, from: Option<usize> },
}

/// A one-time item from an event, in the month it happens (§7.1 steps 3 and 7).
#[derive(Clone, Debug)]
pub(crate) struct ResolvedItem {
    pub(crate) event: EventId,
    /// Whom money in is taxed on: the event's `about` when it is a person, else everyone alive.
    pub(crate) about: Option<PersonId>,
    pub(crate) when: YearMonth,
    pub(crate) kind: ItemKind,
}

/// A property the plan holds at some point: its value, and the shares sold by month.
#[derive(Clone, Debug)]
pub(crate) struct PropertyTrack {
    pub(crate) property: Property,
    /// The month it was bought, for one bought during the plan.
    pub(crate) bought: Option<YearMonth>,
    /// Each sale's month and the share of the whole it sold.
    pub(crate) sales: Vec<(YearMonth, f64)>,
}

impl PropertyTrack {
    /// The share of the property held at the end of the month before `month`; zero before it is
    /// bought. A sale in a month counts from the next.
    pub(crate) fn held_before(&self, month: YearMonth) -> f64 {
        if self.bought.is_some_and(|b| month <= b) {
            return 0.0;
        }
        let sold: f64 = self.sales.iter().filter(|(when, _)| *when < month).map(|(_, s)| s).sum();
        (1.0 - sold).clamp(0.0, 1.0)
    }
}

/// A debt and its schedule (§5.7).
#[derive(Clone, Debug)]
pub(crate) struct DebtTrack {
    pub(crate) liability: Liability,
    pub(crate) schedule: DebtSchedule,
    /// The period in which an interest-only balance falling due is paid by a sale of the property
    /// the debt is secured on, rather than through settle (§5.7).
    pub(crate) balloon_sold_in: Option<usize>,
}

/// A conversion policy with the periods it runs in, inclusive (§6.6).
#[derive(Clone, Debug)]
pub(crate) struct ResolvedConversion {
    pub(crate) index: usize,
    /// The month its start resolved to.
    pub(crate) start: YearMonth,
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) from: Option<usize>,
    pub(crate) to: Option<usize>,
    pub(crate) pay_tax_from: Option<usize>,
}

/// An account's facts that do not change through a run.
#[derive(Clone, Debug)]
pub(crate) struct AccountSetup {
    pub(crate) allocation: AllocationRef,
    pub(crate) fee: f64,
}

/// Everything about a run that is the same on every path (§6.6, §7.1 "Before the first
/// period"). Built by [`prepare_run`]; shared by every path of a Monte Carlo run.
pub struct PreparedRun {
    pub(crate) plan: Plan,
    pub(crate) pack: &'static str,
    pub(crate) rules: Box<dyn Rules>,
    pub(crate) fiscal: FiscalYear,
    pub(crate) figures_known: RangeInclusive<i32>,
    pub(crate) figures_edited: bool,
    pub(crate) prices: PriceCurve,
    pub(crate) price_level: PriceLevel,
    pub(crate) stresses: Vec<ResolvedStress>,
    pub(crate) timeline: Timeline,
    pub(crate) periods: Vec<Period>,
    pub(crate) streams: Vec<ResolvedStream>,
    pub(crate) stream_factors: Vec<StreamFactor>,
    pub(crate) contributions: Vec<ResolvedContribution>,
    pub(crate) contribution_factors: Vec<ContributionFactor>,
    pub(crate) one_time: Vec<ResolvedOneTime>,
    pub(crate) items: Vec<ResolvedItem>,
    pub(crate) lumps: Vec<(YearMonth, EntitlementLump)>,
    pub(crate) entitlement_effects: PackEffects,
    /// Each account as it opens, in plan order; a path starts from a copy.
    pub(crate) accounts: Vec<DrawAccount>,
    pub(crate) setups: Vec<AccountSetup>,
    pub(crate) properties: Vec<PropertyTrack>,
    pub(crate) debts: Vec<DebtTrack>,
    /// Each person's death month, in which they are still alive, in plan order.
    pub(crate) deaths: Vec<(PersonId, YearMonth)>,
    /// Each person's retirement month.
    pub(crate) retirements: BTreeMap<PersonId, YearMonth>,
    pub(crate) step_down: Option<(YearMonth, f64)>,
    pub(crate) sweep_from: Option<YearMonth>,
    pub(crate) reinvest_into: Option<usize>,
    pub(crate) moves: Vec<(YearMonth, RegionId)>,
    pub(crate) annuities: Vec<(YearMonth, usize)>,
    pub(crate) conversions: Vec<ResolvedConversion>,
    pub(crate) drawdown: Option<PhasedDrawdown>,
    pub(crate) roles: BTreeMap<KindId, Role>,
    pub(crate) warnings: Vec<Warning>,
    /// Every income and spending line known before the first period.
    pub(crate) lines: Vec<StreamInfo>,
    /// The scenario's spending rule, ready to act (§7.9); `None` with no rule, or one that cannot
    /// act, which is a warning.
    pub(crate) guardrail: Option<GuardrailRun>,
}

impl PreparedRun {
    /// The plan the run is for.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The resolved timeline, with the entitlement starts added (§6.6).
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// The period grid.
    pub fn periods(&self) -> &[Period] {
        &self.periods
    }

    /// The price level the run uses, stress inflation included.
    pub fn price_level(&self) -> &PriceLevel {
        &self.price_level
    }

    /// The warnings raised while preparing; every projection of the run carries them too.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

/// Pushes a warning unless an equal one is already there (ported `Warnings::push`).
pub(crate) fn push_warning(warnings: &mut Vec<Warning>, warning: Warning) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

/// A warning with no person or account.
pub(crate) fn warning(code: &'static str, period: Option<usize>, data: serde_json::Value) -> Warning {
    Warning { code, period, person: None, account: None, data }
}

/// An `Issue` carried as a warning under `code`, so its own code and message reach the user.
pub(crate) fn issue_warning(code: &'static str, period: Option<usize>, issue: &Issue) -> Warning {
    warning(code, period, serde_json::json!({ "code": issue.code, "path": issue.path, "message": issue.message }))
}

/// Each person's death month: the month they reach their life-expectancy age, in which they are
/// still alive (the timeline's convention).
fn death_months(plan: &Plan) -> Vec<(PersonId, YearMonth)> {
    plan.people
        .iter()
        .filter_map(|p| Some((p.person.id.clone(), p.person.birth.month_reaching_age(p.policy.life_expectancy_age)?)))
        .collect()
}

/// One payoff an event item makes on a debt.
struct PayoffSource {
    item: usize,
    debt: LiabilityId,
    when: YearMonth,
    payoff: DebtPayoff,
}

/// The debts the events imply and the payoffs they make on them.
struct Payoffs {
    /// The plan's debts and the loans purchases start.
    liabilities: Vec<Liability>,
    /// Each debt's payoffs by month, in item order.
    by_debt: BTreeMap<LiabilityId, Vec<(YearMonth, DebtPayoff)>>,
    /// The same payoffs, with the item each came from.
    sources: Vec<PayoffSource>,
    /// Purchases, by the item that made them.
    bought: BTreeMap<usize, Purchase>,
}

fn payoffs_of(plan: &Plan, lowered: &LoweredEvents, warnings: &mut Vec<Warning>) -> Payoffs {
    let mut out = Payoffs {
        liabilities: plan.liabilities.clone(),
        by_debt: BTreeMap::new(),
        sources: Vec::new(),
        bought: BTreeMap::new(),
    };
    for (i, item) in lowered.items.iter().enumerate() {
        let pay = |out: &mut Payoffs, debt: LiabilityId, payoff: DebtPayoff| {
            out.by_debt.entry(debt.clone()).or_default().push((item.when, payoff));
            out.sources.push(PayoffSource { item: i, debt, when: item.when, payoff });
        };
        match &item.effect {
            OneTimeEffect::Overpay { liability, amount, .. } => pay(&mut out, liability.clone(), (*amount).into()),
            OneTimeEffect::SellProperty { property, share, .. } => {
                let payoffs = sale_payoffs(*share, &secured_on(property, &out.liabilities));
                for (debt, payoff) in payoffs {
                    pay(&mut out, debt, payoff);
                }
            }
            OneTimeEffect::BuyProperty { property, price, costs, loan, .. } => {
                match purchase(property, *price, *costs, item.when, loan.as_ref()) {
                    Ok(p) => {
                        out.liabilities.extend(p.loan.clone());
                        out.bought.insert(i, p);
                    }
                    Err(issue) => push_warning(warnings, issue_warning("purchase_refused", None, &issue)),
                }
            }
            OneTimeEffect::LumpSum { .. } => {}
        }
    }
    out
}

/// What each item's payoffs paid, worked out from the schedules by replaying each month's payoffs
/// in the order `debt_schedule` applied them: a month's balance before its payoffs is its closing
/// balance plus what the payoffs and any balloon took.
fn replay(
    schedules: &BTreeMap<LiabilityId, DebtSchedule>,
    sources: &[PayoffSource],
    items: usize,
) -> Vec<Vec<(LiabilityId, f64)>> {
    let mut paid = vec![Vec::new(); items];
    let mut left: BTreeMap<(LiabilityId, YearMonth), f64> = BTreeMap::new();
    for s in sources {
        let Some(schedule) = schedules.get(&s.debt) else { continue };
        let closing = left.entry((s.debt.clone(), s.when)).or_insert_with(|| {
            schedule.months.iter().find(|m| m.month == s.when).map_or(0.0, |m| m.balance + m.overpayment + m.balloon)
        });
        let amount = match s.payoff {
            DebtPayoff::Fixed(a) if a.is_finite() => a.max(0.0).min(*closing),
            DebtPayoff::ClearInFull => *closing,
            DebtPayoff::ShareOfBalance(share) if share.is_finite() => *closing * share.clamp(0.0, 1.0),
            DebtPayoff::Fixed(_) | DebtPayoff::ShareOfBalance(_) => 0.0,
        };
        *closing -= amount;
        if let Some(slot) = paid.get_mut(s.item) {
            slot.push((s.debt.clone(), amount));
        }
    }
    paid
}

/// The plan's events and debts once their dates settle.
struct Settled {
    timeline: Timeline,
    warnings: Vec<Warning>,
    lowered: LoweredEvents,
    payoffs: Payoffs,
    schedules: BTreeMap<LiabilityId, DebtSchedule>,
    debt_issues: Vec<Issue>,
    /// What each item paid off, by item.
    paid: Vec<Vec<(LiabilityId, f64)>>,
}

/// Resolves the timeline and the debt schedules together. A `DebtCleared` boundary needs the
/// schedules, and an overpayment or a sale moves a schedule, so they are resolved in turn until
/// the cleared months stop moving. An event that feeds a debt and is anchored on its clearing is a
/// cycle the timeline reports, so the chain settles within a round per debt or event.
///
/// A debt with no cleared month yet (a loan a purchase starts, or one only an overpayment clears)
/// gets a provisional month, the horizon, so the first rounds can resolve what is anchored on it;
/// the rounds then correct it. Only in the settled round is a debt that never clears an error
/// (`debt_not_cleared`).
fn settle_dates(plan: &Plan, milestones: &[Milestone], horizon: YearMonth) -> Result<Settled, Vec<Issue>> {
    let (mut schedules, _) = debt_schedules(&plan.liabilities, &BTreeMap::new(), horizon);
    let mut debt_ids: Vec<LiabilityId> = plan.liabilities.iter().map(|l| l.id.clone()).collect();
    for e in &plan.events {
        for effect in &e.effects {
            if let Effect::BuyProperty { loan: Some(loan), .. } = effect {
                debt_ids.push(loan.id.clone());
            }
        }
    }
    let seeded = |real: BTreeMap<LiabilityId, YearMonth>| {
        let mut all = real;
        for id in &debt_ids {
            all.entry(id.clone()).or_insert(horizon);
        }
        all
    };
    let rounds = plan.liabilities.len() + plan.events.len() + 2;
    for _ in 0..rounds {
        let cleared = seeded(cleared_dates(&schedules));
        let resolution = resolve_timeline_with_warnings(plan, milestones, &cleared)?;
        let lowered = lower_events(plan, &resolution.timeline)?;
        let mut warnings = resolution.warnings;
        warnings.extend(lowered.warnings.iter().cloned());
        let payoffs = payoffs_of(plan, &lowered, &mut warnings);
        let (next, debt_issues) = debt_schedules(&payoffs.liabilities, &payoffs.by_debt, horizon);
        let real = cleared_dates(&next);
        if seeded(real.clone()) == cleared {
            if real.len() < cleared.len() {
                // Settled with a debt that never clears: anything anchored on it is an error now.
                resolve_timeline_with_warnings(plan, milestones, &real)?;
            }
            let paid = replay(&next, &payoffs.sources, lowered.items.len());
            return Ok(Settled {
                timeline: resolution.timeline,
                warnings,
                lowered,
                payoffs,
                schedules: next,
                debt_issues,
                paid,
            });
        }
        schedules = next;
    }
    Err(vec![Issue {
        code: "debt_dates_unsettled".to_string(),
        path: "events".to_string(),
        message: "The dates of the debts and of the events anchored on them could not be worked out.".to_string(),
        citation: None,
    }])
}

/// The account an item names, or `None` with a warning when the plan has no such account.
fn named_account(plan: &Plan, id: Option<&AccountId>, warnings: &mut Vec<Warning>) -> Option<usize> {
    let id = id?;
    let found = plan.accounts.iter().position(|a| &a.account.id == id);
    if found.is_none() {
        push_warning(warnings, warning("unknown_account", None, serde_json::json!({ "account": id })));
    }
    found
}

/// What the period loop needs of each one-time item, its amount worked out, and the debts with
/// any interest-only balance a sale pays.
fn resolve_items(
    plan: &Plan,
    settled: &Settled,
    periods: &[Period],
    prices: &PriceCurve,
    properties: &mut Vec<PropertyTrack>,
    debts: &mut [DebtTrack],
    warnings: &mut Vec<Warning>,
) -> Vec<ResolvedItem> {
    let mut out = Vec::new();
    for (i, item) in settled.lowered.items.iter().enumerate() {
        let about = plan.events.iter().find(|e| e.id == item.event).and_then(|e| match &e.about {
            Some(Who::Person(p)) => Some(p.clone()),
            _ => None,
        });
        let paid = settled.paid.get(i).map_or(&[][..], Vec::as_slice);
        let kind = match &item.effect {
            OneTimeEffect::LumpSum { direction, amount, real, character, account, .. } => {
                let years = plan.start.months_until(item.when).max(0) as f64 / 12.0;
                let amount = if *real { amount * prices.growth(0.0, years) } else { *amount };
                let account = named_account(plan, account.as_ref(), warnings);
                match direction {
                    StreamDirection::Income => ItemKind::LumpIn { amount, character: character.clone(), account },
                    StreamDirection::Expense => ItemKind::LumpOut { amount, account },
                }
            }
            OneTimeEffect::Overpay { from, .. } => ItemKind::Overpay {
                amount: paid.iter().map(|(_, a)| a).sum(),
                from: named_account(plan, from.as_ref(), warnings),
            },
            OneTimeEffect::SellProperty { property, share, costs, proceeds_to } => {
                let Some(track) = properties.iter_mut().find(|t| &t.property.id == property) else {
                    push_warning(
                        warnings,
                        warning("unknown_property", None, serde_json::json!({ "property": property })),
                    );
                    continue;
                };
                let share = if share.is_finite() { share.clamp(0.0, track.held_before(item.when)) } else { 0.0 };
                let mut repaid = paid.to_vec();
                // An interest-only balance that falls due in the sale's period is paid from the
                // sale, wherever in the period each falls (§5.7).
                let period = period_index(periods, item.when);
                for debt in debts.iter_mut() {
                    if debt.liability.secured_on.as_ref() != Some(property) || debt.balloon_sold_in.is_some() {
                        continue;
                    }
                    let balloon: f64 = debt
                        .schedule
                        .months
                        .iter()
                        .filter(|m| m.balloon > 0.0 && period.is_some() && period_index(periods, m.month) == period)
                        .map(|m| m.balloon)
                        .sum();
                    if balloon > 0.0 {
                        repaid.push((debt.liability.id.clone(), balloon));
                        debt.balloon_sold_in = period;
                    }
                }
                track.sales.push((item.when, share));
                let outcome = sale_outcome(&track.property, share, *costs, item.when, plan.start, prices, repaid);
                ItemKind::Sale {
                    outcome: Box::new(outcome),
                    proceeds_to: named_account(plan, Some(proceeds_to), warnings),
                }
            }
            OneTimeEffect::BuyProperty { from, .. } => {
                let Some(bought) = settled.payoffs.bought.get(&i) else { continue };
                properties.push(PropertyTrack {
                    property: bought.property.clone(),
                    bought: Some(item.when),
                    sales: Vec::new(),
                });
                ItemKind::Buy { cash_out: bought.cash_out, from: named_account(plan, from.as_ref(), warnings) }
            }
        };
        out.push(ResolvedItem { event: item.event.clone(), about, when: item.when, kind });
    }
    out
}

/// Warns when one of the plan's streams ends before it starts, as an event does
/// (`event_ends_before_start`): its end resolves before its start, so it pays nothing. An anchor
/// can do this (pay from `AtAge(67)` until `AtDeath`, in a scenario that dies at 65), or two fixed
/// months the wrong way round. Compares the dates as resolved, before the end is clipped to the
/// plan, so a stream that starts after the plan ends is not warned about when its own end resolves
/// after its start. One whose end resolves before its start, as a `PlanEnd` or `AtDeath` end does
/// for a start past the plan, is warned about: it pays nothing. Such a stream
/// gets no survivor continuation either (`survivor::continuations`). A boundary that cannot be
/// resolved is `resolve_stream`'s warning.
fn reversed_stream_warning(plan: &Plan, timeline: &Timeline, stream: &CashFlowStream, warnings: &mut Vec<Warning>) {
    if let (Ok(start), Ok(end)) = (timeline.resolve(plan, &stream.start), timeline.resolve(plan, &stream.end))
        && end < start
    {
        push_warning(
            warnings,
            warning("stream_ends_before_start", None, serde_json::json!({ "stream": stream.id, "name": stream.name })),
        );
    }
}

/// Resolves a stream's dates through the timeline, clipped to the plan's end. `None`, with a
/// warning, when a boundary cannot be resolved.
fn resolve_stream(
    plan: &Plan,
    timeline: &Timeline,
    stream: &CashFlowStream,
    warnings: &mut Vec<Warning>,
) -> Option<ResolvedStream> {
    match (timeline.resolve(plan, &stream.start), timeline.resolve(plan, &stream.end)) {
        (Ok(start), Ok(end)) => Some(ResolvedStream {
            stream: stream.clone(),
            start,
            end: end.min(timeline.end),
            growth_from: growth_anchor(stream.kind, Some(start), plan.start),
            continues: None,
        }),
        (Err(issue), _) | (_, Err(issue)) => {
            let mut w = issue_warning("stream_unresolved", None, &issue);
            if let Some(data) = w.data.as_object_mut() {
                data.insert("stream".to_string(), serde_json::json!(stream.id));
            }
            push_warning(warnings, w);
            None
        }
    }
}

/// The periods a conversion runs in: from the one holding `start` to the one holding `end`,
/// inclusive (§6.6). A date before the plan is its first period; one after it, the last.
fn conversion_periods(periods: &[Period], start: YearMonth, end: YearMonth) -> Option<(usize, usize)> {
    let index = |m: YearMonth| match period_index(periods, m) {
        Some(i) => Some(i),
        None if periods.first().is_some_and(|p| m < p.start) => Some(0),
        None => periods.len().checked_sub(1),
    };
    let (first, last) = (index(start)?, index(end)?);
    (first <= last && periods.first().is_some_and(|p| end >= p.start)).then_some((first, last))
}

/// Builds everything a run needs once (§7.1 "Before the first period", §6.6).
///
/// In order: the pack's milestones; the timeline and the debt schedules, resolved together; the
/// stress sequences' starts and the price level with their inflation laid over it
/// (`stress_price_level`); the pack's `prepare`; the entitlement streams and their starts on the
/// timeline; and everything the period loop reads, each date resolved to a month.
///
/// # Errors
/// The pack's issues from `prepare`, the timeline's, and a phased policy's (an unknown target or
/// one of the wrong scope). Everything else that cannot be resolved is a warning on the run.
pub fn prepare_run(
    plan: &Plan,
    pack: &dyn Jurisdiction,
    figures: &FiguresTimeline,
    prices: &PriceLevel,
) -> Result<PreparedRun, Vec<Issue>> {
    let fiscal = pack.fiscal_year();
    let milestones = pack.milestones(plan, figures);
    let deaths = death_months(plan);
    let last_death = deaths.iter().map(|(_, m)| *m).max().unwrap_or(plan.start);
    let periods = grid(plan.start, last_death, fiscal);
    let horizon = periods.last().map_or(plan.start, |p| p.end);
    let settled = settle_dates(plan, &milestones, horizon)?;
    let mut timeline = settled.timeline.clone();
    let mut warnings: Vec<Warning> = Vec::new();
    for w in &settled.warnings {
        push_warning(&mut warnings, w.clone());
    }
    for issue in &settled.debt_issues {
        let code = if issue.code == "debt.never_clears" { "debt.never_clears" } else { "debt_unscheduled" };
        push_warning(&mut warnings, issue_warning(code, None, issue));
    }

    // Stress sequences, and the price level with their inflation (§6.6).
    let mut issues = Vec::new();
    let mut stresses = Vec::new();
    for (i, sequence) in plan.stress.iter().enumerate() {
        let start = match &sequence.start {
            StressStart::Boundary(b) => timeline.resolve(plan, b),
            StressStart::Offset(years) => Ok(plan.start.add_months(i64::from(*years) * 12)),
        };
        match start {
            Ok(start) => stresses.push(ResolvedStress { sequence: sequence.clone(), start }),
            Err(mut issue) => {
                issue.path = format!("stress[{i}].start");
                issues.push(issue);
            }
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let price_level = stress_price_level(prices, plan.start, fiscal, &stresses);
    let curve = PriceCurve::new(&price_level, fiscal);
    let rules = pack.prepare(plan, figures, &price_level)?;

    // Streams: the plan's, the entitlements', the events' flows, then survivor continuations.
    let entitlements = rules.entitlement_streams();
    for w in &entitlements.warnings {
        push_warning(&mut warnings, w.clone());
    }
    let mut streams = Vec::new();
    for stream in &plan.streams {
        reversed_stream_warning(plan, &timeline, stream, &mut warnings);
        streams.extend(resolve_stream(plan, &timeline, stream, &mut warnings));
    }
    let first_entitlement = streams.len();
    for stream in &entitlements.streams {
        streams.extend(resolve_stream(plan, &timeline, stream, &mut warnings));
    }
    let entitlement_streams: Vec<ResolvedStream> = streams.get(first_entitlement..).unwrap_or_default().to_vec();
    for flow in &settled.lowered.flows {
        streams.extend(resolve_stream(plan, &timeline, &flow.stream, &mut warnings));
    }
    let continuations = survivor::continuations(&mut streams, &deaths, timeline.end);
    streams.extend(continuations);

    // The entitlement starts on the timeline (§6.6): the first month each entitlement pays.
    for e in &plan.entitlements {
        let id = &e.entitlement.id;
        let own = |s: &str| s == id || s.strip_prefix(id.as_str()).is_some_and(|rest| rest.starts_with('.'));
        let first = entitlement_streams
            .iter()
            .filter(|s| own(&s.stream.id) && s.start < s.end)
            .map(|s| s.start)
            .chain(entitlements.lumps.iter().filter(|(_, l)| &l.entitlement == id).map(|(m, _)| *m))
            .min();
        if let Some(when) = first {
            timeline.entries.push(TimelineEntry { when, item: TimelineItem::EntitlementStart(id.clone()) });
        }
    }
    timeline.entries.sort_by_key(|e| e.when);

    // Accounts as they open: the latest balance at or before the plan's start.
    let mut accounts = Vec::new();
    let mut setups = Vec::new();
    for a in &plan.accounts {
        let acct = &a.account;
        let opening = acct.observations.iter().filter(|o| o.as_of <= plan.start).max_by_key(|o| o.as_of);
        if opening.is_none() {
            let mut w = warning("account_no_balance", None, serde_json::Value::Null);
            w.account = Some(acct.id.clone());
            push_warning(&mut warnings, w);
        }
        accounts.push(DrawAccount {
            id: acct.id.clone(),
            owner: acct.owner.clone(),
            kind: acct.kind.clone(),
            role: acct.role,
            balance: opening.map_or(0.0, |o| if o.balance.is_finite() { o.balance.max(0.0) } else { 0.0 }),
            cost_basis: opening.and_then(|o| o.cost_basis),
            pack: acct.pack.clone(),
            access: Access::Open,
        });
        setups.push(AccountSetup { allocation: acct.allocation, fee: acct.fee });
    }

    // Contributions.
    let mut contributions = Vec::new();
    let mut one_time = Vec::new();
    for (i, a) in plan.accounts.iter().enumerate() {
        for c in &a.policy.contributions {
            match (timeline.resolve(plan, &c.start), timeline.resolve(plan, &c.end)) {
                (Ok(start), Ok(end)) => {
                    contributions.push(ResolvedContribution { account: i, rule: c.rule.clone(), start, end })
                }
                (Err(issue), _) | (_, Err(issue)) => {
                    let mut w = issue_warning("contribution_unresolved", None, &issue);
                    w.account = Some(a.account.id.clone());
                    push_warning(&mut warnings, w);
                }
            }
        }
        for o in &a.policy.one_time {
            match timeline.resolve(plan, &o.date) {
                Ok(month) => one_time.push(ResolvedOneTime {
                    account: i,
                    id: o.id.clone(),
                    name: o.name.clone(),
                    amount: o.amount,
                    growth: o.growth,
                    month,
                }),
                Err(issue) => {
                    let mut w = issue_warning("contribution_unresolved", None, &issue);
                    w.account = Some(a.account.id.clone());
                    push_warning(&mut warnings, w);
                }
            }
        }
    }

    // Property and debts, then the one-time items, which sell and buy property.
    let mut properties: Vec<PropertyTrack> = plan
        .properties
        .iter()
        .map(|p| PropertyTrack { property: p.clone(), bought: None, sales: Vec::new() })
        .collect();
    let mut debts: Vec<DebtTrack> = settled
        .payoffs
        .liabilities
        .iter()
        .filter_map(|l| {
            Some(DebtTrack {
                liability: l.clone(),
                schedule: settled.schedules.get(&l.id)?.clone(),
                balloon_sold_in: None,
            })
        })
        .collect();
    let items = resolve_items(plan, &settled, &periods, &curve, &mut properties, &mut debts, &mut warnings);

    let retirements: BTreeMap<PersonId, YearMonth> =
        plan.people.iter().map(|p| (p.person.id.clone(), p.policy.retirement)).collect();
    // A couple's run is refused before it starts when the factor is not entered (`Plan::resolve_assumptions`); with
    // none, all spending continues, which is what a one-person plan's stored 1 says.
    let step_down = survivor::step_down(&deaths, plan.assumptions.survivor_expense_factor.unwrap_or(1.0));

    // The surplus rule (§7.7).
    let sweep_from = match &plan.assumptions.sweep_surplus_from {
        None => None,
        Some(b) => match timeline.resolve(plan, b) {
            Ok(m) => Some(m),
            Err(issue) => {
                push_warning(&mut warnings, issue_warning("sweep_boundary_unresolved", None, &issue));
                None
            }
        },
    };
    if let (Some(sweep), Some(first_retirement)) = (sweep_from, retirements.values().min())
        && sweep < *first_retirement
    {
        push_warning(&mut warnings, warning("surplus_ignores_payroll_tax", None, serde_json::Value::Null));
    }
    let reinvest_into = match &plan.assumptions.reinvest_into {
        Some(id) => named_account(plan, Some(id), &mut warnings),
        None => plan.accounts.iter().position(|a| a.account.role == Role::Taxable),
    };

    // Moves, annuity purchases and conversions.
    let mut moves = Vec::new();
    for (i, m) in plan.moves.iter().enumerate() {
        match timeline.resolve(plan, &m.from) {
            Ok(when) => moves.push((when, m.region.clone())),
            Err(issue) => {
                let mut w = issue_warning("move_unresolved", None, &issue);
                if let Some(data) = w.data.as_object_mut() {
                    data.insert("move".to_string(), serde_json::json!(i));
                }
                push_warning(&mut warnings, w);
            }
        }
    }
    moves.sort_by_key(|(when, _)| *when);
    let mut annuities = Vec::new();
    for (i, a) in plan.annuities.iter().enumerate() {
        match timeline.resolve(plan, &a.when) {
            Ok(when) => annuities.push((when, i)),
            Err(issue) => push_warning(&mut warnings, issue_warning("annuity_unresolved", None, &issue)),
        }
    }
    let mut conversions = Vec::new();
    for (i, c) in plan.conversions.iter().enumerate() {
        match (timeline.resolve(plan, &c.start), timeline.resolve(plan, &c.end)) {
            (Ok(start), Ok(end)) => {
                // Validation cannot see resolved dates, so a conversion that never runs is reported
                // here.
                match conversion_periods(&periods, start, end) {
                    Some((first, last)) => conversions.push(ResolvedConversion {
                        index: i,
                        start,
                        first,
                        last,
                        from: named_account(plan, Some(&c.from), &mut warnings),
                        to: named_account(plan, Some(&c.to), &mut warnings),
                        pay_tax_from: named_account(plan, c.pay_tax_from.as_ref(), &mut warnings),
                    }),
                    None => {
                        let code = if end < start { "conversion_ends_before_start" } else { "conversion_outside_plan" };
                        push_warning(&mut warnings, warning(code, None, serde_json::json!({ "conversion": i })));
                    }
                }
            }
            (Err(issue), _) | (_, Err(issue)) => {
                push_warning(&mut warnings, issue_warning("conversion_unresolved", None, &issue))
            }
        }
    }

    // The drawdown policy: a boundary through the timeline, `AccessOpens` by asking the pack's
    // `access` about every account of the kind, month by month, with the state the run opens with.
    let mut opening_state = rules.initial_state();
    rules.apply(&mut opening_state, &entitlements.effects);
    let alive_at =
        |m: YearMonth| -> Vec<PersonId> { deaths.iter().filter(|(_, d)| *d >= m).map(|(p, _)| p.clone()).collect() };
    // The region in force at a period's end, the rule the period loop uses (§7.7).
    let region_for = |period_end: YearMonth| -> Option<RegionId> {
        moves
            .iter()
            .rev()
            .find(|(when, _)| *when < period_end)
            .map(|(_, r)| r.clone())
            .or_else(|| plan.jurisdiction.region.clone())
    };
    let mut unresolved_phases = Vec::new();
    let drawdown = PhasedDrawdown::from_policy(&plan.drawdown, rules.targets(), |start| match start {
        PhaseStart::Boundary(b) => match timeline.resolve(plan, b) {
            Ok(m) => Some(m),
            Err(issue) => {
                unresolved_phases.push(issue_warning("drawdown.phase_unresolved", None, &issue));
                None
            }
        },
        PhaseStart::AccessOpens(kind) => {
            let found = first_month_where(plan.start, timeline.end, |m| {
                let of_kind: Vec<&DrawAccount> = accounts.iter().filter(|a| &a.kind == kind).collect();
                let Some(period) = periods.iter().find(|p| p.contains(m)) else { return false };
                let alive = alive_at(m);
                let region = region_for(period.end);
                let ctx = PeriodCtx {
                    period: period.index,
                    tax_year: period.tax_year,
                    start: m,
                    end: m.add_months(1),
                    fraction: period.fraction,
                    region: region.as_deref(),
                    alive: &alive,
                    state: &opening_state,
                };
                !of_kind.is_empty() && of_kind.iter().all(|a| rules.access(&ctx, &a.view()) == Access::Open)
            });
            if found.is_none() {
                unresolved_phases.push(warning(
                    "drawdown.access_never_opens",
                    None,
                    serde_json::json!({ "kind": kind }),
                ));
            }
            found
        }
    })?;
    for w in unresolved_phases {
        push_warning(&mut warnings, w);
    }

    // The lines every projection lists.
    let mut lines: Vec<StreamInfo> = streams
        .iter()
        .map(|s| StreamInfo { id: s.stream.id.clone(), name: s.stream.name.clone(), direction: s.stream.direction })
        .collect();
    for d in &debts {
        lines.push(StreamInfo {
            id: d.liability.id.clone(),
            name: d.liability.name.clone(),
            direction: StreamDirection::Expense,
        });
    }
    for item in &items {
        let name = plan.events.iter().find(|e| e.id == item.event).map_or_else(String::new, |e| e.name.clone());
        // A sale is spending only when it does not cover its debt; otherwise its proceeds are money
        // in, recorded as income when they have no account to land in (§5.7).
        let direction = match &item.kind {
            ItemKind::LumpIn { .. } => StreamDirection::Income,
            ItemKind::Sale { outcome, .. } if outcome.net_proceeds >= 0.0 => StreamDirection::Income,
            _ => StreamDirection::Expense,
        };
        if !lines.iter().any(|l| l.id == item.event && l.direction == direction) {
            lines.push(StreamInfo { id: item.event.clone(), name, direction });
        }
    }
    for (_, lump) in &entitlements.lumps {
        if !lines.iter().any(|l| l.id == lump.entitlement) {
            let name = plan
                .entitlements
                .iter()
                .find(|e| e.entitlement.id == lump.entitlement)
                .map_or_else(String::new, |e| e.entitlement.name.clone());
            lines.push(StreamInfo { id: lump.entitlement.clone(), name, direction: StreamDirection::Income });
        }
    }

    let known_years: Vec<i32> = figures.known.keys().copied().collect();
    let figures_known = match (known_years.first(), known_years.last()) {
        (Some(first), Some(last)) => *first..=*last,
        // No known year: an empty range.
        _ => RangeInclusive::new(1, 0),
    };
    let roles = pack.kinds().iter().map(|k| (k.id.clone(), k.role)).collect();
    let mut run = PreparedRun {
        plan: plan.clone(),
        pack: pack.id(),
        rules,
        fiscal,
        figures_known,
        figures_edited: figures.edited,
        prices: curve,
        price_level,
        stresses,
        timeline,
        periods,
        streams,
        stream_factors: settled.lowered.stream_factors.clone(),
        contributions,
        contribution_factors: settled.lowered.contribution_factors.clone(),
        one_time,
        items,
        lumps: entitlements.lumps.clone(),
        entitlement_effects: entitlements.effects,
        accounts,
        setups,
        properties,
        debts,
        deaths,
        retirements,
        step_down,
        sweep_from,
        reinvest_into,
        moves,
        annuities,
        conversions,
        drawdown,
        roles,
        warnings,
        lines,
        guardrail: None,
    };
    // The spending rule measures a path against the deterministic projection of this run, which
    // needs the rest of the run built (§7.9).
    spending::attach(&mut run);
    Ok(run)
}

/// A borrowed return model, so a caller's `&dyn ReturnModel` can sit inside `ScriptedReturns`.
struct Borrowed<'a>(&'a dyn ReturnModel);

impl ReturnModel for Borrowed<'_> {
    fn returns_for(&self, period: usize, path: u64) -> crate::model::assumptions::StrategyRates {
        self.0.returns_for(period, path)
    }
}

/// Runs one path of a prepared run (P1): the §7.1 pipeline over every period of the grid. Pure:
/// the run is untouched, and the same run, return model and path always give the same projection.
/// `returns` gives yearly rates; a stress sequence's periods take its scripted returns instead
/// (§7.5), and a stub period takes its share of the year's return.
pub fn simulate(run: &PreparedRun, returns: &dyn ReturnModel, path: u64) -> Projection {
    if run.stresses.is_empty() {
        return period::run_path(run, returns, path);
    }
    let scripted = ScriptedReturns::new(
        Borrowed(returns),
        run.plan.start,
        run.fiscal,
        run.stresses.clone(),
        run.price_level.clone(),
    );
    period::run_path(run, &scripted, path)
}

/// The fresh pack state a path starts from: `initial_state` with the entitlements' effects.
pub(crate) fn opening_state(run: &PreparedRun) -> PackState {
    let mut state = run.rules.initial_state();
    run.rules.apply(&mut state, &run.entitlement_effects);
    state
}

/// What a growth rule and the price level make of `amount` grown `from` years after the plan start
/// over `years` (re-exported for the period loop).
pub(crate) fn grown(rule: GrowthRule, prices: &PriceCurve, from: f64, years: f64) -> f64 {
    crate::model::stream::growth_factor(rule, prices, from, years)
}

/// Boundaries the loop needs at run time: the month a person's `AtDeath` falls.
pub(crate) fn after_death(run: &PreparedRun, who: &PersonId) -> Option<YearMonth> {
    run.deaths.iter().find(|(p, _)| p == who).map(|(_, d)| d.add_months(1))
}

/// The return rate of an allocation (ported `StrategyRates::rate_for`).
pub(crate) fn rate_for(rates: &crate::model::assumptions::StrategyRates, allocation: AllocationRef) -> f64 {
    match allocation {
        AllocationRef::VeryAggressive => rates.very_aggressive,
        AllocationRef::Aggressive => rates.aggressive,
        AllocationRef::Moderate => rates.moderate,
        AllocationRef::Conservative => rates.conservative,
        AllocationRef::VeryConservative => rates.very_conservative,
        AllocationRef::FixedRate(rate) => rate,
    }
}
