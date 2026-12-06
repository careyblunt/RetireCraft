//! Tests for the gross-up solver and the phased drawdown (#31, docs/07 §6.1 "State within a
//! period", §6.2, §6.3, §7.4).
//!
//! Ported in spirit from eelozano's `strategies/drawdown.rs` and `strategies/phased.rs` tests: a
//! withdrawal stacks on the base income, the reported tax is the marginal cost, depletion caps the
//! gross, a falling cost is solved by bisection, the stack is drawn in order with the fallback
//! after it, floors are released last and grow with prices, and a period is split at a phase
//! start. The expected values come from the flat pack's own definition (a flat rate above a
//! zero-rate band) or from the relation under test, never from a figure of ours. The stateful
//! packs below exist only here: they prove that trial calls leave no trace (C1).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use retirecraft_core::drawdown::phased::{PhasedDrawdown, first_month_where};
use retirecraft_core::drawdown::{DrawdownStrategy, ProportionalDrawdown};
use retirecraft_core::model::account::Role;
use retirecraft_core::model::drawdown::{DrawdownPhase, PhaseRule, PhaseStart, StackEntry, StackSource};
use retirecraft_core::model::policy::AnnuityEvent;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_core::solve::{
    DrawAccount, Settlement, TargetOverrun, TaxBracket, Withdrawal, bracket_tax, solve, solve_from,
};
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackData,
    PackEffects, PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, Rules, StateLine, SurvivorChanges, TargetId,
    TargetScope, TargetSpec, TaxResult, YearMonth,
};
use retirecraft_flat::kinds::{CASH, HEALTH, PRETAX, TAX_FREE, TAXABLE};
use retirecraft_flat::rules::{FlatRules, ZERO_RATE_BAND_TARGET, target_specs};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * (1.0 + a.abs().max(b.abs()))
}

fn income(entries: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut out = IncomeBreakdown::default();
    for (who, character, amount) in entries {
        *out.by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_insert(0.0) += amount;
    }
    out
}

fn account(id: &str, owner: &str, kind: &str, role: Role, balance: f64) -> DrawAccount {
    DrawAccount {
        id: id.to_owned(),
        owner: owner.to_owned(),
        kind: kind.to_owned(),
        role,
        balance,
        cost_basis: None,
        pack: PackData::default(),
        access: Access::Open,
    }
}

fn pretax(id: &str, owner: &str, balance: f64) -> DrawAccount {
    account(id, owner, PRETAX, Role::PreTaxPension, balance)
}

fn cash(id: &str, owner: &str, balance: f64) -> DrawAccount {
    account(id, owner, CASH, Role::Cash, balance)
}

fn balance(accounts: &[DrawAccount], id: &str) -> f64 {
    accounts.iter().find(|a| a.id == id).map_or(f64::NAN, |a| a.balance)
}

fn drawn(result: &Withdrawal, id: &str) -> f64 {
    result.gross_by_account.get(id).copied().unwrap_or(0.0)
}

fn total(result: &Withdrawal) -> f64 {
    result.gross_by_account.values().sum()
}

// ---- A pack to probe the solver with ----

/// What the probe pack does differently from the flat pack.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// The flat pack, unchanged.
    Flat,
    /// A per-person tax-free allowance on pension withdrawals, kept in pack state.
    Allowance(f64),
    /// A flat rate with a steep taper: 95% marginal between 100 000 and 120 000 of income.
    Taper,
    /// A pension withdrawal comes back as negative taxable income.
    Negative,
    /// A declared cliff: 500 more tax once income reaches 10 000.
    Cliff,
    /// A band steeper than 100%: 150% extra between 100 000 and 110 000 of income.
    Steep,
    /// A tax that is not a number.
    NanTax,
    /// A pension withdrawal that comes back as a part that is not a number.
    NanPart,
}

/// A target that belongs to the household, whose room is everyone's bands less everyone's income.
const HOUSEHOLD_TARGET: &str = "probe.household";

#[derive(Clone, Debug, Default)]
struct Used(BTreeMap<PersonId, f64>);

#[derive(Clone, Debug)]
struct Use(PersonId, f64);

/// The flat pack with one hook changed, counting `characterise` calls and recording their order.
struct Probe {
    flat: FlatRules,
    mode: Mode,
    rate: f64,
    calls: AtomicUsize,
    log: Mutex<Vec<String>>,
    targets: Vec<TargetSpec>,
}

const TAPER_START: f64 = 100_000.0;
const TAPER_END: f64 = 120_000.0;
const TAPER_SLOPE: f64 = 0.75;

