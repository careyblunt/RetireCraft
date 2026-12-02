// Ported from `solve` and `gross_up` in `crates/engine/src/strategies/drawdown.rs`, and from
// `bracket_tax` in `crates/engine/src/model/tax_profile.rs`, in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the account state is `DrawAccount`, with a pack kind, a role and an `Access`; a
// withdrawal is taxed through `Rules::characterise` and `Rules::tax`, not through a country's
// income type; each trial works on a scratch copy of pack state (C1); the early-withdrawal
// penalty comes from `Access::Penalised` and is reported apart from the tax; `bracket_tax` gives
// zero for a NaN income and has no `ts-rs` or serde derives. The country-specific half of
// `drawdown.rs` (`income_with`, the early-access dates, the ordering of one account's basis, the
// penalty constant) is left to the packs.
//
//! The gross-up solver: how much to withdraw to meet a period's need after tax (docs/07 §6.3,
//! §7.1 step 9, §7.2), and `bracket_tax`, a neutral helper for packs (Appendix A).
//!
//! Each trial of the solver starts from a scratch copy of the pack state as it stood when settle
//! began, calls `characterise` for each withdrawal in a fixed order (the drawdown order, then
//! account id) applying each result's effects to the copy, then calls `tax` with the copy. Only
//! the final trial's copy is kept (C1, §6.1 "State within a period"), so the answer does not
//! depend on how many trials ran or where the first guess was.

use std::collections::BTreeMap;

use crate::income::{Character, IncomeBreakdown};
use crate::issue::Warning;
use crate::juris::{Access, AccountView, IncomeParts, PeriodCtx, Rules};
use crate::model::account::Role;
use crate::model::ids::{AccountId, KindId, PersonId, PhaseId, TargetId};
use crate::pack_data::{PackData, PackState};

/// One rung of a progressive schedule: `rate` applies to income up to `up_to`; `None` is the
/// last, unbounded rung (ported `TaxBracket`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaxBracket {
    /// The top of the rung, or `None` for the last one.
    pub up_to: Option<f64>,
    /// The marginal rate within the rung, as a fraction.
    pub rate: f64,
}

/// Applies a progressive schedule to `taxable_income`, already net of any allowance. `brackets`
/// are in ascending order of `up_to`, with `None` only last. Zero for no income or a NaN.
pub fn bracket_tax(taxable_income: f64, brackets: &[TaxBracket]) -> f64 {
    if taxable_income.is_nan() || taxable_income <= 0.0 {
        return 0.0;
    }
    let mut tax = 0.0;
    let mut lower = 0.0;
    for bracket in brackets {
        let upper = bracket.up_to.unwrap_or(f64::INFINITY);
        if taxable_income <= lower {
            break;
        }
        let taxed_in_bracket = taxable_income.min(upper) - lower;
        tax += taxed_in_bracket.max(0.0) * bracket.rate;
        lower = upper;
    }
    tax
}

/// The gross withdrawal whose net covers `net_needed`: the `gross` with `gross - cost(gross) =
/// net_needed`, capped at `available`. See [`solve_from`].
pub fn solve(net_needed: f64, available: f64, cost: impl FnMut(f64) -> f64) -> f64 {
    solve_from(net_needed, available, net_needed, cost)
}

