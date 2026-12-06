// Ported from `crates/engine/src/sim/period.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: every `AccountKind` match is a pack hook (§7.1): contributions through `contribute`,
// required withdrawals through `required_withdrawals`, interest and dividends through
// `characterise_growth` (which adds nothing to the balance), early access through `access`, and tax
// through `characterise` and `tax` on per-person income; each hook's effects reach pack state as
// it returns (C1); steps are those of docs/07 §7.1: one-time inflows and property sales (step 3),
// annuity purchases, conversions and named one-time outflows (step 7), fees before growth, then
// `end_period` and `on_death` (step 10); debt payments are spending; a period that cannot pay
// records its shortfall; the run state keeps pack state, not a set of US flags.
//
//! One period of the pipeline, steps 1–11 of docs/07 §7.1, and the loop over a path's periods.
//!
//! The cash identity every period keeps (ported, §14.2): stream and one-time income plus the gross
//! of every withdrawal, plus any shortfall, equals spending plus tax plus access penalties plus
//! what contributions cost the members plus the surplus. A named account that pays a one-time
//! outflow counts on both sides: its debit is a withdrawal and the outflow is spending.

use std::collections::{BTreeMap, BTreeSet};

use crate::drawdown::{DrawdownStrategy, ProportionalDrawdown};
use crate::grid::Period;
use crate::income::{Character, IncomeBreakdown};
use crate::issue::Warning;
use crate::juris::{Access, AccountView, ContributionRequest, Growth, IncomeParts, PeriodCtx};
use crate::model::account::{ContributionRule, MatchTier, Role, StepUp};
use crate::model::ids::{AccountId, PersonId, StreamId};
use crate::model::policy::{AnnuityAmount, ConversionRule, Escalation};
use crate::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamDirection, StreamKind, compound, overlap_fraction,
};
use crate::pack_data::PackState;
use crate::property::property_value_at;
use crate::returns::ReturnModel;
use crate::solve::{DrawAccount, Settlement, add_parts};
use crate::spending::GuardState;
use crate::time::YearMonth;

use super::projection::{AnnuityPurchaseInfo, OneTimeInfo, PeriodSnapshot, Projection, StreamInfo};
use super::{
    ItemKind, PreparedRun, ResolvedStream, after_death, grown, issue_warning, opening_state, push_warning, rate_for,
    survivor, warning,
};

/// Room under a target at or below this counts as none.
const ROOM_EPS: f64 = 1e-9;

/// What one path carries from period to period (ported `RunState`).
struct PathState {
    accounts: Vec<DrawAccount>,
    state: PackState,
    /// Annuities bought on this path (§7.11).
    annuity_streams: Vec<ResolvedStream>,
    warnings: Vec<Warning>,
    /// Keys of warnings reported once per run.
    reported: BTreeSet<String>,
    one_time: Vec<OneTimeInfo>,
    annuity_purchases: Vec<AnnuityPurchaseInfo>,
    lines: Vec<StreamInfo>,
    /// What the spending rule remembers on this path (§7.9).
    guard: GuardState,
}

impl PathState {
    /// Pushes `w` the first time `key` is seen.
    fn once(&mut self, key: String, w: Warning) {
        if self.reported.insert(key) {
            push_warning(&mut self.warnings, w);
        }
    }
}

/// What one period accumulates as its steps run, in nominal money (ported `PeriodState`).
#[derive(Default)]
struct Acc {
    income: IncomeBreakdown,
    cash_in: f64,
    income_by_stream: BTreeMap<StreamId, f64>,
    expenses: f64,
    expenses_by_stream: BTreeMap<StreamId, f64>,
    /// What discretionary streams (and no other line) accrued, which a spending rule may cut (§7.9).
    discretionary: BTreeMap<StreamId, f64>,
    salary: BTreeMap<PersonId, f64>,
    contributions: f64,
    contributions_by_account: BTreeMap<AccountId, f64>,
    employer: f64,
    cost: f64,
    one_time_contributions: f64,
    required: f64,
    withdrawals: BTreeMap<AccountId, f64>,
    /// Money that left an account without being asked for by settle: required withdrawals, an
    /// annuity's tax-free cash, conversion tax paid from a chosen account. A surplus reinvests it
    /// whatever the sweep rule says (ported).
    forced: f64,
    converted: f64,
    conversion_tax: f64,
    taxes: f64,
    withdrawal_taxes: f64,
    penalties: f64,
    surplus: f64,
    shortfall: f64,
    fees: BTreeMap<AccountId, f64>,
    growth: f64,
}

impl Acc {
    fn income_line(&mut self, id: &str, amount: f64) {
        self.cash_in += amount;
        *self.income_by_stream.entry(id.to_string()).or_insert(0.0) += amount;
    }

    fn expense_line(&mut self, id: &str, amount: f64) {
        self.expenses += amount;
        *self.expenses_by_stream.entry(id.to_string()).or_insert(0.0) += amount;
    }

    fn withdrawn(&mut self, id: &AccountId, amount: f64) {
        *self.withdrawals.entry(id.clone()).or_insert(0.0) += amount;
    }
}

/// The months of `[from, to)`.
fn months(from: YearMonth, to: YearMonth) -> impl Iterator<Item = YearMonth> {
    (0..from.months_until(to).max(0)).map(move |k| from.add_months(k))
}

/// The product of the factors in force in `month`: overlapping factors multiply (#29).
fn product(factors: impl Iterator<Item = (YearMonth, Option<YearMonth>, f64)>, month: YearMonth) -> f64 {
    factors.filter(|(from, until, _)| *from <= month && until.is_none_or(|u| month < u)).map(|(_, _, f)| f).product()
}

/// Income taxed on `owner`, or, with none, in equal shares on the people alive (§6.6).
fn owned(owner: Option<&PersonId>, alive: &[PersonId], character: &Character, amount: f64) -> IncomeParts {
    let parts = match owner {
        Some(o) => vec![(o.clone(), character.clone(), amount)],
        None if alive.is_empty() => Vec::new(),
        None => {
            let share = amount / alive.len() as f64;
            alive.iter().map(|p| (p.clone(), character.clone(), share)).collect()
        }
    };
    IncomeParts { parts, ..IncomeParts::default() }
}