impl Probe {
    fn new(mode: Mode, rate: f64) -> Self {
        let bands = BTreeMap::from([(2026, 10_000.0)]);
        Probe {
            flat: FlatRules::new(rate, bands, Vec::new(), Vec::new(), target_specs()),
            mode,
            rate,
            calls: AtomicUsize::new(0),
            log: Mutex::new(Vec::new()),
            targets: {
                let mut list = target_specs();
                list.push(TargetSpec {
                    id: HOUSEHOLD_TARGET.to_owned(),
                    scope: TargetScope::Household,
                    label_key: "Household band",
                });
                list
            },
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    /// The income the probe's own tax is charged on.
    fn ordinary(parts: &BTreeMap<Character, f64>) -> f64 {
        [Character::Earnings, Character::PensionTaxable, Character::StatePension]
            .iter()
            .map(|c| parts.get(c).copied().unwrap_or(0.0))
            .sum()
    }

    fn tax_on(&self, x: f64) -> f64 {
        let taper = match self.mode {
            Mode::Taper => TAPER_SLOPE * (x - TAPER_START).clamp(0.0, TAPER_END - TAPER_START),
            Mode::Cliff if x >= 10_000.0 => 500.0,
            Mode::Steep => 1.5 * (x - TAPER_START).clamp(0.0, 10_000.0),
            _ => 0.0,
        };
        self.rate * x + taper
    }

    fn margin_at(&self, x: f64) -> Margin {
        if self.mode != Mode::Taper {
            return Margin { marginal_rate: self.rate, next_threshold: None };
        }
        if x < TAPER_START {
            Margin { marginal_rate: self.rate, next_threshold: Some(TAPER_START - x) }
        } else if x < TAPER_END {
            Margin { marginal_rate: self.rate + TAPER_SLOPE, next_threshold: Some(TAPER_END - x) }
        } else {
            Margin { marginal_rate: self.rate, next_threshold: None }
        }
    }
}

impl Rules for Probe {
    fn initial_state(&self) -> PackState {
        PackState::new(Used::default())
    }

    fn apply(&self, state: &mut PackState, effects: &PackEffects) {
        if let (Some(used), Some(Use(who, amount))) = (state.get_mut::<Used>(), effects.get::<Use>()) {
            *used.0.entry(who.clone()).or_insert(0.0) += amount;
        }
    }

    fn state_view(&self, _state: &PackState) -> Vec<StateLine> {
        Vec::new()
    }

    fn entitlement_streams(&self) -> EntitlementOutput {
        self.flat.entitlement_streams()
    }

    fn characterise_entitlement_lump(&self, ctx: &PeriodCtx, lump: &EntitlementLump) -> IncomeParts {
        self.flat.characterise_entitlement_lump(ctx, lump)
    }

    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        self.flat.contribute(ctx, income, accts, req)
    }

    fn required_withdrawals(&self, ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        self.flat.required_withdrawals(ctx, accts)
    }

    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        self.flat.access(ctx, acct)
    }

    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut log) = self.log.lock() {
            log.push(acct.id.clone());
        }
        if acct.role != Role::PreTaxPension {
            return self.flat.characterise(ctx, acct, gross);
        }
        let owner = acct.owner.clone();
        match self.mode {
            Mode::Allowance(allowance) => {
                let used = ctx.state.get::<Used>().and_then(|u| u.0.get(&owner)).copied().unwrap_or(0.0);
                let free = gross.min((allowance - used).max(0.0));
                IncomeParts {
                    parts: vec![
                        (owner.clone(), Character::PensionTaxFree, free),
                        (owner.clone(), Character::PensionTaxable, gross - free),
                    ],
                    effects: PackEffects::new(Use(owner, free)),
                    warnings: Vec::new(),
                }
            }
            Mode::Negative => {
                IncomeParts { parts: vec![(owner, Character::PensionTaxable, -gross)], ..IncomeParts::default() }
            }
            Mode::NanPart => {
                IncomeParts { parts: vec![(owner, Character::PensionTaxable, f64::NAN)], ..IncomeParts::default() }
            }
            _ => self.flat.characterise(ctx, acct, gross),
        }
    }

    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        self.flat.characterise_growth(ctx, acct, growth)
    }

    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        if matches!(self.mode, Mode::Flat | Mode::Negative | Mode::NanPart) {
            return self.flat.tax(ctx, income);
        }
        if self.mode == Mode::NanTax {
            return TaxResult { total: f64::NAN, ..TaxResult::default() };
        }
        let mut result = TaxResult::default();
        for (person, parts) in &income.by_person {
            let x = Self::ordinary(parts);
            result.total += self.tax_on(x);
            result.margins.insert(person.clone(), self.margin_at(x));
        }
        result
    }

    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        self.flat.on_death(ctx, who, accts)
    }

    fn conversions(&self) -> &[ConversionSpec] {
        self.flat.conversions()
    }

    fn characterise_conversion(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue> {
        self.flat.characterise_conversion(ctx, from, to, amount)
    }

    fn annuity_sources(&self) -> &[KindId] {
        self.flat.annuity_sources()
    }

    fn annuity_purchase(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        annuity: &AnnuityEvent,
        when: YearMonth,
        amount: f64,
        tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        self.flat.annuity_purchase(ctx, from, annuity, when, amount, tax_free_first)
    }

    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        self.flat.property_sale(ctx, sale)
    }

    fn targets(&self) -> &[TargetSpec] {
        &self.targets
    }

    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64 {
        if target == HOUSEHOLD_TARGET {
            let nothing = IncomeBreakdown::default();
            let zero_band = ZERO_RATE_BAND_TARGET.to_owned();
            let bands: f64 = ctx.alive.iter().map(|p| self.flat.target_room(ctx, &zero_band, Some(p), &nothing)).sum();
            let earned: f64 = income.by_person.values().map(Self::ordinary).sum();
            return (bands - earned).max(0.0);
        }
        self.flat.target_room(ctx, target, person, income)
    }

    fn end_period(&self, ctx: &PeriodCtx, accts: &[AccountView], income: &IncomeBreakdown) -> PeriodEnd {
        self.flat.end_period(ctx, accts, income)
    }
}

/// One period, two people alive, with the probe's state at the start of settle.
struct Fx {
    rules: Probe,
    alive: Vec<PersonId>,
    state: PackState,
    base: IncomeBreakdown,
    floor_factor: f64,
    first_guess: Option<f64>,
}

impl Fx {
    fn new(mode: Mode, rate: f64, base: IncomeBreakdown) -> Self {
        let rules = Probe::new(mode, rate);
        let state = rules.initial_state();
        Fx { rules, alive: vec!["a".to_owned(), "b".to_owned()], state, base, floor_factor: 1.0, first_guess: None }
    }

    fn flat(rate: f64) -> Self {
        Self::new(Mode::Flat, rate, IncomeBreakdown::default())
    }

    fn settlement(&self) -> Settlement<'_> {
        Settlement {
            rules: &self.rules,
            ctx: PeriodCtx {
                period: 0,
                tax_year: 2026,
                start: ym(2026, 1),
                end: ym(2027, 1),
                fraction: 1.0,
                region: None,
                alive: &self.alive,
                state: &self.state,
            },
            base: &self.base,
            floor_factor: self.floor_factor,
            first_guess: self.first_guess,
        }
    }
}

