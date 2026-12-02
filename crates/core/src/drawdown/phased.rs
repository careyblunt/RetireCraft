// Ported from `crates/engine/src/strategies/phased.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the fallback order is by `Role`, and an account's `Access` says whether it is penalty
// free, penalised or closed; a phase starts at a month the caller resolves (a boundary through
// the timeline, `AccessOpens` through the pack's `access`); the income target is a pack
// `FillTarget` sized by `Rules::target_room`, so the stage that traded pre-tax for brokerage
// money by gain fraction, the split of one account into contributions and earnings, and the
// overrun reasons of a country's income measure are left to that country's pack; each trial runs through
// `Rules::characterise` on a scratch copy of pack state (C1). The differences are listed in the pull request.
//
//! The phased drawdown waterfall (docs/07 §7.2, §7.4): a shortfall paid down an ordered stack of
//! accounts, instead of by every account in proportion to its balance. Fill-to-target is
//! generic: the core asks the pack how far a target is (`Rules::target_room`). Issue #31 owns this
//! file.
//!
//! A withdrawal is a **waterfall over tranches**. A tranche is a slice of one or more accounts'
//! balances with a capacity; a gross amount fills the first tranche to capacity, then the second,
//! and so on. Within a tranche the draw is split across its accounts in proportion to their share
//! of it. The tranches, in order:
//!
//! 1. **The stack**, entry by entry, down to each entry's floor.
//! 2. **The fallback**: every drawable account the stack does not name, so a stack that runs dry
//!    never reports the plan as failing while money remains. Penalty-free money first, then
//!    penalised money, and within each by role: cash, taxable, pre-tax pension, tax-free wrapper,
//!    health wrapper, other. A closed account is never drawn.
//! 3. **The floors**, in stack order. A floor holds until everything else is spent and is then
//!    released rather than kept.
//!
//! A waterfall is continuous and non-decreasing in the gross, which is what `gross_up` needs, and
//! it never draws an account past its balance.
//!
//! **A fill target** replaces the stack. In order:
//!
//! 1. **Fill to the target** with penalty-free pre-tax money (of the named person's accounts, if
//!    the phase names one). The stage's capacity is the largest draw after which `target_room`
//!    still reports room: the pack decides how much of a withdrawal is income for the target, so
//!    the core finds the draw by bisection on the pack's own answer rather than assuming one.
//! 2. **Money that is not pension income**: cash, taxable, tax-free wrapper, health wrapper, other.
//! 3. **Over the target**: the rest of the penalty-free pre-tax money.
//! 4. **Penalised money**, last, in the fallback's role order.
//!
//! The target is soft for the reason a floor is: a year that cannot stay under it goes over, and
//! says so through `Withdrawal::target_missed`.
//!
//! **Phases.** Each phase runs from its start month to the next phase's. A period a phase boundary
//! falls inside is split at the month: the need is divided by the months each phase covers, and
//! each part is drawn down its own phase's order, the second stacked on the income and the state
//! of the first so the period still meets the tax schedule once. A fill-target part draws
//! **last**, so the room it steers by already counts the year's other draws.

use crate::issue::Issue;
use crate::juris::{Access, TargetScope, TargetSpec};
use crate::model::account::Role;
use crate::model::drawdown::{DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackSource};
use crate::model::ids::{PersonId, PhaseId, TargetId};
use crate::solve::{DrawAccount, Settlement, TargetMiss, TargetOverrun, Withdrawal, characterise_all, gross_up};
use crate::time::YearMonth;

use super::DrawdownStrategy;

/// The fallback's role order: cash that is already taxed, then the account whose draws are taxed
/// as gains, then pension income, then the tax-free wrappers last so they keep compounding the
/// longest.
const FALLBACK_ORDER: [Role; 6] =
    [Role::Cash, Role::Taxable, Role::PreTaxPension, Role::TaxFreeWrapper, Role::HealthWrapper, Role::Other];

/// Room under a target at or below this counts as none: `target_room` never reports a negative
/// number, so a filled target reads as zero to rounding.
const ROOM_EPS: f64 = 1e-9;