/// Adds a hook's (or the core's) parts to the period's income, zeroing a negative part other than a
/// gain with `negative_income_part` (§6.6). `account` names the account the parts came from.
fn add(
    income: &mut IncomeBreakdown,
    parts: IncomeParts,
    period: usize,
    account: Option<&AccountId>,
    warnings: &mut Vec<Warning>,
) {
    let before = warnings.len();
    add_parts(income, parts, period, &account.cloned().unwrap_or_default(), warnings);
    if account.is_none() {
        for w in warnings.iter_mut().skip(before).filter(|w| w.code == "negative_income_part") {
            w.account = None;
        }
    }
}

/// Money into an account: its cost basis rises with it, where it has one.
fn deposit(account: &mut DrawAccount, amount: f64) {
    if amount <= 0.0 {
        return;
    }
    account.balance += amount;
    if let Some(basis) = account.cost_basis.as_mut() {
        *basis += amount;
    }
}

/// Money out of an account, at most its balance: the cost basis falls in proportion. Returns what
/// was taken.
fn debit(account: &mut DrawAccount, amount: f64) -> f64 {
    let amount = amount.max(0.0).min(account.balance.max(0.0));
    if amount <= 0.0 {
        return 0.0;
    }
    if let Some(basis) = account.cost_basis.as_mut() {
        *basis = (*basis - *basis * (amount / account.balance)).max(0.0);
    }
    let left = account.balance - amount;
    account.balance = if left > 0.0 { left } else { 0.0 };
    amount
}

/// The share of earnings an employer adds as a match, given the share the employee paid (ported
/// `matched_fraction`): tiers apply in order, each consuming the employee's percentage.
fn matched_fraction(tiers: &[MatchTier], employee_percent: f64) -> f64 {
    let mut remaining = employee_percent.max(0.0);
    let mut matched = 0.0;
    for tier in tiers {
        if remaining <= 0.0 {
            break;
        }
        let used = remaining.min(tier.employee_percent.max(0.0));
        matched += used * tier.match_percent.max(0.0);
        remaining -= used;
    }
    matched
}

/// The percentage in force, given the entry's yearly rise, in whole years from the entry's start
/// (ported `escalated`).
fn escalated(percent: f64, step_up: Option<StepUp>, start: YearMonth, period_start: YearMonth) -> f64 {
    let Some(step_up) = step_up else { return percent };
    let years = (start.months_until(period_start).max(0) / 12) as f64;
    (percent + step_up.points_per_year * years).min(step_up.cap)
}

/// The period's coordinates for building a `PeriodCtx` on the state as it stands.
struct Coord<'a> {
    period: &'a Period,
    region: Option<&'a str>,
    alive: &'a [PersonId],
}

impl Coord<'_> {
    fn ctx<'s>(&'s self, state: &'s PackState) -> PeriodCtx<'s> {
        PeriodCtx {
            period: self.period.index,
            tax_year: self.period.tax_year,
            start: self.period.start,
            end: self.period.end,
            fraction: self.period.fraction,
            region: self.region,
            alive: self.alive,
            state,
        }
    }
}

/// Runs every period of `run` on `path` (P1).
pub(crate) fn run_path(run: &PreparedRun, returns: &dyn ReturnModel, path: u64) -> Projection {
    let mut st = PathState {
        accounts: run.accounts.clone(),
        state: opening_state(run),
        annuity_streams: Vec::new(),
        warnings: run.warnings.clone(),
        reported: BTreeSet::new(),
        one_time: Vec::new(),
        annuity_purchases: Vec::new(),
        lines: run.lines.clone(),
        guard: GuardState::default(),
    };
    let mut periods = Vec::with_capacity(run.periods.len());
    for p in &run.periods {
        periods.push(run_period(run, returns, path, p, &mut st));
    }
    Projection {
        engine_version: crate::ENGINE_VERSION,
        pack: run.pack,
        figures_known: run.figures_known.clone(),
        figures_edited: run.figures_edited,
        periods,
        warnings: st.warnings,
        streams: st.lines,
        one_time: st.one_time,
        annuity_purchases: st.annuity_purchases,
    }
}

/// Step 1 for one stream: what it pays or costs in the period, over the months it runs, with the
/// event factors in force each month (overlapping factors multiply) and the household step-down
/// after a death. Also used for an annuity bought in step 7, for its months left in the period.
fn accrue(run: &PreparedRun, co: &Coord, rs: &ResolvedStream, acc: &mut Acc, warnings: &mut Vec<Warning>) {
    let p = co.period;
    let (from, to) = (rs.start.max(p.start), rs.end.min(p.end));
    if from >= to {
        return;
    }
    let s = &rs.stream;
    let steps_down = s.direction == StreamDirection::Expense && s.owner.is_none() && rs.continues.is_none();
    let mut active = 0.0;
    for m in months(from, to) {
        let factors =
            run.stream_factors.iter().filter(|f| f.stream == s.id || rs.continues.as_ref() == Some(&f.stream));
        let mut mult = product(factors.map(|f| (f.from, f.until, f.factor)), m);
        if let Some((from_month, factor)) = run.step_down
            && steps_down
            && m >= from_month
        {
            mult *= factor;
        }
        active += mult;
    }
    active /= p.months().max(1) as f64;
    let from_years = run.plan.start.months_until(rs.growth_from).max(0) as f64 / 12.0;
    let years = rs.growth_from.months_until(p.start).max(0) as f64 / 12.0;
    let amount = s.annual_amount * grown(s.growth, &run.prices, from_years, years) * active * p.fraction;
    if amount == 0.0 {
        return;
    }
    match s.direction {
        StreamDirection::Income => {
            acc.income_line(&s.id, amount);
            let parts = owned(s.owner.as_ref(), co.alive, &s.character, amount);
            add(&mut acc.income, parts, p.index, None, warnings);
            if s.character == Character::Earnings
                && let Some(owner) = &s.owner
            {
                *acc.salary.entry(owner.clone()).or_insert(0.0) += amount;
            }
        }
        StreamDirection::Expense => {
            acc.expense_line(&s.id, amount);
            if s.class == SpendingClass::Discretionary {
                *acc.discretionary.entry(s.id.clone()).or_insert(0.0) += amount;
            }
        }
    }
}