fn used(state: &PackState, who: &str) -> f64 {
    state.get::<Used>().and_then(|u| u.0.get(who)).copied().unwrap_or(0.0)
}

fn stack_phase(id: &str, start: YearMonth, entries: Vec<(StackSource, f64)>) -> DrawdownPhase {
    DrawdownPhase {
        id: id.to_owned(),
        name: id.to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::Date(start)),
        rule: PhaseRule::Stack,
        stack: entries.into_iter().map(|(source, floor)| StackEntry { source, floor }).collect(),
    }
}

fn fill_phase(target: &str, person: Option<&str>) -> DrawdownPhase {
    DrawdownPhase {
        id: "fill".to_owned(),
        name: "fill".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::Date(ym(2026, 1))),
        rule: PhaseRule::FillTarget { target: target.to_owned(), person: person.map(str::to_owned) },
        stack: Vec::new(),
    }
}

fn resolve(start: &PhaseStart) -> Option<YearMonth> {
    match start {
        PhaseStart::Boundary(StreamBoundary::Date(month)) => Some(*month),
        _ => None,
    }
}

#[cfg(test)]
fn phased(phases: &[DrawdownPhase]) -> PhasedDrawdown {
    PhasedDrawdown::new(phases, Probe::new(Mode::Flat, 0.0).targets(), resolve).expect("valid phases")
}

fn by_account(id: &str) -> (StackSource, f64) {
    (StackSource::Account(id.to_owned()), 0.0)
}

fn by_kind(kind: &str) -> (StackSource, f64) {
    (StackSource::Kind(kind.to_owned()), 0.0)
}

// ---- The solver ----

/// A cost that falls faster than a unit per unit sends the fixed point round a cycle (100,
/// 160, 100). The net still rises, so bisection finds the one gross that covers the need.
#[test]
fn a_cost_falling_faster_than_the_gross_is_solved_by_bisection() {
    let cost = |gross: f64| (3.0 * (120.0 - gross)).max(0.0);
    let mut gross = 100.0;
    for _ in 0..100 {
        gross = 100.0 + cost(gross);
    }
    assert!(gross == 100.0 || gross == 160.0, "the fixed point alone cycles: {gross}");

    let solved = solve(100.0, 1_000.0, cost);
    assert!(close(solved - cost(solved), 100.0), "the answer covers the need: {solved}");
    assert!(solve(100.0, 110.0, cost) == 110.0, "depletion caps the answer");
}

#[test]
fn the_solver_reaches_the_same_answer_from_any_first_guess() {
    let cost = |gross: f64| 0.3 * gross;
    let answers: Vec<f64> = [0.0, 10.0, 70.0, 1e6].iter().map(|&g| solve_from(70.0, 1e9, g, cost)).collect();
    assert!(answers.iter().all(|a| close(*a, answers[0])), "{answers:?}");
}

/// §6.3: a taper is continuous but its marginal rate is steep (95% here), so the fixed point
/// contracts too slowly and the solver falls back to bisection on `tax()`.
#[test]
fn a_steep_taper_is_solved_by_bisection_on_the_packs_tax() {
    let base = income(&[("a", Character::Earnings, 90_000.0)]);
    let fx = Fx::new(Mode::Taper, 0.2, base);
    let mut accounts = vec![pretax("p", "a", 1_000_000.0)];
    let need = 8_500.0;
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), need, &mut accounts);

    assert!(close(result.net, need), "the net covers the need: {}", result.net);
    let ordinary = 90_000.0 + total(&result);
    assert!(ordinary > TAPER_START && ordinary < TAPER_END, "the answer is inside the taper: {ordinary}");
    assert!(result.used_bisection, "the fixed point alone cannot settle a 95% band");
}

#[test]
fn a_need_beyond_the_accounts_is_capped_and_reported_short() {
    let fx = Fx::new(Mode::Flat, 0.2, income(&[("a", Character::StatePension, 40_000.0)]));
    let mut accounts = vec![pretax("p", "a", 50_000.0)];
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), 200_000.0, &mut accounts);

    assert!(close(balance(&accounts, "p"), 0.0), "the account is drained");
    assert!(close(total(&result), 50_000.0), "the gross is capped at the balance");
    assert!(result.net < 200_000.0, "a capped withdrawal falls short: {}", result.net);
}

/// A withdrawal is taxed on top of the income the household already has, not from the bottom of
/// the schedule again.
#[test]
fn a_withdrawal_stacks_on_the_base_income() {
    let with_base = Fx::new(Mode::Flat, 0.2, income(&[("a", Character::Earnings, 30_000.0)]));
    let alone = Fx::flat(0.2);

    let mut a1 = vec![pretax("p", "a", 1_000_000.0)];
    let mut a2 = vec![pretax("p", "a", 1_000_000.0)];
    let stacked = ProportionalDrawdown.withdraw(&with_base.settlement(), 8_000.0, &mut a1);
    let standalone = ProportionalDrawdown.withdraw(&alone.settlement(), 8_000.0, &mut a2);

    assert!(close(stacked.net, 8_000.0) && close(standalone.net, 8_000.0));
    assert!(stacked.tax > standalone.tax, "{} vs {}", stacked.tax, standalone.tax);
    assert!(total(&stacked) > total(&standalone));
}

/// `Withdrawal::tax` is the period's bill with the withdrawal, minus its bill on the base alone.
#[test]
fn the_reported_tax_is_the_marginal_cost_over_the_base_income() {
    let fx = Fx::new(
        Mode::Flat,
        0.2,
        income(&[("a", Character::Earnings, 12_000.0), ("b", Character::StatePension, 4_000.0)]),
    );
    let mut accounts = vec![
        pretax("p", "a", 600_000.0),
        account("t", "b", TAXABLE, Role::Taxable, 300_000.0),
        cash("c", "a", 100_000.0),
    ];
    accounts[1].cost_basis = Some(150_000.0);
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), 80_000.0, &mut accounts);

    let ctx = fx.settlement().ctx;
    let base_bill = fx.rules.tax(&ctx, &fx.base).total;
    let whole_bill = fx.rules.tax(&ctx, &result.income).total;
    assert!(close(base_bill + result.tax, whole_bill));
    assert!(close(result.net, 80_000.0), "the gross-up covers the need");
    assert!(result.tax > 0.0);
}