/// [`solve`] with a chosen first guess.
///
/// First the fixed-point iteration `gross = net_needed + cost(gross)`, which converges when the
/// cost rises more slowly than the gross. A band that pins income can make the cost fall faster
/// than a unit per unit, and the iteration then oscillates (§6.3): when it exhausts its
/// rounds, bisection on `[net_needed, available]` finds the one answer, since `gross -
/// cost(gross)` is continuous and increasing wherever no marginal rate reaches 100%. Bisection
/// tolerates a taper. It returns the upper end of its bracket: the smallest gross found whose net
/// covers the need, which is also the defined answer at a discontinuity.
///
/// The answer is the same from any `first_guess`, up to the tolerance.
pub fn solve_from(net_needed: f64, available: f64, first_guess: f64, mut cost: impl FnMut(f64) -> f64) -> f64 {
    let tolerance = 1e-12 * net_needed.max(1.0);
    let mut gross = first_guess;
    for _ in 0..100 {
        let next = (net_needed + cost(gross)).min(available);
        if (next - gross).abs() < tolerance {
            return next;
        }
        gross = next;
    }

    let mut lo = net_needed.min(available);
    let mut hi = available;
    if hi - cost(hi) < net_needed {
        // Even everything the strategy can supply falls short: depletion.
        return hi;
    }
    for _ in 0..200 {
        if hi - lo <= tolerance {
            break;
        }
        let mid = 0.5 * (lo + hi);
        if mid - cost(mid) < net_needed {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// An account as settle draws on it: the mutable, mid-period view the pipeline lends the
/// drawdown (ported `AccountState`, with the pack's kind, role and access in place of the
/// country's account type and early-access shares).
#[derive(Clone, Debug)]
pub struct DrawAccount {
    /// Its id.
    pub id: AccountId,
    /// Its owner.
    pub owner: PersonId,
    /// Its pack kind.
    pub kind: KindId,
    /// Its role.
    pub role: Role,
    /// The balance at this point in the period.
    pub balance: f64,
    /// The cost basis, where the role has one. A withdrawal returns it in proportion.
    pub cost_basis: Option<f64>,
    /// Its pack facts.
    pub pack: PackData,
    /// What `Rules::access` said for this period (§7.1 step 6).
    pub access: Access,
}

impl DrawAccount {
    /// The account as a hook sees it.
    pub fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: self.role,
            balance: self.balance,
            cost_basis: self.cost_basis,
            pack: &self.pack,
        }
    }

    /// Whether money can be drawn: funded, and not closed.
    pub fn drawable(&self) -> bool {
        self.balance > 0.0 && self.access != Access::Closed
    }

    /// The penalty rate a draw bears; zero when none.
    pub(crate) fn penalty_rate(&self) -> f64 {
        match self.access {
            Access::Penalised { rate } => rate.max(0.0),
            Access::Open | Access::Closed => 0.0,
        }
    }

    /// Takes `amount` out: the balance falls (to exactly zero, not a float residue) and the cost
    /// basis falls in proportion.
    fn take(&mut self, amount: f64) {
        if let Some(basis) = self.cost_basis {
            let recovered = if self.balance > 0.0 { basis * (amount / self.balance) } else { 0.0 };
            self.cost_basis = Some((basis - recovered).max(0.0));
        }
        let remaining = self.balance - amount;
        self.balance = if remaining > 0.0 { remaining } else { 0.0 };
    }
}

/// What a settle step needs besides the accounts.
#[derive(Clone, Copy)]
pub struct Settlement<'a> {
    /// The pack's rules.
    pub rules: &'a dyn Rules,
    /// The period; `ctx.state` is the pack state as it stands when the withdrawal starts.
    pub ctx: PeriodCtx<'a>,
    /// The period's income before the withdrawal: the income the caller has already taxed. A
    /// withdrawal stacks on it, so it is taxed at the household's real marginal rate.
    pub base: &'a IncomeBreakdown,
    /// What prices have risen by from the plan's start to this period, which a floor in
    /// plan-start money is multiplied by (`PriceCurve::growth(0, years)`).
    pub floor_factor: f64,
    /// The solver's first guess at the gross; `None` starts at the need. The answer does not
    /// depend on it (§6.1 pack test).
    pub first_guess: Option<f64>,
}

impl<'a> Settlement<'a> {
    /// The same settlement on a later income and state: a second part of a split period stacks
    /// on the first.
    pub(crate) fn then<'b>(&self, base: &'b IncomeBreakdown, state: &'b PackState) -> Settlement<'b>
    where
        'a: 'b,
    {
        Settlement { rules: self.rules, ctx: PeriodCtx { state, ..self.ctx }, base, ..*self }
    }