/// One period, steps 1–11 of §7.1.
fn run_period(
    run: &PreparedRun,
    returns: &dyn ReturnModel,
    path: u64,
    p: &Period,
    st: &mut PathState,
) -> PeriodSnapshot {
    let plan = &run.plan;
    let rules = run.rules.as_ref();
    let alive: Vec<PersonId> = run.deaths.iter().filter(|(_, d)| *d >= p.start).map(|(who, _)| who.clone()).collect();
    let region = run
        .moves
        .iter()
        .rev()
        .find(|(when, _)| *when < p.end)
        .map(|(_, r)| r.clone())
        .or_else(|| plan.jurisdiction.region.clone());
    let co = Coord { period: p, region: region.as_deref(), alive: &alive };
    let years_elapsed = plan.start.months_until(p.start) as f64 / 12.0;
    let rates = returns.returns_for(p.index, path);
    let mut acc = Acc::default();
    // The portfolio the spending rule measures: the balances as the period opens (§7.9).
    let portfolio_start: f64 = st.accounts.iter().map(|a| a.balance).sum();

    // Step 1: streams, event flows and scaling, and debt payments.
    let streams: Vec<ResolvedStream> = run.streams.iter().chain(st.annuity_streams.iter()).cloned().collect();
    for rs in &streams {
        accrue(run, &co, rs, &mut acc, &mut st.warnings);
    }
    // Only the months before the plan's end are paid: nobody is alive to pay after it, the same
    // cut streams take.
    for d in &run.debts {
        let (mut payment, mut due) = (0.0, 0.0);
        for m in d.schedule.months.iter().filter(|m| p.contains(m.month) && m.month < run.timeline.end) {
            payment += m.payment;
            due += m.balloon;
        }
        let balloon = if d.balloon_sold_in == Some(p.index) { 0.0 } else { due };
        if balloon > 0.0 {
            let w = warning("interest_only_balance_due", Some(p.index), serde_json::json!({ "debt": d.liability.id }));
            st.once(format!("balloon:{}", d.liability.id), w);
        }
        let amount = payment + balloon;
        if amount > 0.0 {
            acc.expense_line(&d.liability.id, amount);
        }
    }

    // Step 2: contributions, after event scaling, through the pack's limits and relief.
    contribute(run, p, &co, years_elapsed, &mut acc, st);

    // Step 3: one-time inflows: one-time contributions, event lump sums in, entitlement lump sums
    // and property sales.
    for o in run.one_time.iter().filter(|o| p.contains(o.month)) {
        let amount = o.amount.max(0.0) * grown(o.growth, &run.prices, 0.0, years_elapsed);
        let Some(account) = st.accounts.get_mut(o.account) else { continue };
        if amount <= 0.0 {
            continue;
        }
        // A one-time contribution does not pass through `contribute`, so a wrapper's limits and
        // relief do not see it (rule 15): say so.
        let wrapper = matches!(account.role, Role::PreTaxPension | Role::TaxFreeWrapper | Role::HealthWrapper);
        let id = account.id.clone();
        deposit(account, amount);
        if wrapper {
            let mut w = warning("lump_into_wrapper", Some(p.index), serde_json::json!({ "contribution": o.id }));
            w.account = Some(id.clone());
            st.once(format!("lump_into_wrapper:{id}:{}", o.id), w);
        }
        let Some(account) = st.accounts.get(o.account) else { continue };
        acc.one_time_contributions += amount;
        st.one_time.push(OneTimeInfo {
            account: account.id.clone(),
            id: o.id.clone(),
            name: o.name.clone(),
            period: p.index,
            amount,
        });
    }
    for item in run.items.iter().filter(|i| p.contains(i.when)) {
        match &item.kind {
            ItemKind::LumpIn { amount, character, account } => {
                match account.and_then(|i| st.accounts.get_mut(i)) {
                    Some(a) => deposit(a, *amount),
                    None => acc.income_line(&item.event, *amount),
                }
                let parts = owned(item.about.as_ref(), &alive, character, *amount);
                add(&mut acc.income, parts, p.index, None, &mut st.warnings);
            }
            ItemKind::Sale { outcome, proceeds_to } => {
                let parts = rules.property_sale(&co.ctx(&st.state), &outcome.sale);
                rules.apply(&mut st.state, &parts.effects);
                add(&mut acc.income, parts, p.index, None, &mut st.warnings);
                let net = outcome.net_proceeds;
                if net < 0.0 {
                    // A sale that does not cover its debt: the rest is spending (§5.7).
                    acc.expense_line(&item.event, -net);
                } else {
                    match proceeds_to.and_then(|i| st.accounts.get_mut(i)) {
                        Some(a) => deposit(a, net),
                        None => acc.income_line(&item.event, net),
                    }
                }
            }
            ItemKind::LumpOut { .. } | ItemKind::Overpay { .. } | ItemKind::Buy { .. } => {}
        }
    }
    for (_, lump) in run.lumps.iter().filter(|(m, _)| p.contains(*m)) {
        let parts = rules.characterise_entitlement_lump(&co.ctx(&st.state), lump);
        rules.apply(&mut st.state, &parts.effects);
        add(&mut acc.income, parts, p.index, None, &mut st.warnings);
        acc.income_line(&lump.entitlement, lump.amount);
    }

    // Step 4: required withdrawals.
    let required = {
        let views: Vec<AccountView> = st.accounts.iter().map(DrawAccount::view).collect();
        rules.required_withdrawals(&co.ctx(&st.state), &views)
    };
    for (id, amount) in required {
        let Some(i) = st.accounts.iter().position(|a| a.id == id) else {
            let mut w = warning("required_withdrawal_unknown_account", Some(p.index), serde_json::Value::Null);
            w.account = Some(id);
            push_warning(&mut st.warnings, w);
            continue;
        };
        let before: f64 = acc.withdrawals.values().sum();
        forced_withdrawal(run, &co, i, amount, &mut acc, st);
        let taken = acc.withdrawals.values().sum::<f64>() - before;
        acc.required += taken;
        acc.forced += taken;
    }

    // Step 5: interest and dividends. The return is a total return: this step only says how much
    // of it is taxable now. What is taxed now stays in the account as cost basis.
    for i in 0..st.accounts.len() {
        let Some(setup) = run.setups.get(i) else { continue };
        let rate = compound(rate_for(&rates, setup.allocation), p.fraction);
        let parts = {
            let Some(a) = st.accounts.get(i) else { continue };
            if a.balance <= 0.0 {
                continue;
            }
            rules.characterise_growth(&co.ctx(&st.state), &a.view(), Growth { rate, amount: a.balance * rate })
        };
        rules.apply(&mut st.state, &parts.effects);
        let taxed_now: f64 = parts.parts.iter().map(|(_, _, x)| x.max(0.0)).sum();
        if let Some(a) = st.accounts.get_mut(i) {
            // The raise stops at the balance the growth leaves, so a pack that reports more taxed
            // growth than there is cannot lift the basis above the balance. A basis already above
            // it (an unrealised loss) is kept.
            let ceiling = a.balance * (1.0 + rate);
            if let Some(basis) = a.cost_basis.as_mut()
                && taxed_now.is_finite()
            {
                *basis = (*basis + taxed_now).min(ceiling.max(*basis));
            }
            let id = a.id.clone();
            add(&mut acc.income, parts, p.index, Some(&id), &mut st.warnings);
        }
    }

    // Step 6: access.
    for i in 0..st.accounts.len() {
        let access = match st.accounts.get(i) {
            Some(a) => rules.access(&co.ctx(&st.state), &a.view()),
            None => continue,
        };
        if let Some(a) = st.accounts.get_mut(i) {
            a.access = access;
        }
    }

    // Step 7: annuity purchases, conversions, then one-time outflows (C6).
    annuities(run, &co, &mut acc, st);
    conversions(run, &co, years_elapsed, &mut acc, st);
    for item in run.items.iter().filter(|i| p.contains(i.when)) {
        let (amount, from) = match &item.kind {
            ItemKind::LumpOut { amount, account } => (*amount, *account),
            ItemKind::Overpay { amount, from } => (*amount, *from),
            ItemKind::Buy { cash_out, from } => (*cash_out, *from),
            ItemKind::LumpIn { .. } | ItemKind::Sale { .. } => continue,
        };
        if amount <= 0.0 {
            continue;
        }
        acc.expense_line(&item.event, amount);
        if let Some(i) = from {
            // A named account pays what it holds; settle takes the rest through the drawdown order.
            named_withdrawal(run, &co, i, amount, &mut acc, st);
        }
    }

    // Step 8: the spending rule cuts the discretionary expense lines by the level its measure
    // gives for this period (§7.9). Essential lines, debt payments and one-time outflows are not
    // discretionary streams, so they are never cut.
    let mut spending_cut = 0.0;
    if let Some(rule) = &run.guardrail {
        spending_cut = rule.level(&mut st.guard, p.index, portfolio_start);
        if spending_cut > 0.0 {
            // Only what discretionary streams accrued is cut: a one-time outflow or a debt payment
            // that shares an id with one, in the same merged line, is not.
            for (id, accrued) in &acc.discretionary {
                let less = accrued * spending_cut;
                if let Some(line) = acc.expenses_by_stream.get_mut(id) {
                    *line -= less;
                }
                acc.expenses -= less;
            }
        }
    }

    // Step 9: settle.
    let base_tax = rules.tax(&co.ctx(&st.state), &acc.income).total;
    acc.taxes = base_tax;
    let withdrawn: f64 = acc.withdrawals.values().sum();
    let cash = acc.cash_in + withdrawn - acc.cost - base_tax - acc.expenses - acc.penalties;
    let mut drawdown_phase = None;
    if cash >= 0.0 {
        acc.surplus = cash;
        let sweeping = run.sweep_from.is_some_and(|m| p.start >= m);
        let reinvested = if sweeping { cash } else { cash.min(acc.forced) };
        if reinvested > 0.0 {
            match run.reinvest_into.and_then(|i| st.accounts.get_mut(i)) {
                Some(a) => deposit(a, reinvested),
                None if acc.forced > 0.0 => {
                    st.once(
                        "unallocated".to_string(),
                        warning("required_withdrawal_unallocated", Some(p.index), serde_json::Value::Null),
                    );
                }
                None => st.once(
                    "surplus".to_string(),
                    warning("surplus_unallocated", Some(p.index), serde_json::Value::Null),
                ),
            }
        }
    } else {
        let need = -cash;
        let strategy: &dyn DrawdownStrategy = match &run.drawdown {
            Some(phased) => phased,
            None => &ProportionalDrawdown,
        };
        drawdown_phase = strategy.phase(p.start).map(str::to_owned);
        let settlement = Settlement {
            rules,
            ctx: co.ctx(&st.state),
            base: &acc.income,
            floor_factor: run.prices.growth(0.0, years_elapsed),
            first_guess: None,
        };
        let result = strategy.withdraw(&settlement, need, &mut st.accounts);
        st.state = result.state;
        acc.income = result.income;
        acc.taxes += result.tax;
        acc.withdrawal_taxes = result.tax;
        acc.penalties += result.penalty;
        for w in result.warnings {
            push_warning(&mut st.warnings, w);
        }
        for (id, amount) in result.gross_by_account {
            acc.withdrawn(&id, amount);
        }
        if result.penalty > 0.0 {
            st.once("penalty".to_string(), warning("access_penalty_paid", Some(p.index), serde_json::Value::Null));
        }
        for id in result.floors_released {
            let mut w = warning("floor_released", Some(p.index), serde_json::Value::Null);
            w.account = Some(id.clone());
            st.once(format!("floor:{id}"), w);
        }
        if let Some(miss) = result.target_missed {
            let reason = format!("{:?}", miss.reason);
            let w = warning(
                "drawdown.target_missed",
                Some(p.index),
                serde_json::json!({ "phase": miss.phase, "target": miss.target, "reason": reason }),
            );
            st.once(format!("target:{}:{reason}", miss.phase), w);
        }
        if result.net < need - need.max(1.0) * 1e-6 {
            acc.shortfall = need - result.net.max(0.0);
            st.once("depleted".to_string(), warning("depleted", Some(p.index), serde_json::Value::Null));
        }
    }
    if drawdown_phase.is_none()
        && let Some(phased) = &run.drawdown
    {
        drawdown_phase = phased.phase(p.start).map(str::to_owned);
    }
    let tax_result = rules.tax(&co.ctx(&st.state), &acc.income);

    // Step 10: charge, grow, then `end_period` with the closing balances and the period's income.
    for (a, setup) in st.accounts.iter_mut().zip(&run.setups) {
        let fee = a.balance.max(0.0) * (setup.fee * p.fraction).clamp(0.0, 1.0);
        if fee > 0.0 {
            a.balance -= fee;
            acc.fees.insert(a.id.clone(), fee);
        }
        let before = a.balance;
        a.balance = (before * (1.0 + compound(rate_for(&rates, setup.allocation), p.fraction))).max(0.0);
        acc.growth += a.balance - before;
    }
    let end = {
        let views: Vec<AccountView> = st.accounts.iter().map(DrawAccount::view).collect();
        rules.end_period(&co.ctx(&st.state), &views, &acc.income)
    };
    rules.apply(&mut st.state, &end.effects);
    for w in end.warnings {
        push_warning(&mut st.warnings, w);
    }

    // Step 11: snapshot.
    let mut property = BTreeMap::new();
    for t in &run.properties {
        if t.bought.is_some_and(|b| p.end <= b) {
            continue;
        }
        let value = property_value_at(&t.property, p.end, plan.start, &run.prices) * t.held_before(p.end);
        property.insert(t.property.id.clone(), value);
    }
    let mut liabilities = BTreeMap::new();
    for d in &run.debts {
        if d.schedule.start < p.end {
            // No payment falls after the plan's end, so the balance stops moving there.
            liabilities.insert(d.liability.id.clone(), d.schedule.balance_at(p.end.min(run.timeline.end)));
        }
    }
    if acc.shortfall > 0.0 {
        let secured: f64 = run
            .debts
            .iter()
            .filter(|d| d.liability.secured_on.is_some())
            .filter_map(|d| liabilities.get(&d.liability.id))
            .sum();
        if property.values().sum::<f64>() - secured > 0.0 {
            st.once(
                "depleted_with_property".to_string(),
                warning("depleted_with_property", Some(p.index), serde_json::Value::Null),
            );
        }
    }
    let balances: BTreeMap<AccountId, f64> = st.accounts.iter().map(|a| (a.id.clone(), a.balance)).collect();
    let net_worth = balances.values().sum::<f64>() + property.values().sum::<f64>() - liabilities.values().sum::<f64>();
    let events_active = run
        .timeline
        .events
        .iter()
        .filter(|(_, span)| span.start < p.end && span.end.map_or(span.start >= p.start, |e| e > p.start))
        .map(|(id, _)| id.clone())
        .collect();
    let snapshot = PeriodSnapshot {
        period: p.index,
        tax_year: p.tax_year,
        start: p.start,
        end: p.end,
        balances,
        income: acc.income_by_stream.values().sum(),
        income_by_stream: acc.income_by_stream,
        expenses: acc.expenses,
        expenses_by_stream: acc.expenses_by_stream,
        taxes: acc.taxes,
        withdrawal_taxes: acc.withdrawal_taxes,
        tax_lines: tax_result.lines,
        margins: tax_result.margins,
        access_penalties: acc.penalties,
        drawdown_phase,
        contributions: acc.contributions,
        contributions_by_account: acc.contributions_by_account,
        employer: acc.employer,
        one_time_contributions: acc.one_time_contributions,
        required_withdrawals: acc.required,
        surplus: acc.surplus,
        withdrawals: acc.withdrawals,
        converted: acc.converted,
        conversion_tax: acc.conversion_tax,
        spending_cut,
        shortfall: acc.shortfall,
        fees: acc.fees,
        growth: acc.growth,
        property,
        liabilities,
        net_worth,
        events_active,
        pack_state: rules.state_view(&st.state),
        deflator: run.prices.growth(0.0, years_elapsed),
        deflator_end: run.prices.growth(0.0, years_elapsed + p.fraction),
    };

    // Step 10, last: `on_death` for each death in the period while someone survives. Its changes
    // apply from the next period (C5), so they are made after the snapshot.
    let mut dying: Vec<&(PersonId, YearMonth)> = run.deaths.iter().filter(|(_, d)| p.contains(*d)).collect();
    dying.sort_by_key(|(_, d)| *d);
    for (who, _) in dying {
        if survivor::survivor_of(&run.deaths, who).is_none() {
            continue;
        }
        let changes = {
            let views: Vec<AccountView> = st.accounts.iter().map(DrawAccount::view).collect();
            rules.on_death(&co.ctx(&st.state), who, &views)
        };
        rules.apply(&mut st.state, &changes.effects);
        for w in &changes.warnings {
            push_warning(&mut st.warnings, w.clone());
        }
        survivor::apply_successions(&mut st.accounts, who, &changes, &run.roles, p.index, &mut st.warnings);
    }
    snapshot
}