/// One stack entry.
#[derive(Debug)]
struct Rung {
    source: StackSource,
    /// In plan-start money; multiplied by the settlement's `floor_factor`.
    floor: f64,
}

/// A phase's order.
#[derive(Debug)]
enum Rule {
    Stack(Vec<Rung>),
    FillTarget { target: TargetId, person: Option<PersonId> },
}

#[derive(Debug)]
struct Phase {
    id: PhaseId,
    /// The month it takes over from the phase before.
    start: YearMonth,
    rule: Rule,
}

/// A slice of balances drawn together.
struct Tranche {
    /// `(account index, share)`: the draw is split by share.
    members: Vec<(usize, f64)>,
    capacity: f64,
    /// The rung whose floor this is, for a floor-release tranche.
    releases: Option<usize>,
    /// Drawing here takes pension income past a fill target.
    over_target: bool,
}

impl Tranche {
    fn of(members: Vec<(usize, f64)>) -> Self {
        let capacity = members.iter().map(|(_, share)| share).sum();
        Tranche { members, capacity, releases: None, over_target: false }
    }
}

/// The phased policy, resolved.
#[derive(Debug)]
pub struct PhasedDrawdown {
    /// In start order.
    phases: Vec<Phase>,
}

impl PhasedDrawdown {
    /// `Ok(None)` for a policy that is not `Phased`; otherwise as [`PhasedDrawdown::new`].
    pub fn from_policy(
        policy: &DrawdownPolicy,
        targets: &[TargetSpec],
        start_of: impl FnMut(&PhaseStart) -> Option<YearMonth>,
    ) -> Result<Option<Self>, Vec<Issue>> {
        match policy {
            DrawdownPolicy::Proportional => Ok(None),
            DrawdownPolicy::Phased(phases) => Self::new(phases, targets, start_of).map(Some),
        }
    }

    /// Resolves `phases`. `targets` is the pack's list (`Rules::targets`): a `FillTarget` must
    /// name one of them, with a person if the target is person-scoped and with none if it is the
    /// household's, or the policy is refused with an issue for each phase at fault.
    ///
    /// `start_of` turns a phase's start into a month: the caller resolves a boundary through the
    /// timeline, and `AccessOpens(kind)` through the pack's `access` (see [`first_month_where`]).
    /// A phase whose start cannot be resolved drops out; validation refuses one. Phases then run
    /// in the order of their months, and two that start in the same month leave the one listed
    /// later in force.
    ///
    /// A stack's `Account` entry names one account and a `Kind` entry every account of that kind
    /// no earlier entry named, when the withdrawal is made, so an account whose kind changed (a
    /// survivor's) follows its new kind. An account named twice is drawn where it is first named.
    pub fn new(
        phases: &[DrawdownPhase],
        targets: &[TargetSpec],
        mut start_of: impl FnMut(&PhaseStart) -> Option<YearMonth>,
    ) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        for (i, phase) in phases.iter().enumerate() {
            let PhaseRule::FillTarget { target, person } = &phase.rule else { continue };
            let problem = |code: &str, message: &str| Issue {
                code: format!("drawdown.{code}"),
                path: format!("drawdown.phases[{i}].rule"),
                message: message.to_owned(),
                citation: None,
            };
            match targets.iter().find(|t| &t.id == target) {
                None => issues.push(problem("unknown_target", "The pack has no such target")),
                Some(spec) => match (spec.scope, person) {
                    (TargetScope::Person, None) => {
                        issues.push(problem("target_needs_person", "This target is a person's: name whose"))
                    }
                    (TargetScope::Household, Some(_)) => {
                        issues.push(problem("target_is_household", "This target is the household's: name no person"))
                    }
                    _ => {}
                },
            }
        }
        if !issues.is_empty() {
            return Err(issues);
        }
        let mut phases: Vec<Phase> = phases
            .iter()
            .filter_map(|phase| {
                let start = start_of(&phase.start)?;
                let rule = match &phase.rule {
                    PhaseRule::FillTarget { target, person } => {
                        Rule::FillTarget { target: target.clone(), person: person.clone() }
                    }
                    PhaseRule::Stack => Rule::Stack(
                        phase
                            .stack
                            .iter()
                            .map(|e| Rung { source: e.source.clone(), floor: e.floor.max(0.0) })
                            .collect(),
                    ),
                };
                Some(Phase { id: phase.id.clone(), start, rule })
            })
            .collect();
        phases.sort_by_key(|phase| phase.start);
        Ok(PhasedDrawdown { phases })
    }

    /// The phase in force in `month`: the last to start on or before it. The first phase also
    /// covers anything earlier.
    fn phase_at(&self, month: YearMonth) -> Option<usize> {
        match self.phases.iter().rposition(|phase| phase.start <= month) {
            Some(i) => Some(i),
            None if self.phases.is_empty() => None,
            None => Some(0),
        }
    }

    /// The phases `[start, end)` falls in, each with the months of it that phase covers.
    fn segments(&self, start: YearMonth, end: YearMonth) -> Vec<(usize, YearMonth, YearMonth)> {
        let mut out = Vec::new();
        let mut from = start;
        while from < end {
            let Some(i) = self.phase_at(from) else { break };
            let to = self.phases.get(i + 1).map_or(end, |next| next.start.min(end));
            if to <= from {
                break;
            }
            out.push((i, from, to));
            from = to;
        }
        out
    }

    fn withdraw_in(
        &self,
        phase: Option<&Phase>,
        s: &Settlement,
        net_needed: f64,
        accounts: &mut [DrawAccount],
    ) -> Withdrawal {
        match phase.map(|p| (&p.rule, p)) {
            Some((Rule::FillTarget { target, person }, p)) => {
                withdraw_fill(&p.id, target, person.as_ref(), s, net_needed, accounts)
            }
            Some((Rule::Stack(rungs), _)) => withdraw_stack(rungs, s, net_needed, accounts),
            // No phase at all: the fallback order, so a withdrawal is never silently skipped.
            None => withdraw_stack(&[], s, net_needed, accounts),
        }
    }
}