    /// The period's context on a scratch copy of the state.
    pub(crate) fn ctx_on<'b>(&self, state: &'b PackState) -> PeriodCtx<'b>
    where
        'a: 'b,
    {
        PeriodCtx { state, ..self.ctx }
    }
}

/// Why a fill target was not kept to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetOverrun {
    /// Other income had already reached the target before the phase drew.
    OtherIncome,
    /// The phase's own draws, or the need, went past it.
    RanOut,
}

/// A period in which a fill-target phase drew and the draw still went over its target.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetMiss {
    /// The phase.
    pub phase: PhaseId,
    /// The pack's target.
    pub target: TargetId,
    /// Why.
    pub reason: TargetOverrun,
}

/// What a withdrawal came to.
#[derive(Debug)]
pub struct Withdrawal {
    /// Gross amount taken from each account.
    pub gross_by_account: BTreeMap<AccountId, f64>,
    /// The **marginal** tax the withdrawal costs: the period's bill with it stacked on the base,
    /// minus the bill on the base alone. The caller has already paid the tax on the base.
    pub tax: f64,
    /// The early-withdrawal penalties, apart from `tax`.
    pub penalty: f64,
    /// Net cash after tax and penalty. Falls short of the need when the accounts run out.
    pub net: f64,
    /// The period's income with the withdrawal stacked on the base: what the tax was assessed on.
    /// The base itself when nothing was drawn.
    pub income: IncomeBreakdown,
    /// Pack state after the withdrawal: the final trial's scratch copy (C1). The caller makes it
    /// the period's state.
    pub state: PackState,
    /// Warnings from the final trial's `characterise` calls, and any negative part zeroed.
    pub warnings: Vec<Warning>,
    /// Accounts whose held-back floor the withdrawal had to dip into, in the order released.
    pub floors_released: Vec<AccountId>,
    /// A fill-target phase drew and the draw still went over its target.
    pub target_missed: Option<TargetMiss>,
}

impl Withdrawal {
    /// A withdrawal of nothing: the income is still the base and the state is unchanged.
    pub fn none(base: &IncomeBreakdown, state: &PackState) -> Self {
        Withdrawal {
            gross_by_account: BTreeMap::new(),
            tax: 0.0,
            penalty: 0.0,
            net: 0.0,
            income: base.clone(),
            state: state.clone(),
            warnings: Vec::new(),
            floors_released: Vec::new(),
            target_missed: None,
        }
    }
}

/// Adds a hook's parts to `income`. A part may be negative only for a gain: any other negative
/// part is zeroed and reported as `negative_income_part` (§6.1, R5).
pub fn add_parts(
    income: &mut IncomeBreakdown,
    parts: IncomeParts,
    period: usize,
    account: &AccountId,
    warnings: &mut Vec<Warning>,
) {
    warnings.extend(parts.warnings);
    for (person, character, amount) in parts.parts {
        let may_be_negative = matches!(character, Character::RealisedGain | Character::PropertyGain);
        let amount = if amount < 0.0 && !may_be_negative {
            warnings.push(Warning {
                code: "negative_income_part",
                period: Some(period),
                person: Some(person.clone()),
                account: Some(account.clone()),
                data: serde_json::json!({ "character": String::from(character.clone()), "amount": amount }),
            });
            0.0
        } else {
            amount
        };
        *income.by_person.entry(person).or_default().entry(character).or_insert(0.0) += amount;
    }
}

/// The result of calling `characterise` for a set of withdrawals on a scratch copy of the state.
pub(crate) struct Characterised {
    pub(crate) income: IncomeBreakdown,
    pub(crate) state: PackState,
    pub(crate) warnings: Vec<Warning>,
}