/// Takes up to `amount` from account `i` as cash in the period, taxed through `characterise`, and
/// records it as a withdrawal. It does not look at the account's access. Its only direct caller is
/// step 4, the pack's required withdrawals; a named outflow and conversion tax paid from a chosen
/// account go through `named_withdrawal`, which asks the access first.
fn forced_withdrawal(run: &PreparedRun, co: &Coord, i: usize, amount: f64, acc: &mut Acc, st: &mut PathState) {
    let rules = run.rules.as_ref();
    let Some(a) = st.accounts.get(i) else { return };
    let amount = amount.max(0.0).min(a.balance.max(0.0));
    if amount <= 0.0 {
        return;
    }
    let parts = rules.characterise(&co.ctx(&st.state), &a.view(), amount);
    rules.apply(&mut st.state, &parts.effects);
    let id = a.id.clone();
    add(&mut acc.income, parts, co.period.index, Some(&id), &mut st.warnings);
    if let Some(a) = st.accounts.get_mut(i) {
        let taken = debit(a, amount);
        acc.withdrawn(&id, taken);
    }
}

/// A withdrawal the plan names an account for (a one-time outflow, conversion tax): the account's
/// access for the period decides it, as it does in the solver (§7.1 step 7). `Closed`, or a
/// penalty of 100% or more, takes nothing and raises `forced_withdrawal_account_closed`; settle
/// then meets the amount through the drawdown order, as it does an outflow that names no account.
/// `Penalised` takes the money and charges the penalty on what was taken, as the solver does.
fn named_withdrawal(run: &PreparedRun, co: &Coord, i: usize, amount: f64, acc: &mut Acc, st: &mut PathState) {
    let Some(a) = st.accounts.get(i) else { return };
    if a.balance <= 0.0 || amount <= 0.0 {
        return;
    }
    if a.access == Access::Closed || a.unusable_penalty() {
        let mut w = warning("forced_withdrawal_account_closed", Some(co.period.index), serde_json::Value::Null);
        w.account = Some(a.id.clone());
        push_warning(&mut st.warnings, w);
        return;
    }
    let rate = a.penalty_rate();
    let id = a.id.clone();
    let before = acc.withdrawals.get(&id).copied().unwrap_or(0.0);
    forced_withdrawal(run, co, i, amount, acc, st);
    let taken = acc.withdrawals.get(&id).copied().unwrap_or(0.0) - before;
    if rate > 0.0 && taken > 0.0 {
        acc.penalties += taken * rate;
        st.once("penalty".to_string(), warning("access_penalty_paid", Some(co.period.index), serde_json::Value::Null));
    }
}