impl DrawdownStrategy for PhasedDrawdown {
    fn withdraw(&self, s: &Settlement, net_needed: f64, accounts: &mut [DrawAccount]) -> Withdrawal {
        let (start, end) = (s.ctx.start, s.ctx.end);
        let mut segments = self.segments(start, end);
        match segments.as_slice() {
            [] => return self.withdraw_in(None, s, net_needed, accounts),
            [(phase, _, _)] => return self.withdraw_in(self.phases.get(*phase), s, net_needed, accounts),
            _ => {}
        }

        // A fill target steers by the year's income, so its part of the year draws after the rest.
        // A stable sort: a year with no target keeps its order.
        segments.sort_by_key(|&(phase, _, _)| {
            self.phases.get(phase).is_some_and(|p| matches!(p.rule, Rule::FillTarget { .. }))
        });

        // A phase boundary inside the period: each phase draws for its own months, and the next
        // part stacks on the income and the pack state the one before left.
        let months = start.months_until(end) as f64;
        let mut total = Withdrawal::none(s.base, s.ctx.state);
        for (phase, from, to) in segments {
            let share = from.months_until(to) as f64 / months;
            let part = s.then(&total.income, &total.state);
            let result = self.withdraw_in(self.phases.get(phase), &part, net_needed * share, accounts);
            total.income = result.income;
            total.state = result.state;
            for (id, amount) in result.gross_by_account {
                *total.gross_by_account.entry(id).or_insert(0.0) += amount;
            }
            total.tax += result.tax;
            total.penalty += result.penalty;
            total.net += result.net;
            total.warnings.extend(result.warnings);
            total.used_bisection |= result.used_bisection;
            for id in result.floors_released {
                if !total.floors_released.contains(&id) {
                    total.floors_released.push(id);
                }
            }
            // A later part saw more of the year, so its verdict wins.
            if result.target_missed.is_some() {
                total.target_missed = result.target_missed;
            }
        }
        total
    }

    fn phase(&self, month: YearMonth) -> Option<&str> {
        self.phase_at(month).and_then(|i| self.phases.get(i)).map(|p| p.id.as_str())
    }
}