#[test]
fn money_that_is_not_taxed_costs_nothing_to_withdraw() {
    let fx = Fx::flat(0.2);
    let mut accounts = vec![cash("c", "a", 100_000.0)];
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), 50_000.0, &mut accounts);
    assert!(close(result.tax, 0.0));
    assert!(close(total(&result), 50_000.0));
}

#[test]
fn a_taxable_withdrawal_returns_cost_basis_in_proportion() {
    let fx = Fx::flat(0.0);
    let mut accounts = vec![account("t", "a", TAXABLE, Role::Taxable, 100_000.0)];
    accounts[0].cost_basis = Some(60_000.0);
    ProportionalDrawdown.withdraw(&fx.settlement(), 25_000.0, &mut accounts);
    // A quarter of the balance came out, so a quarter of the basis went with it.
    assert!(close(accounts[0].balance, 75_000.0));
    assert!(close(accounts[0].cost_basis.unwrap_or(f64::NAN), 45_000.0));
}

#[test]
fn a_part_that_is_negative_and_not_a_gain_is_zeroed_and_reported() {
    let fx = Fx::new(Mode::Negative, 0.2, IncomeBreakdown::default());
    let mut accounts = vec![pretax("p", "a", 100_000.0)];
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), 10_000.0, &mut accounts);
    assert!(result.warnings.iter().any(|w| w.code == "negative_income_part"));
    let parts = result.income.by_person.get("a").cloned().unwrap_or_default();
    assert!(parts.values().all(|v| *v >= 0.0), "{parts:?}");
}

#[test]
fn a_progressive_schedule_charges_each_band_at_its_own_rate() {
    let schedule = [
        TaxBracket { up_to: Some(10_000.0), rate: 0.1 },
        TaxBracket { up_to: Some(50_000.0), rate: 0.2 },
        TaxBracket { up_to: None, rate: 0.3 },
    ];
    let at = |x: f64| bracket_tax(x, &schedule);
    assert!(close(at(5_000.0), 500.0));
    assert!(close(at(60_000.0), 1_000.0 + 8_000.0 + 3_000.0));
    assert!(at(-100.0) == 0.0 && at(0.0) == 0.0 && at(f64::NAN) == 0.0);
    // The tax never falls as income rises.
    let mut last = 0.0;
    for step in 0..200 {
        let now = at(f64::from(step) * 500.0);
        assert!(now >= last);
        last = now;
    }
}

// ---- Pack state in a settle (C1) ----

/// Two accounts of one person share one tax-free allowance in a settle, trial calls leave no
/// trace in the period's state, and the result does not depend on how many trials ran (§6.1).
#[test]
fn two_withdrawals_in_one_settle_share_the_allowance() {
    let allowance = 20_000.0;
    let mut fx = Fx::new(Mode::Allowance(allowance), 0.2, IncomeBreakdown::default());
    let need = 60_000.0;

    let run = |fx: &Fx| {
        let mut accounts = vec![pretax("p1", "a", 80_000.0), pretax("p2", "a", 80_000.0)];
        ProportionalDrawdown.withdraw(&fx.settlement(), need, &mut accounts)
    };

    let first = run(&fx);
    let trials_first = fx.rules.calls();
    assert!(drawn(&first, "p1") > 0.0 && drawn(&first, "p2") > 0.0, "both accounts are drawn");
    assert!(close(first.net, need));
    // The allowance is granted once, not once for each account.
    assert!(close(used(&first.state, "a"), allowance), "used {}", used(&first.state, "a"));
    let taxable = total(&first) - allowance;
    assert!(close(first.tax, 0.2 * taxable), "tax {} on {taxable}", first.tax);
    // The start of settle is untouched: the scratch copies were thrown away.
    assert!(close(used(&fx.state, "a"), 0.0));

    // A different first guess means a different number of trials, and the same result.
    fx.first_guess = Some(1.0);
    let other = run(&fx);
    let trials_other = fx.rules.calls() - trials_first;
    assert_ne!(trials_first, trials_other, "the two runs must differ in trials for the test to mean anything");
    assert!(close(used(&other.state, "a"), used(&first.state, "a")));
    assert!(close(total(&other), total(&first)));
    assert!(close(other.tax, first.tax));
    assert!(close(drawn(&other, "p1"), drawn(&first, "p1")));
}

/// A person's allowance is theirs: another person's withdrawal does not use it.
#[test]
fn an_allowance_belongs_to_one_person() {
    let fx = Fx::new(Mode::Allowance(20_000.0), 0.2, IncomeBreakdown::default());
    let mut accounts = vec![pretax("p1", "a", 80_000.0), pretax("p2", "b", 80_000.0)];
    let result = ProportionalDrawdown.withdraw(&fx.settlement(), 60_000.0, &mut accounts);
    assert!(close(used(&result.state, "a"), 20_000.0));
    assert!(close(used(&result.state, "b"), 20_000.0));
}