/// Step 2: each account's contributions for the period, through the pack's `contribute` (ported
/// `allowed_contributions` and `employer_match`, without the limits, which are the pack's).
///
/// A `ScaleContribution` factor scales the member's contribution, whatever its kind: a flat amount
/// times the factor, or a percentage of earnings times the factor, on the salary after any
/// `ScaleStream`. The employer's share is never scaled by it: a fixed share follows the salary,
/// and a match follows the member's amount after the factor. So a pause (a factor of 0) stops the
/// member's contribution and the match, while a fixed employer share goes on (§5.9, Appendix E 16,
/// the Orchestrator's ruling on #49). An owner who has retired gets no employer share, as in
/// eelozano.
fn contribute(run: &PreparedRun, p: &Period, co: &Coord, years_elapsed: f64, acc: &mut Acc, st: &mut PathState) {
    let plan = &run.plan;
    let n = plan.accounts.len();
    let mut employee = vec![0.0; n];
    let mut maximum = vec![0.0; n];
    let mut span: Vec<Option<(YearMonth, YearMonth)>> = vec![None; n];
    let factor = |account: &AccountId, from: YearMonth, to: YearMonth| -> f64 {
        let count = from.months_until(to).max(1) as f64;
        months(from, to)
            .map(|m| {
                product(
                    run.contribution_factors
                        .iter()
                        .filter(|f| &f.account == account)
                        .map(|f| (f.from, f.until, f.factor)),
                    m,
                )
            })
            .sum::<f64>()
            / count
    };
    // The share of the period the owner works: up to their retirement.
    let working = |owner: &PersonId| {
        let retired = run.retirements.get(owner).copied().unwrap_or(plan.start);
        overlap_fraction(p.start, p.end, plan.start, retired)
    };
    for c in &run.contributions {
        let (from, to) = (c.start.max(p.start), c.end.min(p.end));
        let Some(owner_account) = plan.accounts.get(c.account) else { continue };
        if from >= to {
            continue;
        }
        let account = &owner_account.account;
        let active = overlap_fraction(p.start, p.end, c.start, c.end);
        let scale = factor(&account.id, from, to);
        if let (ContributionRule::PackMaximum, Some(m)) = (&c.rule, maximum.get_mut(c.account)) {
            // The pack knows the amount; the share of it asked for is worked out below.
            *m += scale * active;
        }
        let amount = scale
            * match &c.rule {
                ContributionRule::FlatAmount { amount, growth } => {
                    amount.max(0.0) * grown(*growth, &run.prices, 0.0, years_elapsed) * active * p.fraction
                }
                ContributionRule::PercentOfEarnings { percent, step_up } => {
                    let working = working(&account.owner);
                    if working <= 0.0 {
                        0.0
                    } else {
                        let salary = acc.salary.get(&account.owner).copied().unwrap_or(0.0);
                        escalated(*percent, *step_up, c.start, p.start).max(0.0) * salary * (active / working).min(1.0)
                    }
                }
                ContributionRule::PackMaximum => 0.0,
            };
        if let (Some(e), Some(s)) = (employee.get_mut(c.account), span.get_mut(c.account)) {
            *e += amount;
            let last = to.add_months(-1);
            *s = Some(s.map_or((from, last), |(a, b)| (a.min(from), b.max(last))));
        }
    }
    // `PackMaximum` rules: the pack's maximum for the account and its owner over the whole period,
    // prorated by the share asked for (which holds each rule's active part of the period), joins
    // the member's amount before the match.
    let whole = (p.start, p.end.add_months(-1));
    for (i, a) in plan.accounts.iter().enumerate() {
        let share = maximum.get(i).copied().unwrap_or(0.0);
        if share <= 0.0 || !share.is_finite() {
            continue;
        }
        let Some(view) = st.accounts.iter().find(|d| d.id == a.account.id).map(DrawAccount::view) else { continue };
        match run.rules.contribution_maximum(&co.ctx(&st.state), &acc.income, &view, whole) {
            Some(most) if most.is_finite() => {
                if let Some(e) = employee.get_mut(i) {
                    *e += share * most.max(0.0);
                }
            }
            _ => {
                // Once a run for each account: the same in every period.
                let mut w = warning("contribution.pack_maximum_unsupported", None, serde_json::Value::Null);
                w.account = Some(a.account.id.clone());
                push_warning(&mut st.warnings, w);
            }
        }
    }
    let mut requests = Vec::new();
    for (i, a) in plan.accounts.iter().enumerate() {
        let employee_amount = employee.get(i).copied().unwrap_or(0.0);
        let window = span.get(i).copied().flatten();
        let mut employer = 0.0;
        if let Some(rule) = &a.policy.employer {
            let salary = acc.salary.get(&a.account.owner).copied().unwrap_or(0.0);
            if salary > 0.0 && working(&a.account.owner) > 0.0 {
                let paid = employee_amount / salary;
                let share = rule.fixed_percent.max(0.0) + matched_fraction(&rule.tiers, paid);
                employer = share * salary;
            }
        }
        if employee_amount + employer > 0.0 {
            requests.push(ContributionRequest {
                account: a.account.id.clone(),
                employee: employee_amount,
                employer,
                months: window.unwrap_or((p.start, p.end.add_months(-1))),
            });
        }
    }
    if requests.is_empty() {
        return;
    }
    let results = {
        let views: Vec<AccountView> =
            st.accounts.iter().filter(|a| requests.iter().any(|r| r.account == a.id)).map(DrawAccount::view).collect();
        run.rules.contribute(&co.ctx(&st.state), &acc.income, &views, &requests)
    };
    for r in results {
        run.rules.apply(&mut st.state, &r.effects);
        for w in r.warnings {
            push_warning(&mut st.warnings, w);
        }
        let Some(a) = st.accounts.iter_mut().find(|a| a.id == r.account) else {
            let mut w = warning("contribution_unknown_account", Some(p.index), serde_json::Value::Null);
            w.account = Some(r.account.clone());
            push_warning(&mut st.warnings, w);
            continue;
        };
        let to_pot = r.to_pot.max(0.0);
        deposit(a, to_pot);
        acc.contributions += to_pot;
        if to_pot > 0.0 {
            *acc.contributions_by_account.entry(r.account.clone()).or_insert(0.0) += to_pot;
        }
        let asked = requests.iter().find(|q| q.account == r.account).map_or(0.0, |q| q.employer);
        acc.employer += asked.min(to_pot);
        acc.cost += r.cost_to_member.max(0.0);
    }
}