/// The first month in `[from, to)` for which `opens` holds: how the caller resolves
/// `PhaseStart::AccessOpens(kind)`. The closure asks the pack's `access` about the accounts of
/// that kind as they stand in that month and says whether they are open without penalty.
pub fn first_month_where(
    from: YearMonth,
    to: YearMonth,
    mut opens: impl FnMut(YearMonth) -> bool,
) -> Option<YearMonth> {
    let mut month = from;
    while month < to {
        if opens(month) {
            return Some(month);
        }
        month = month.add_months(1);
    }
    None
}

fn is_penalised(account: &DrawAccount) -> bool {
    matches!(account.access, Access::Penalised { .. })
}

/// The tranches of one period's withdrawal down a stack, from the balances as they stand when it
/// starts.
fn stack_tranches(rungs: &[Rung], accounts: &[DrawAccount], floor_factor: f64) -> Vec<Tranche> {
    let mut claimed = vec![false; accounts.len()];
    let mut out = Vec::new();
    let mut floors = Vec::new();
    for (rung_index, rung) in rungs.iter().enumerate() {
        let mut members: Vec<(usize, f64)> = Vec::new();
        for (i, account) in accounts.iter().enumerate() {
            let named = match &rung.source {
                StackSource::Account(id) => &account.id == id,
                StackSource::Kind(kind) => &account.kind == kind,
            };
            let free = claimed.get(i).is_some_and(|c| !*c);
            if named && free {
                if let Some(c) = claimed.get_mut(i) {
                    *c = true;
                }
                if account.drawable() {
                    members.push((i, account.balance));
                }
            }
        }
        let total: f64 = members.iter().map(|(_, b)| b).sum();
        let floor = (rung.floor * floor_factor).min(total);
        out.push(Tranche { members: members.clone(), capacity: total - floor, releases: None, over_target: false });
        floors.push(Tranche { members, capacity: floor, releases: Some(rung_index), over_target: false });
    }

    // The fallback, as (penalised?, role) groups.
    let n = FALLBACK_ORDER.len();
    let mut groups: Vec<Vec<(usize, f64)>> = vec![Vec::new(); 2 * n];
    for (i, account) in accounts.iter().enumerate() {
        if claimed.get(i).copied().unwrap_or(true) || !account.drawable() {
            continue;
        }
        let position = FALLBACK_ORDER.iter().position(|r| *r == account.role).unwrap_or(n - 1);
        if let Some(group) = groups.get_mut(usize::from(is_penalised(account)) * n + position) {
            group.push((i, account.balance));
        }
    }
    out.extend(groups.into_iter().filter(|g| !g.is_empty()).map(Tranche::of));

    out.extend(floors);
    out.retain(|t| t.capacity > 0.0);
    out
}

/// Adds to `out` (parallel to the accounts) the draw that `gross` makes down the waterfall.
fn pour(tranches: &[Tranche], gross: f64, out: &mut [f64]) {
    let mut remaining = gross;
    for tranche in tranches {
        if remaining <= 0.0 {
            break;
        }
        let take = remaining.min(tranche.capacity);
        let shares: f64 = tranche.members.iter().map(|(_, s)| s).sum();
        if shares > 0.0 {
            for &(i, share) in &tranche.members {
                if let Some(slot) = out.get_mut(i) {
                    *slot += take * share / shares;
                }
            }
        }
        remaining -= take;
    }
}

/// The fixed order `characterise` is called in: the drawdown order (the tranches in turn, each
/// by account id), then every other account by id.
fn fixed_order<'t>(accounts: &[DrawAccount], tranches: impl Iterator<Item = &'t [(usize, f64)]>) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::with_capacity(accounts.len());
    let mut seen = vec![false; accounts.len()];
    let id_of = |i: usize| accounts.get(i).map(|a| &a.id);
    let mut push_all = |mut indices: Vec<usize>, order: &mut Vec<usize>| {
        indices.sort_by(|&a, &b| id_of(a).cmp(&id_of(b)));
        for i in indices {
            if let Some(s) = seen.get_mut(i)
                && !*s
            {
                *s = true;
                order.push(i);
            }
        }
    };
    for members in tranches {
        push_all(members.iter().map(|&(i, _)| i).collect(), &mut order);
    }
    push_all((0..accounts.len()).collect(), &mut order);
    order
}