/// Every trial calls `characterise` in the drawdown order, then account id.
#[test]
fn each_trial_characterises_in_the_drawdown_order_then_by_account_id() {
    let fx = Fx::new(Mode::Allowance(20_000.0), 0.2, IncomeBreakdown::default());
    let mut accounts = vec![pretax("a1", "a", 50_000.0), pretax("a2", "a", 50_000.0), cash("a3", "a", 50_000.0)];
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), vec![by_account("a2"), by_account("a1")])]);
    drawdown.withdraw(&fx.settlement(), 60_000.0, &mut accounts);

    // Each trial asks a2 (first in the stack) and then a1; a3 is not drawn, so not asked.
    let log = fx.rules.log();
    assert!(log.len() > 2);
    assert!(log.chunks(2).all(|c| c == ["a2", "a1"]), "{log:?}");

    // With no order of its own, the order is by account id.
    let fx = Fx::new(Mode::Allowance(20_000.0), 0.2, IncomeBreakdown::default());
    let mut accounts = vec![pretax("z", "a", 50_000.0), pretax("m", "a", 50_000.0)];
    ProportionalDrawdown.withdraw(&fx.settlement(), 30_000.0, &mut accounts);
    assert!(fx.rules.log().chunks(2).all(|c| c == ["m", "z"]));
}

// ---- Pack invariants (§6.2) over a grid ----

fn tax_of(rules: &dyn Rules, state: &PackState, alive: &[PersonId], x: f64) -> TaxResult {
    let ctx = PeriodCtx {
        period: 0,
        tax_year: 2026,
        start: ym(2026, 1),
        end: ym(2027, 1),
        fraction: 1.0,
        region: None,
        alive,
        state,
    };
    rules.tax(&ctx, &income(&[("a", Character::PensionTaxable, x)]))
}

fn assert_invariants(rules: &dyn Rules) {
    let alive = vec!["a".to_owned()];
    let state = rules.initial_state();
    let tax = |x: f64| tax_of(rules, &state, &alive, x);
    let h = 1e-3;
    let mut last = 0.0;
    for step in 0..=300 {
        let x = f64::from(step) * 700.0 + 0.37;
        let here = tax(x);
        assert!(here.total >= 0.0, "tax is never negative at {x}");
        assert!(here.total + 1e-9 >= last, "tax never falls as income rises: {x}");
        last = here.total;

        let margin = here.margins.get("a").copied();
        assert!(margin.is_some(), "no margin at {x}");
        let Some(margin) = margin else { continue };
        let slope = (tax(x + h).total - here.total) / h;
        assert!((slope - margin.marginal_rate).abs() < 1e-6, "marginal rate at {x}: {slope} vs {margin:?}");
        if let Some(next) = margin.next_threshold.filter(|t| *t > 2.0) {
            let before = (tax(x + next - 0.5).total - tax(x + next - 0.5 - h).total) / h;
            let after = (tax(x + next + 0.5 + h).total - tax(x + next + 0.5).total) / h;
            assert!((before - margin.marginal_rate).abs() < 1e-6, "the rate holds up to the threshold at {x}");
            assert!((after - margin.marginal_rate).abs() > 1e-6, "the rate changes at the threshold at {x}");
        }
    }
}

#[test]
fn the_packs_the_solver_is_tested_with_meet_the_tax_invariants() {
    assert_invariants(&Probe::new(Mode::Flat, 0.2));
    assert_invariants(&Probe::new(Mode::Taper, 0.2));
    assert_invariants(&Probe::new(Mode::Allowance(5_000.0), 0.3));
}

// ---- The phased drawdown ----

#[test]
fn the_stack_is_drawn_strictly_in_order() {
    let fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), vec![by_account("p1"), by_account("c1")])]);
    let fresh = || {
        vec![
            cash("c1", "a", 100_000.0),
            pretax("p1", "a", 100_000.0),
            account("t1", "a", TAXABLE, Role::Taxable, 100_000.0),
        ]
    };

    let mut accounts = fresh();
    drawdown.withdraw(&fx.settlement(), 30_000.0, &mut accounts);
    assert!(close(balance(&accounts, "p1"), 70_000.0), "the first entry pays");
    assert!(close(balance(&accounts, "c1"), 100_000.0) && close(balance(&accounts, "t1"), 100_000.0));

    let mut accounts = fresh();
    drawdown.withdraw(&fx.settlement(), 150_000.0, &mut accounts);
    assert!(close(balance(&accounts, "p1"), 0.0) && close(balance(&accounts, "c1"), 50_000.0));
    assert!(close(balance(&accounts, "t1"), 100_000.0), "an unlisted account waits");

    let mut accounts = fresh();
    drawdown.withdraw(&fx.settlement(), 250_000.0, &mut accounts);
    assert!(close(balance(&accounts, "t1"), 50_000.0), "the fallback pays once the stack is dry");
}

#[test]
fn unlisted_accounts_fall_back_in_role_order() {
    let fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), Vec::new())]);
    let mut accounts = vec![
        account("h", "a", HEALTH, Role::HealthWrapper, 10_000.0),
        account("w", "a", TAX_FREE, Role::TaxFreeWrapper, 10_000.0),
        pretax("p", "a", 10_000.0),
        account("t", "a", TAXABLE, Role::Taxable, 10_000.0),
        cash("c", "a", 10_000.0),
    ];
    let result = drawdown.withdraw(&fx.settlement(), 25_000.0, &mut accounts);
    assert!(close(drawn(&result, "c"), 10_000.0) && close(drawn(&result, "t"), 10_000.0));
    assert!(close(drawn(&result, "p"), 5_000.0), "pre-tax pays third");
    assert!(drawn(&result, "w") == 0.0 && drawn(&result, "h") == 0.0);
}

#[test]
fn penalised_money_is_drawn_last_and_costs_its_penalty() {
    let fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), Vec::new())]);
    let fresh = || {
        let mut accounts = vec![cash("early", "a", 100_000.0), pretax("open", "a", 100_000.0)];
        accounts[0].access = Access::Penalised { rate: 0.1 };
        accounts
    };

    let mut accounts = fresh();
    let result = drawdown.withdraw(&fx.settlement(), 60_000.0, &mut accounts);
    assert!(drawn(&result, "early") == 0.0 && result.penalty == 0.0, "open money first, no penalty");

    let mut accounts = fresh();
    let result = drawdown.withdraw(&fx.settlement(), 150_000.0, &mut accounts);
    assert!(close(drawn(&result, "open"), 100_000.0));
    assert!(close(result.penalty, 0.1 * drawn(&result, "early")), "penalty {}", result.penalty);
    assert!(close(result.net, 150_000.0), "the gross-up covers the penalty too");
    assert!(total(&result) > 150_000.0);
}