/// Step 7, first: the annuity purchases due in the period (§7.11). The pack says how the money
/// comes out; the premium leaves the account and buys a stream that starts the next month; any
/// tax-free cash is cash in the period, reinvested with the rest of a surplus.
fn annuities(run: &PreparedRun, co: &Coord, acc: &mut Acc, st: &mut PathState) {
    let p = co.period;
    for (when, index) in run.annuities.iter().filter(|(m, _)| p.contains(*m)) {
        let Some(a) = run.plan.annuities.get(*index) else { continue };
        let Some(i) = st.accounts.iter().position(|x| x.id == a.from) else {
            push_warning(
                &mut st.warnings,
                warning("unknown_account", Some(p.index), serde_json::json!({ "account": a.from })),
            );
            continue;
        };
        let Some(source) = st.accounts.get(i) else { continue };
        if !run.rules.annuity_sources().contains(&source.kind) {
            let mut w = warning("annuity_source_not_allowed", Some(p.index), serde_json::json!({ "annuity": index }));
            w.account = Some(source.id.clone());
            push_warning(&mut st.warnings, w);
            continue;
        }
        let asked = match a.amount {
            AnnuityAmount::Share(s) | AnnuityAmount::Fixed(s) => s,
        };
        if !asked.is_finite() || !a.rate.is_finite() || !source.balance.is_finite() {
            let mut w = warning("annuity.non_finite", Some(p.index), serde_json::json!({ "annuity": index }));
            w.account = Some(source.id.clone());
            push_warning(&mut st.warnings, w);
            continue;
        }
        let amount = match a.amount {
            AnnuityAmount::Share(s) => source.balance * s.clamp(0.0, 1.0),
            AnnuityAmount::Fixed(x) => x.max(0.0).min(source.balance),
        };
        if amount <= 0.0 {
            continue;
        }
        let funding =
            match run.rules.annuity_purchase(&co.ctx(&st.state), &source.view(), a, *when, amount, a.tax_free_first) {
                Ok(f) => f,
                Err(issue) => {
                    push_warning(&mut st.warnings, issue_warning("annuity_refused", Some(p.index), &issue));
                    continue;
                }
            };
        // A pack value that is not a number refuses the purchase, as `solve.non_finite` refuses a
        // trial, rather than reach a clamp (R19).
        if !funding.premium.is_finite() || !funding.tax_free_cash.is_finite() {
            let mut w = warning("annuity.non_finite", Some(p.index), serde_json::json!({ "annuity": index }));
            w.account = Some(source.id.clone());
            push_warning(&mut st.warnings, w);
            continue;
        }
        run.rules.apply(&mut st.state, &funding.effects);
        let owner = source.owner.clone();
        let premium = funding.premium.max(0.0).min(amount);
        let cash = funding.tax_free_cash.max(0.0).min((amount - premium).max(0.0));
        // The owner's yearly income: the stream pays it and the purchase's record reports it, from this one value.
        let annual = premium * a.rate;
        if let Some(s) = st.accounts.get_mut(i) {
            let pot_before = s.balance;
            let bought = debit(s, premium);
            let taken = debit(s, cash);
            acc.withdrawn(&a.from, taken);
            acc.forced += taken;
            // A purchase that used nothing is not recorded, as one whose amount came to nothing is not.
            if bought + taken > 0.0 {
                st.annuity_purchases.push(AnnuityPurchaseInfo {
                    index: *index,
                    account: a.from.clone(),
                    month: *when,
                    period: p.index,
                    pot_before,
                    premium: bought,
                    tax_free_cash: taken,
                    pot_after: s.balance,
                    annual_income: annual,
                });
            }
        }
        let start = when.add_months(1);
        let death = after_death(run, &owner).unwrap_or(run.timeline.end);
        let guarantee = start.add_months(i64::from(a.guarantee_years.unwrap_or(0)) * 12);
        let growth = match a.escalation {
            Escalation::Level => GrowthRule::None,
            Escalation::Fixed(r) => GrowthRule::Fixed(r),
            Escalation::Inflation => GrowthRule::Inflation { floor: None, cap: None },
        };
        // A language-free id, also the name: the display translates core-built labels (docs/gaps.d).
        let id = format!("annuity.{}.{index}", a.from);
        let make = |id: String, owner: Option<PersonId>, annual: f64, from: YearMonth, to: YearMonth| ResolvedStream {
            stream: CashFlowStream {
                name: id.clone(),
                id,
                owner,
                direction: StreamDirection::Income,
                annual_amount: annual,
                start: crate::model::stream::StreamBoundary::Date(from),
                end: crate::model::stream::StreamBoundary::Date(to),
                growth,
                survivor_percentage: None,
                kind: StreamKind::DefinedBenefit,
                character: funding.income_character.clone(),
                class: Default::default(),
            },
            start: from,
            end: to.min(run.timeline.end),
            growth_from: start,
            continues: None,
        };
        let mut bought = vec![make(id.clone(), Some(owner.clone()), annual, start, death)];
        if guarantee > death {
            let heir = a.survivor.as_ref().map(|(p, _)| p.clone());
            bought.push(make(format!("{id}.guarantee"), heir, annual, death, guarantee));
        }
        if let Some((heir, share)) = &a.survivor {
            let until = after_death(run, heir).unwrap_or(run.timeline.end);
            bought.push(make(
                format!("{id}.survivor"),
                Some(heir.clone()),
                annual * share,
                death.max(guarantee),
                until,
            ));
        }
        for b in bought {
            st.lines.push(StreamInfo {
                id: b.stream.id.clone(),
                name: b.stream.name.clone(),
                direction: b.stream.direction,
            });
            // Step 1 has run, so the months left in this period are paid here (§7.11).
            accrue(run, co, &b, acc, &mut st.warnings);
            st.annuity_streams.push(b);
        }
    }
}