/// Characterises `amounts` (parallel to `accounts`) in `order`, each result's effects applied to
/// the scratch copy before the next call, stacked on the settlement's base income. The
/// settlement's own state is untouched, so the call leaves no trace (C1).
pub(crate) fn characterise_all(
    s: &Settlement,
    accounts: &[DrawAccount],
    order: &[usize],
    amounts: &[f64],
) -> Characterised {
    let mut scratch = s.ctx.state.clone();
    let mut income = s.base.clone();
    let mut warnings = Vec::new();
    for &i in order {
        let (Some(account), Some(&amount)) = (accounts.get(i), amounts.get(i)) else { continue };
        if amount <= 0.0 {
            continue;
        }
        let parts = s.rules.characterise(&s.ctx_on(&scratch), &account.view(), amount);
        s.rules.apply(&mut scratch, &parts.effects);
        add_parts(&mut income, parts, s.ctx.period, &account.id, &mut warnings);
    }
    Characterised { income, state: scratch, warnings }
}

/// The gross-up every drawdown shares: finds the gross withdrawal whose net, after the tax it
/// *adds* over the base and any penalty, covers `net_needed`, then takes it out of `accounts`.
///
/// `order` lists every index of `accounts` in the fixed order `characterise` is called in: the
/// drawdown order, then account id. `allocate(gross, out)` is the strategy: it writes into `out`,
/// parallel to `accounts`, how much of `gross` each account supplies. It is called once per trial
/// with the balances as they stood on entry, so it must be a pure function of its arguments,
/// never draw an account below zero, and be continuous in `gross` such that the net it leaves,
/// `gross - marginal(gross)`, rises with `gross`; [`solve`] relies on that.
///
/// `available` caps the gross and is what depletion means: the most the strategy can supply.
/// Callers return early when either `net_needed` or `available` is not positive.
pub fn gross_up(
    s: &Settlement,
    net_needed: f64,
    available: f64,
    accounts: &mut [DrawAccount],
    order: &[usize],
    allocate: impl Fn(f64, &mut [f64]),
) -> Withdrawal {
    let mut amounts = vec![0.0; accounts.len()];
    let base_tax = s.rules.tax(&s.ctx, s.base).total;

    // One trial: allocate, then characterise on a scratch copy, then tax on that copy.
    let mut trial = |gross: f64| {
        allocate(gross, &mut amounts);
        let done = characterise_all(s, accounts, order, &amounts);
        let tax = s.rules.tax(&s.ctx_on(&done.state), &done.income).total - base_tax;
        let penalty: f64 = accounts.iter().zip(&amounts).map(|(a, &x)| x.max(0.0) * a.penalty_rate()).sum();
        (tax, penalty, done)
    };

    let first_guess = s.first_guess.unwrap_or(net_needed);
    let gross = solve_from(net_needed, available, first_guess, |gross| {
        let (tax, penalty, _) = trial(gross);
        tax + penalty
    });

    let (tax, penalty, done) = trial(gross);
    // `trial` has just allocated `gross` itself, so `amounts` holds exactly what is withdrawn.
    let mut result = Withdrawal {
        gross_by_account: BTreeMap::new(),
        tax,
        penalty,
        net: gross - tax - penalty,
        income: done.income,
        state: done.state,
        warnings: done.warnings,
        floors_released: Vec::new(),
        target_missed: None,
    };
    for (account, &amount) in accounts.iter_mut().zip(&amounts) {
        if amount <= 0.0 {
            continue;
        }
        account.take(amount);
        result.gross_by_account.insert(account.id.clone(), amount);
    }
    result
}

/// Indices of `accounts` in account-id order: the fixed order for a drawdown with no order of its
/// own.
pub fn order_by_id(accounts: &[DrawAccount]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..accounts.len()).collect();
    order.sort_by(|&a, &b| accounts.get(a).map(|x| &x.id).cmp(&accounts.get(b).map(|x| &x.id)));
    order
}