fn withdraw_stack(rungs: &[Rung], s: &Settlement, net_needed: f64, accounts: &mut [DrawAccount]) -> Withdrawal {
    let tranches = stack_tranches(rungs, accounts, s.floor_factor);
    let available: f64 = tranches.iter().map(|t| t.capacity).sum();
    if net_needed <= 0.0 || available <= 0.0 {
        return Withdrawal::none(s.base, s.ctx.state);
    }

    let order = fixed_order(accounts, tranches.iter().map(|t| t.members.as_slice()));
    let ids: Vec<_> = accounts.iter().map(|a| a.id.clone()).collect();
    let mut result = gross_up(s, net_needed, available, accounts, &order, |gross, out| {
        out.fill(0.0);
        pour(&tranches, gross, out);
    });

    // Which floors the final gross reached: every release tranche the waterfall got to.
    let gross: f64 = result.gross_by_account.values().sum();
    let mut poured = 0.0;
    for tranche in &tranches {
        if poured >= gross - available * 1e-12 {
            break;
        }
        if tranche.releases.is_some() {
            for id in tranche.members.iter().filter_map(|(i, _)| ids.get(*i)) {
                if !result.floors_released.contains(id) {
                    result.floors_released.push(id.clone());
                }
            }
        }
        poured += tranche.capacity;
    }
    result
}

/// Spreads `amount` over `members` in proportion to their balances, into `out`.
fn spread(members: &[(usize, f64)], amount: f64, out: &mut [f64]) {
    let total: f64 = members.iter().map(|(_, b)| b).sum();
    if amount > 0.0 && total > 0.0 {
        for &(i, b) in members {
            if let Some(slot) = out.get_mut(i) {
                *slot += amount * b / total;
            }
        }
    }
}

/// What a withdrawal took from an account.
fn drawn_from(result: &Withdrawal, account: &DrawAccount) -> f64 {
    result.gross_by_account.get(&account.id).copied().unwrap_or(0.0)
}