#[test]
fn a_closed_account_is_never_drawn() {
    let fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), vec![by_account("shut")])]);
    let mut accounts = vec![cash("shut", "a", 100_000.0), cash("open", "a", 100_000.0)];
    accounts[0].access = Access::Closed;
    let result = drawdown.withdraw(&fx.settlement(), 500_000.0, &mut accounts);
    assert!(close(balance(&accounts, "shut"), 100_000.0));
    assert!(close(total(&result), 100_000.0), "only the open account supplies");

    let mut accounts = vec![cash("shut", "a", 100_000.0)];
    accounts[0].access = Access::Closed;
    let none = ProportionalDrawdown.withdraw(&fx.settlement(), 10_000.0, &mut accounts);
    assert!(none.gross_by_account.is_empty() && close(balance(&accounts, "shut"), 100_000.0));
}

#[test]
fn a_kind_entry_splits_by_balance() {
    let fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase("p", ym(2026, 1), vec![by_kind(CASH)])]);
    let mut accounts = vec![cash("c1", "a", 100_000.0), cash("c2", "a", 300_000.0), pretax("p", "a", 50_000.0)];
    let result = drawdown.withdraw(&fx.settlement(), 40_000.0, &mut accounts);
    assert!(close(drawn(&result, "c1"), 10_000.0) && close(drawn(&result, "c2"), 30_000.0));
}

#[test]
fn a_floor_is_released_last_and_reported_and_grows_with_prices() {
    let mut fx = Fx::flat(0.0);
    let drawdown = phased(&[stack_phase(
        "p",
        ym(2026, 1),
        vec![(StackSource::Account("a1".to_owned()), 20_000.0), by_account("a2")],
    )]);
    let fresh = || vec![cash("a1", "a", 100_000.0), cash("a2", "a", 50_000.0)];

    let mut accounts = fresh();
    let result = drawdown.withdraw(&fx.settlement(), 110_000.0, &mut accounts);
    assert!(close(balance(&accounts, "a1"), 20_000.0), "the floor holds while other money lasts");
    assert!(result.floors_released.is_empty());

    let mut accounts = fresh();
    let result = drawdown.withdraw(&fx.settlement(), 140_000.0, &mut accounts);
    assert!(close(balance(&accounts, "a1"), 10_000.0) && close(balance(&accounts, "a2"), 0.0));
    assert_eq!(result.floors_released, ["a1".to_owned()]);

    // A floor in plan-start money is worth more later.
    fx.floor_factor = 1.5;
    let mut accounts = fresh();
    drawdown.withdraw(&fx.settlement(), 110_000.0, &mut accounts);
    assert!(close(balance(&accounts, "a1"), 30_000.0));
}

/// A period a phase starts inside is split at the month: each part draws its own phase's order,
/// and the second stacks on the first so the period meets the tax schedule once.
#[test]
fn a_period_is_split_at_each_phase_start() {
    let fx = Fx::flat(0.2);
    let drawdown = phased(&[
        stack_phase("first", ym(2026, 1), vec![by_account("x")]),
        stack_phase("second", ym(2026, 10), vec![by_account("y")]),
    ]);
    let mut accounts = vec![pretax("x", "a", 1_000_000.0), pretax("y", "a", 1_000_000.0)];
    let result = drawdown.withdraw(&fx.settlement(), 40_000.0, &mut accounts);

    // Nine months from x, three from y, each part meeting its share of the need.
    assert!(drawn(&result, "x") > drawn(&result, "y") && drawn(&result, "y") > 0.0);
    assert!(close(result.net, 40_000.0));
    let ctx = fx.settlement().ctx;
    assert!(close(result.tax, fx.rules.tax(&ctx, &result.income).total - fx.rules.tax(&ctx, &fx.base).total));
    assert_eq!(drawdown.phase(ym(2026, 5)), Some("first"));
    assert_eq!(drawdown.phase(ym(2026, 10)), Some("second"));
    assert_eq!(drawdown.phase(ym(2020, 1)), Some("first"), "the first phase covers anything earlier");
}

#[test]
fn a_phase_that_opens_with_access_starts_in_the_month_the_pack_opens_the_kind() {
    let opens = ym(2028, 4);
    let start = first_month_where(ym(2026, 1), ym(2040, 1), |m| m >= opens);
    assert_eq!(start, Some(opens));
    assert_eq!(first_month_where(ym(2026, 1), ym(2027, 1), |m| m >= opens), None);

    let access_phase = |id: &str, kind: &str| DrawdownPhase {
        id: id.to_owned(),
        name: id.to_owned(),
        start: PhaseStart::AccessOpens(kind.to_owned()),
        rule: PhaseRule::Stack,
        stack: Vec::new(),
    };
    let phases =
        [stack_phase("bridge", ym(2026, 1), Vec::new()), access_phase("late", PRETAX), access_phase("never", CASH)];
    let drawdown = PhasedDrawdown::new(&phases, &[], |s| match s {
        PhaseStart::AccessOpens(kind) if kind == PRETAX => start,
        other => resolve(other),
    })
    .expect("valid phases");
    assert_eq!(drawdown.phase(ym(2027, 1)), Some("bridge"));
    assert_eq!(drawdown.phase(opens), Some("late"));
    assert_eq!(drawdown.phase(ym(2050, 1)), Some("late"), "a phase that never starts drops out");
}

// ---- Fill to a target (§7.4) ----

/// The zero-rate band is 10 000 for each person; `a` has `other_income` already.
fn fill_fixture(other_income: f64) -> Fx {
    Fx::new(Mode::Flat, 0.2, income(&[("a", Character::Earnings, other_income)]))
}