/// A conversion whose amount fills a target: the accounts and the target.
struct Fill<'a> {
    from: &'a DrawAccount,
    to: &'a DrawAccount,
    target: &'a crate::model::ids::TargetId,
    person: Option<&'a PersonId>,
}

/// How much more of the target there is after converting `amount`: the pack's `target_room` on
/// the income and a scratch copy of the state the conversion would leave. Pure.
fn room_after(
    run: &PreparedRun,
    co: &Coord,
    state: &PackState,
    income: &IncomeBreakdown,
    fill: &Fill,
    amount: f64,
) -> f64 {
    match run.rules.characterise_conversion(&co.ctx(state), &fill.from.view(), &fill.to.view(), amount) {
        Ok(parts) => {
            let mut scratch = state.clone();
            run.rules.apply(&mut scratch, &parts.effects);
            let mut trial = income.clone();
            let mut ignored = Vec::new();
            add(&mut trial, parts, co.period.index, None, &mut ignored);
            run.rules.target_room(&co.ctx(&scratch), fill.target, fill.person, &trial)
        }
        Err(_) => -1.0,
    }
}

/// Step 7, second: the scenario's conversions (§7.8). Each moves at most the source's balance;
/// the moved amount joins the period's income through `characterise_conversion`, and the extra tax
/// is the difference between `tax` with and without it, two pure calls. With `pay_tax_from`, that
/// tax is first taken from the named account.
fn conversions(run: &PreparedRun, co: &Coord, years_elapsed: f64, acc: &mut Acc, st: &mut PathState) {
    let p = co.period;
    for rc in run.conversions.iter().filter(|c| (c.first..=c.last).contains(&p.index)) {
        let Some(policy) = run.plan.conversions.get(rc.index) else { continue };
        let (Some(fi), Some(ti)) = (rc.from, rc.to) else { continue };
        let (Some(from), Some(to)) = (st.accounts.get(fi).cloned(), st.accounts.get(ti).cloned()) else { continue };
        if !run.rules.conversions().iter().any(|s| s.from == from.kind && s.to == to.kind) {
            let w = warning("conversion_not_allowed", Some(p.index), serde_json::json!({ "conversion": rc.index }));
            push_warning(&mut st.warnings, w);
            continue;
        }
        let wanted = match &policy.rule {
            ConversionRule::Fixed { amount, growth } => {
                amount.max(0.0) * grown(*growth, &run.prices, 0.0, years_elapsed)
            }
            // Pro rata on time across exactly `years` years from the conversion's start: each period
            // converts the yearly slice times the share of a year it holds of that window, so a
            // spread that starts mid-year ends mid-year and always adds up to `total`.
            ConversionRule::Spread { total, years } => {
                let window_end = rc.start.add_months(i64::from(*years) * 12);
                let inside = p.start.max(rc.start).months_until(p.end.min(window_end)).max(0) as f64;
                if *years > 0 { total.max(0.0) / f64::from(*years) * inside / 12.0 } else { 0.0 }
            }
            ConversionRule::FillTarget { target, person } => {
                let fill = Fill { from: &from, to: &to, target, person: person.as_ref() };
                let room = |x: f64| room_after(run, co, &st.state, &acc.income, &fill, x);
                if room(0.0) <= ROOM_EPS {
                    0.0
                } else if room(from.balance) > ROOM_EPS {
                    from.balance
                } else {
                    let (mut lo, mut hi) = (0.0, from.balance);
                    for _ in 0..100 {
                        let mid = 0.5 * (lo + hi);
                        if room(mid) > ROOM_EPS { lo = mid } else { hi = mid }
                    }
                    hi
                }
            }
        };
        let amount = wanted.min(from.balance).max(0.0);
        if amount <= 0.0 {
            continue;
        }
        let before = run.rules.tax(&co.ctx(&st.state), &acc.income).total;
        match run.rules.characterise_conversion(&co.ctx(&st.state), &from.view(), &to.view(), amount) {
            Ok(parts) => {
                run.rules.apply(&mut st.state, &parts.effects);
                add(&mut acc.income, parts, p.index, Some(&from.id), &mut st.warnings);
                let moved = st.accounts.get_mut(fi).map_or(0.0, |a| debit(a, amount));
                if let Some(a) = st.accounts.get_mut(ti) {
                    deposit(a, moved);
                }
                acc.converted += moved;
                let extra = (run.rules.tax(&co.ctx(&st.state), &acc.income).total - before).max(0.0);
                acc.conversion_tax += extra;
                if let Some(payer) = rc.pay_tax_from {
                    let before_forced: f64 = acc.withdrawals.values().sum();
                    named_withdrawal(run, co, payer, extra, acc, st);
                    acc.forced += acc.withdrawals.values().sum::<f64>() - before_forced;
                }
            }
            Err(issue) => push_warning(&mut st.warnings, issue_warning("conversion_refused", Some(p.index), &issue)),
        }
    }
}