fn withdraw_fill(
    phase: &PhaseId,
    target: &TargetId,
    person: Option<&PersonId>,
    s: &Settlement,
    net_needed: f64,
    accounts: &mut [DrawAccount],
) -> Withdrawal {
    // Stage 1's members: penalty-free pre-tax money, of the named person's accounts if one is named.
    let fill: Vec<(usize, f64)> = accounts
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            a.drawable()
                && a.access == Access::Open
                && a.role == Role::PreTaxPension
                && person.is_none_or(|p| &a.owner == p)
        })
        .map(|(i, a)| (i, a.balance))
        .collect();
    let fill_total: f64 = fill.iter().map(|(_, b)| b).sum();

    // Stages 2 to 4. The pre-tax money stage 1 leaves, with the pre-tax money it does not name,
    // goes over the target.
    let mut non_pension: Vec<Vec<(usize, f64)>> = vec![Vec::new(); FALLBACK_ORDER.len()];
    let mut other_pretax: Vec<(usize, f64)> = Vec::new();
    let mut penalised: Vec<Vec<(usize, f64)>> = vec![Vec::new(); FALLBACK_ORDER.len()];
    for (i, account) in accounts.iter().enumerate() {
        if !account.drawable() {
            continue;
        }
        let position = FALLBACK_ORDER.iter().position(|r| *r == account.role).unwrap_or(FALLBACK_ORDER.len() - 1);
        let group = if is_penalised(account) {
            penalised.get_mut(position)
        } else if account.role == Role::PreTaxPension {
            if !fill.iter().any(|(f, _)| *f == i) {
                other_pretax.push((i, account.balance));
            }
            None
        } else {
            non_pension.get_mut(position)
        };
        if let Some(group) = group {
            group.push((i, account.balance));
        }
    }

    // How much stage 1 can supply: the largest draw after which the pack still reports room.
    let mut fill_order = fixed_order(accounts, std::iter::once(fill.as_slice()));
    let room_after = |draw: f64, accounts: &[DrawAccount], order: &[usize]| {
        let mut amounts = vec![0.0; accounts.len()];
        spread(&fill, draw, &mut amounts);
        let done = characterise_all(s, accounts, order, &amounts);
        s.rules.target_room(&s.ctx_on(&done.state), target, person, &done.income)
    };
    let capacity = if fill_total <= 0.0 || room_after(0.0, accounts, &fill_order) <= ROOM_EPS {
        0.0
    } else if room_after(fill_total, accounts, &fill_order) > ROOM_EPS {
        fill_total
    } else {
        let (mut lo, mut hi) = (0.0, fill_total);
        for _ in 0..100 {
            if hi - lo <= 1e-12 * fill_total.max(1.0) {
                break;
            }
            let mid = 0.5 * (lo + hi);
            if room_after(mid, accounts, &fill_order) > ROOM_EPS {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    };

    let left = if fill_total > 0.0 { 1.0 - capacity / fill_total } else { 0.0 };
    let over: Vec<(usize, f64)> =
        fill.iter().map(|&(i, b)| (i, b * left)).filter(|(_, b)| *b > 0.0).chain(other_pretax).collect();

    let mut rest: Vec<Tranche> = Vec::new();
    for (position, role) in FALLBACK_ORDER.iter().enumerate() {
        if *role != Role::PreTaxPension
            && let Some(members) = non_pension.get(position)
        {
            rest.push(Tranche::of(members.clone()));
        }
    }
    rest.push(Tranche { over_target: true, ..Tranche::of(over) });
    for (position, role) in FALLBACK_ORDER.iter().enumerate() {
        if let Some(members) = penalised.get(position) {
            rest.push(Tranche { over_target: *role == Role::PreTaxPension, ..Tranche::of(members.clone()) });
        }
    }
    rest.retain(|t| t.capacity > 0.0);

    let available = capacity + rest.iter().map(|t| t.capacity).sum::<f64>();
    if net_needed <= 0.0 || available <= 0.0 {
        return Withdrawal::none(s.base, s.ctx.state);
    }

    fill_order =
        fixed_order(accounts, std::iter::once(fill.as_slice()).chain(rest.iter().map(|t| t.members.as_slice())));
    let before = accounts.to_vec();
    let mut result = gross_up(s, net_needed, available, accounts, &fill_order, |gross, out| {
        out.fill(0.0);
        let first = gross.min(capacity);
        pour(&rest, gross - first, out);
        spread(&fill, first, out);
    });

    // Did the draw reach money that adds pension income past the target?
    let gross: f64 = result.gross_by_account.values().sum();
    let mut reached = capacity;
    let mut missed = false;
    for tranche in &rest {
        if tranche.over_target && gross > reached + ROOM_EPS {
            missed = true;
        }
        reached += tranche.capacity;
    }
    // Did money that is not pension income already use the room stage 1 was sized for? Stage 1
    // sees pension draws alone, so the other draws are tried on their own against the base.
    let room_base = s.rules.target_room(&s.ctx, target, person, s.base);
    if !missed && gross > capacity + ROOM_EPS {
        let mut other = vec![0.0; before.len()];
        for (amount, account) in other.iter_mut().zip(&before) {
            if account.role != Role::PreTaxPension {
                *amount = drawn_from(&result, account);
            }
        }
        let alone = characterise_all(s, &before, &fill_order, &other);
        let room_other = s.rules.target_room(&s.ctx_on(&alone.state), target, person, &alone.income);
        let tax_other = s.rules.tax(&s.ctx_on(&alone.state), &alone.income).total;
        let tax_base = s.rules.tax(&s.ctx, s.base).total;
        let pension_used = room_base - room_after(capacity.min(gross), &before, &fill_order);
        let other_used = room_base - room_other;
        missed = pension_used + other_used > room_base + ROOM_EPS
            || (room_base <= ROOM_EPS && tax_other > tax_base + ROOM_EPS);
    }
    if missed {
        result.target_missed = Some(TargetMiss {
            phase: phase.clone(),
            target: target.clone(),
            reason: if room_base <= ROOM_EPS { TargetOverrun::OtherIncome } else { TargetOverrun::RanOut },
        });
    }
    result
}