fn fill_accounts() -> Vec<DrawAccount> {
    vec![pretax("pa", "a", 100_000.0), cash("ca", "a", 50_000.0), pretax("pb", "b", 100_000.0)]
}

fn room(fx: &Fx, state: &PackState, income: &IncomeBreakdown, person: Option<&str>) -> f64 {
    let ctx = PeriodCtx { state, ..fx.settlement().ctx };
    let person = person.map(str::to_owned);
    fx.rules.target_room(&ctx, &ZERO_RATE_BAND_TARGET.to_owned(), person.as_ref(), income)
}

#[test]
fn a_fill_target_stops_at_the_room_the_pack_reports() {
    let fx = fill_fixture(3_000.0);
    let drawdown = phased(&[fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))]);
    let room_before = room(&fx, &fx.state, &fx.base, Some("a"));
    assert!(room_before > 0.0);

    // A need above the room: the pension fills the room and no more, cash pays the rest.
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 20_000.0, &mut accounts);
    assert!(close(drawn(&result, "pa"), room_before), "the pension draws the room: {}", drawn(&result, "pa"));
    assert!(room(&fx, &result.state, &result.income, Some("a")) < 1e-6, "the target is reached and not passed");
    assert!(drawn(&result, "ca") > 0.0, "cash pays what the room cannot");
    assert!(drawn(&result, "pb") == 0.0, "another person's pension is not drawn for a's target");
    assert!(result.target_missed.is_none());
    assert!(close(result.net, 20_000.0));
}

#[test]
fn a_need_below_the_room_stays_below_the_target() {
    let fx = fill_fixture(3_000.0);
    let drawdown = phased(&[fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))]);
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 2_000.0, &mut accounts);
    assert!(close(drawn(&result, "pa"), 2_000.0), "only the need is drawn");
    assert!(room(&fx, &result.state, &result.income, Some("a")) > 1.0);
    assert!(result.target_missed.is_none());
}

#[test]
fn past_the_room_and_the_other_money_the_target_is_soft_and_says_so() {
    let fx = fill_fixture(3_000.0);
    let drawdown = phased(&[fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))]);
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 150_000.0, &mut accounts);
    let miss = result.target_missed.as_ref();
    assert_eq!(miss.map(|m| m.reason), Some(TargetOverrun::RanOut));
    assert_eq!(miss.map(|m| m.target.as_str()), Some(ZERO_RATE_BAND_TARGET));
    assert!(drawn(&result, "pa") > 7_000.0, "the pension goes over once the cash is spent");
}

#[test]
fn other_income_that_already_fills_the_target_is_named_when_the_draw_goes_over() {
    let fx = fill_fixture(12_000.0);
    let drawdown = phased(&[fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))]);
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 80_000.0, &mut accounts);
    assert!(close(drawn(&result, "ca"), 50_000.0), "cash is drawn before the pension over the target");
    assert_eq!(result.target_missed.map(|m| m.reason), Some(TargetOverrun::OtherIncome));

    // With no pension to go over with, nothing is missed.
    let mut accounts = vec![cash("ca", "a", 50_000.0)];
    let result = drawdown.withdraw(&fx.settlement(), 10_000.0, &mut accounts);
    assert!(result.target_missed.is_none());
}

/// A household target draws from every owner's pensions until the pack reports no room.
#[test]
fn a_household_target_draws_from_every_owner_until_no_room_is_left() {
    let fx = fill_fixture(3_000.0);
    let drawdown = phased(&[fill_phase(HOUSEHOLD_TARGET, None)]);
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 30_000.0, &mut accounts);
    assert!(drawn(&result, "pa") > 0.0 && drawn(&result, "pb") > 0.0);
    let household = HOUSEHOLD_TARGET.to_owned();
    let ctx = PeriodCtx { state: &result.state, ..fx.settlement().ctx };
    assert!(fx.rules.target_room(&ctx, &household, None, &result.income) < 1e-6);
    assert!(result.target_missed.is_none());
}

/// A target's scope says whose it is: a person's needs a person and the household's none.
#[test]
fn a_fill_phase_whose_person_does_not_match_its_targets_scope_is_refused() {
    let pack = Probe::new(Mode::Flat, 0.0);
    let refused = |phase: DrawdownPhase| {
        PhasedDrawdown::new(&[phase], pack.targets(), resolve).err().unwrap_or_default().first().map(|i| i.code.clone())
    };
    assert_eq!(refused(fill_phase(ZERO_RATE_BAND_TARGET, None)).as_deref(), Some("drawdown.target_needs_person"));
    assert_eq!(refused(fill_phase(HOUSEHOLD_TARGET, Some("a"))).as_deref(), Some("drawdown.target_is_household"));
    assert_eq!(refused(fill_phase("probe.nothing", None)).as_deref(), Some("drawdown.unknown_target"));
    assert!(refused(fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))).is_none());
    assert!(refused(fill_phase(HOUSEHOLD_TARGET, None)).is_none());
}

/// Money that is not pension income counts toward the target too: gains taken from a taxable
/// account use the room the pension draw was sized for, and that is reported.
#[test]
fn other_money_that_uses_the_room_is_reported_as_going_over() {
    let fx = fill_fixture(3_000.0);
    let drawdown = phased(&[fill_phase(ZERO_RATE_BAND_TARGET, Some("a"))]);
    let mut accounts = vec![pretax("pa", "a", 100_000.0), account("ta", "a", TAXABLE, Role::Taxable, 50_000.0)];
    let result = drawdown.withdraw(&fx.settlement(), 20_000.0, &mut accounts);
    assert!(drawn(&result, "ta") > 0.0);
    assert_eq!(result.target_missed.map(|m| m.reason), Some(TargetOverrun::RanOut));
}

/// A fill part of a split period draws after the other part, so the room it sees counts what the
/// other part drew.
#[test]
fn a_fill_part_of_a_split_period_sees_the_other_parts_draws() {
    let fx = fill_fixture(3_000.0);
    let early = stack_phase("early", ym(2026, 1), vec![by_account("pa")]);
    let mut fill = fill_phase(ZERO_RATE_BAND_TARGET, Some("a"));
    fill.start = PhaseStart::Boundary(StreamBoundary::Date(ym(2026, 7)));
    let drawdown = phased(&[early, fill]);
    let mut accounts = fill_accounts();
    let result = drawdown.withdraw(&fx.settlement(), 20_000.0, &mut accounts);
    // The early half drew 10 000 from `pa`, which used the room; the fill half then found none and
    // drew cash.
    assert!(room(&fx, &result.state, &result.income, Some("a")) < 1e-6);
    assert!(drawn(&result, "ca") > 0.0);
    assert!(close(result.net, 20_000.0));
}

// ---- The answer does not depend on where the solver starts (§6.1), and bad figures draw nothing ----

const GUESSES: [Option<f64>; 6] = [None, Some(0.0), Some(9_875.0), Some(11_000.0), Some(10_100.0), Some(1.0e6)];

/// A declared cliff makes the net non-monotone: from a start above the answer the fixed point used
/// to settle on a larger gross, or at the balance.
#[test]
fn a_cliff_gives_the_same_gross_from_every_first_guess_and_never_a_short_net() {
    for balance in [1_000_000.0, 10_100.0] {
        let gross: Vec<(f64, f64)> = GUESSES
            .iter()
            .map(|guess| {
                let mut fx = Fx::new(Mode::Cliff, 0.2, IncomeBreakdown::default());
                fx.first_guess = *guess;
                let mut accounts = vec![pretax("p", "a", balance)];
                let result = ProportionalDrawdown.withdraw(&fx.settlement(), 7_900.0, &mut accounts);
                (total(&result), result.net)
            })
            .collect();
        assert!(gross.iter().all(|(g, _)| close(*g, gross[0].0)), "balance {balance}: {gross:?}");
        assert!(gross.iter().all(|(_, n)| *n >= 7_900.0 - 1e-6), "never short of the need: {gross:?}");
    }
}

/// A band steeper than 100% is allowed by §6.2; a start far above the answer used to drain the
/// account for a negative net.
#[test]
fn a_band_steeper_than_a_hundred_percent_never_yields_a_negative_net() {
    let outcomes: Vec<(f64, f64)> = GUESSES
        .iter()
        .map(|guess| {
            let mut fx = Fx::new(Mode::Steep, 0.2, income(&[("a", Character::Earnings, 95_000.0)]));
            fx.first_guess = *guess;
            let mut accounts = vec![pretax("p", "a", 18_000.0)];
            let result = ProportionalDrawdown.withdraw(&fx.settlement(), 3_900.0, &mut accounts);
            (total(&result), result.net)
        })
        .collect();
    assert!(outcomes.iter().all(|(g, n)| close(*g, outcomes[0].0) && close(*n, 3_900.0)), "{outcomes:?}");
}

/// A pack that returns a figure that is not a number draws nothing and says which hook it was.
#[test]
fn a_figure_that_is_not_a_number_draws_nothing_and_names_the_hook() {
    for (mode, hook) in [(Mode::NanTax, "tax"), (Mode::NanPart, "characterise")] {
        let fx = Fx::new(mode, 0.2, IncomeBreakdown::default());
        let stack = phased(&[stack_phase("p", ym(2026, 1), vec![by_account("p")])]);
        let drawdowns: [&dyn DrawdownStrategy; 2] = [&ProportionalDrawdown, &stack];
        for drawdown in drawdowns {
            let mut accounts = vec![pretax("p", "a", 100_000.0)];
            let result = drawdown.withdraw(&fx.settlement(), 1_000.0, &mut accounts);
            assert!(result.gross_by_account.is_empty() && close(balance(&accounts, "p"), 100_000.0), "{mode:?}");
            let warning = result.warnings.iter().find(|w| w.code == "solve.non_finite");
            assert_eq!(warning.map(|w| w.data["hook"].clone()), Some(serde_json::json!(hook)), "{mode:?}");
        }
    }
    // A need that is not a number, or infinite, is a failure too.
    for need in [f64::NAN, f64::INFINITY] {
        let fx = Fx::flat(0.2);
        let stack = phased(&[stack_phase("p", ym(2026, 1), Vec::new())]);
        let drawdowns: [&dyn DrawdownStrategy; 2] = [&ProportionalDrawdown, &stack];
        for drawdown in drawdowns {
            let mut accounts = vec![pretax("p", "a", 100.0)];
            let result = drawdown.withdraw(&fx.settlement(), need, &mut accounts);
            assert!(result.gross_by_account.is_empty() && close(balance(&accounts, "p"), 100.0), "{need}");
            assert!(result.warnings.iter().any(|w| w.code == "solve.non_finite"), "{need}");
        }
    }
    // The solver alone: a cost that is not a number is not an answer.
    assert!(solve(100.0, 1_000.0, |_| f64::NAN).is_nan());
}

/// A penalty of 100% or more takes everything and gives nothing, so the account is left alone.
#[test]
fn a_penalty_of_a_hundred_percent_or_more_leaves_the_account_alone() {
    for rate in [1.0, 1.5, f64::NAN] {
        let fx = Fx::flat(0.0);
        let mut accounts = vec![cash("early", "a", 100_000.0), cash("open", "a", 20_000.0)];
        accounts[0].access = Access::Penalised { rate };
        let result = ProportionalDrawdown.withdraw(&fx.settlement(), 50_000.0, &mut accounts);
        assert!(close(balance(&accounts, "early"), 100_000.0), "rate {rate}");
        assert!(result.net >= 0.0 && close(total(&result), 20_000.0));
        assert!(result.warnings.iter().any(|w| w.code == "solve.penalty_unusable"));
    }
}
