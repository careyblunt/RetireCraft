//! UK pension rules (uk.md §3, §5, §15) through the pack's hooks.
//!
//! R21: no expected value here comes from the code. Each is HMRC's own worked example, named where
//! used, or arithmetic shown step by step from the figures uk.md cites: the lump sum allowance
//! £268,275 and the lump sum and death benefit allowance £1,073,100 (§3.3); a PCLS of a third of
//! what is designated (§3.4); a UFPLS a quarter tax-free (§3.5); the MPAA £10,000 (§3.7); relief at
//! source at the basic rate of 20% (§5.2); the basic amount £3,600 (§15.1); and the annual allowance
//! £60,000, tapered by £1 for every £2 of adjusted income above £260,000 (§15.2).

use retirecraft_core::model::account::{EmployerRule, MatchTier, Role};
use retirecraft_core::model::plan::{Plan, PlanAccount};
use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{
    AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, Date, IncomeBreakdown,
    IncomeParts, Issue, Jurisdiction, PackData, PackState, PeriodCtx, PersonId, Rules, YearMonth,
};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::rules::UkState;
use serde_json::{Value, json};

use crate::fixture::{account, date, figures, person, plan};

const TOLERANCE: f64 = 1e-6;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < TOLERANCE, "{actual} is not {expected}");
}

pub(crate) fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// A workplace pension or SIPP for "a" with the access method and account facts given.
pub(crate) fn pension(id: &str, kind: &str, facts: Value, method: &str) -> PlanAccount {
    account(id, "a", kind, Role::PreTaxPension, facts, json!({ "access_method": method }))
}

/// Rules for one person "a", born on `birth`, with the person facts and accounts given.
pub(crate) fn rules_for(birth: Date, facts: Value, accounts: Vec<PlanAccount>) -> Result<Box<dyn Rules>, Vec<Issue>> {
    rules_retiring(birth, None, facts, accounts)
}

/// As [`rules_for`], with "a" retiring in `retirement` when given.
fn rules_retiring(
    birth: Date,
    retirement: Option<YearMonth>,
    facts: Value,
    accounts: Vec<PlanAccount>,
) -> Result<Box<dyn Rules>, Vec<Issue>> {
    let uk = UkPack::new();
    let mut a = person("a", birth);
    a.person.pack = PackData(facts);
    if let Some(month) = retirement {
        a.policy.retirement = month;
    }
    let mut p: Plan = plan(Some("eng"), vec![a]);
    p.accounts = accounts;
    uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02))
}

/// Someone aged 66 in 2026/27, long past the minimum pension age.
fn retired() -> Date {
    date(1960, 5, 15)
}

/// The whole tax year starting in April `year`.
pub(crate) fn ctx<'a>(year: i32, alive: &'a [PersonId], state: &'a PackState) -> PeriodCtx<'a> {
    PeriodCtx {
        period: 0,
        tax_year: year,
        start: ym(year, 4),
        end: ym(year + 1, 4),
        fraction: 1.0,
        region: Some("eng"),
        alive,
        state,
    }
}

pub(crate) fn income(parts: &[(Character, f64)]) -> IncomeBreakdown {
    let mut out = IncomeBreakdown::default();
    for (character, amount) in parts {
        *out.by_person.entry("a".to_owned()).or_default().entry(character.clone()).or_insert(0.0) += amount;
    }
    out
}

/// An account of "a" as a hook sees it.
pub(crate) struct View {
    id: String,
    owner: String,
    kind: String,
    role: Role,
    balance: f64,
    pack: PackData,
}

impl View {
    pub(crate) fn new(id: &str, kind: &str, balance: f64, pack: Value) -> Self {
        let role = if kind == "uk.cash" { Role::Cash } else { Role::PreTaxPension };
        Self { id: id.to_owned(), owner: "a".to_owned(), kind: kind.to_owned(), role, balance, pack: PackData(pack) }
    }

    pub(crate) fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: self.role,
            balance: self.balance,
            cost_basis: None,
            pack: &self.pack,
        }
    }
}

fn amount(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

/// Withdraws `gross` in tax year `year` and applies the effects, as the core does.
fn withdraw(r: &dyn Rules, state: &mut PackState, year: i32, acct: &View, gross: f64) -> IncomeParts {
    let alive = vec!["a".to_owned()];
    let parts = r.characterise(&ctx(year, &alive, state), &acct.view(), gross);
    r.apply(state, &parts.effects);
    parts
}

/// Contributes in tax year `year`, all year, and applies the effects.
pub(crate) fn contribute(
    r: &dyn Rules,
    state: &mut PackState,
    year: i32,
    acct: &View,
    earnings: f64,
    employee: f64,
    employer: f64,
) -> ContributionResult {
    contribute_in(r, state, year, acct, earnings, (employee, employer), (ym(year, 4), ym(year + 1, 3)))
}

/// As [`contribute`], accruing over `months` only, with `(employee, employer)` paid in them.
fn contribute_in(
    r: &dyn Rules,
    state: &mut PackState,
    year: i32,
    acct: &View,
    earnings: f64,
    (employee, employer): (f64, f64),
    months: (YearMonth, YearMonth),
) -> ContributionResult {
    let alive = vec!["a".to_owned()];
    let request = ContributionRequest { account: acct.id.clone(), employee, employer, months };
    let pay = income(&[(Character::Earnings, earnings)]);
    let mut results = r.contribute(&ctx(year, &alive, state), &pay, &[acct.view()], &[request]);
    assert_eq!(results.len(), 1);
    let result = results.remove(0);
    r.apply(state, &result.effects);
    result
}

pub(crate) fn uk(state: &PackState) -> Option<&UkState> {
    state.get::<UkState>()
}

pub(crate) fn codes(warnings: &[retirecraft_core::Warning]) -> Vec<&'static str> {
    warnings.iter().map(|w| w.code).collect()
}

#[test]
fn a_ufpls_is_a_quarter_tax_free_and_uses_the_lump_sum_allowance() {
    // PTM174100 "Lilian" [S42]: £200,000 of lifetime allowance used before 6 April 2024 leaves
    // £268,275 − £50,000 = £218,275; a UFPLS of £10,000 is £2,500 tax-free and £7,500 taxable,
    // leaving £215,775.
    let r = rules_for(
        retired(),
        json!({ "lump_sum_allowance_used": 50_000.0, "lump_sum_and_death_benefit_allowance_used": 50_000.0 }),
        vec![pension("dc", "uk.sipp", json!({}), "ufpls")],
    )
    .unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let parts = withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 2_500.0);
    close(amount(&parts, &Character::PensionTaxable), 7_500.0);
    let remaining =
        r.state_view(&state).into_iter().find(|l| l.label_key == "Lump sum allowance remaining").map(|l| l.value);
    close(remaining.unwrap(), 215_775.0);
    // §3.7, PTM056520 item 4 [S55]: the first UFPLS triggers the MPAA.
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&ym(2026, 4)));
}

#[test]
fn the_pre_2024_lifetime_allowance_percentage_comes_off_both_allowances() {
    // PTM174100 "George" [S42]: £100,000 of lifetime allowance used leaves £268,275 − 25% ×
    // £100,000 = £243,275. Entered as a share of the standard lifetime allowance of £1,073,100
    // (FA 2024 Sch 9 para 129(4A) [S127]).
    let r = rules_for(
        retired(),
        json!({ "lifetime_allowance_used_before_2024": 100_000.0 / 1_073_100.0 }),
        vec![pension("dc", "uk.sipp", json!({}), "drawdown")],
    )
    .unwrap();
    let state = r.initial_state();
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 25_000.0);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 25_000.0);
    let remaining =
        r.state_view(&state).into_iter().find(|l| l.label_key == "Lump sum allowance remaining").map(|l| l.value);
    close(remaining.unwrap(), 243_275.0);
}

#[test]
fn a_lifetime_allowance_used_in_full_leaves_both_allowances_at_nil() {
    // §3.3: FA 2024 Sch 9 para 128(3)(b), (5)(b), (6) [S127]. 120% of the lifetime allowance used
    // is 1.2 × £1,073,100 = £1,287,720. The LSA counts 25% of it as used, £321,930, more than
    // £268,275: none is left, never less than nil. The LSDBA counts 100% of it once it is at least
    // the lifetime allowance (para 128(6)(a)(zi)), £1,287,720, more than £1,073,100: none is left.
    // So no withdrawal is tax-free.
    let r = rules_for(
        retired(),
        json!({ "lifetime_allowance_used_before_2024": 1.2 }),
        vec![pension("dc", "uk.sipp", json!({}), "ufpls")],
    )
    .unwrap();
    let mut state = r.initial_state();
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 321_930.0);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 1_287_720.0);
    for line in r.state_view(&state).into_iter().filter(|l| l.person.is_some()) {
        close(line.value, 0.0);
    }
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let parts = withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 0.0);
    close(amount(&parts, &Character::PensionTaxable), 10_000.0);

    // Below 100% the LSDBA takes 25% too (para 128(6)(b)): 50% used is £536,550, a quarter of it
    // £134,137.50 against each allowance.
    let r = rules_for(retired(), json!({ "lifetime_allowance_used_before_2024": 0.5 }), Vec::new()).unwrap();
    let state = r.initial_state();
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 134_137.5);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 134_137.5);
}

#[test]
fn exactly_the_whole_lifetime_allowance_used_takes_all_of_the_lsdba() {
    // §3.3: FA 2024 Sch 9 para 128(6)(a)(zi) [S127] applies when the amount used is "equal to or
    // greater than" the lifetime allowance. At exactly 100%, 1.0 × £1,073,100: the LSDBA counts all
    // £1,073,100 as used, the LSA a quarter, £268,275, which is all of it. Just below, at 99%, both
    // count a quarter: 0.25 × 0.99 × £1,073,100 = £265,592.25.
    let r = rules_for(retired(), json!({ "lifetime_allowance_used_before_2024": 1.0 }), Vec::new()).unwrap();
    let state = r.initial_state();
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 268_275.0);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 1_073_100.0);
    let r = rules_for(retired(), json!({ "lifetime_allowance_used_before_2024": 0.99 }), Vec::new()).unwrap();
    let state = r.initial_state();
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 265_592.25);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 265_592.25);
}

#[test]
fn drawdown_takes_tax_free_cash_first_by_designating_three_times_it() {
    // PTM063240 example 1 [S49]: from a £400,000 pot, designating £300,000 gives a PCLS of
    // £100,000, a third of it. Asking £100,000 of drawdown: £100,000 tax-free, £300,000 designated,
    // so all of the £300,000 left is in drawdown.
    let r = rules_for(
        retired(),
        json!({}),
        vec![pension("dc", "uk.dc_workplace", json!({ "relief": "net_pay" }), "drawdown")],
    )
    .unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.dc_workplace", 400_000.0, json!({ "relief": "net_pay" }));
    let parts = withdraw(r.as_ref(), &mut state, 2026, &pot, 100_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 100_000.0);
    close(amount(&parts, &Character::PensionTaxable), 0.0);
    close(uk(&state).unwrap().drawdown_share.get("dc").copied().unwrap(), 1.0);
    // PTM056530 [S56]: a PCLS does not trigger the MPAA.
    assert!(uk(&state).unwrap().mpaa_triggered.is_empty());

    // The next £10,000 is income from the drawdown fund: all taxable, and a trigger (PTM056520
    // item 1 [S55]).
    let fund = View::new("dc", "uk.dc_workplace", 300_000.0, json!({ "relief": "net_pay" }));
    let parts = withdraw(r.as_ref(), &mut state, 2027, &fund, 10_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 0.0);
    close(amount(&parts, &Character::PensionTaxable), 10_000.0);
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&ym(2027, 4)));
}

#[test]
fn a_pension_with_no_access_method_takes_tax_free_cash_first_as_drawdown() {
    // uk.md §23.2, decided by the lead: not entered, flexi-access drawdown. So PTM063240 example 1
    // [S49] holds as above: £100,000 asked from a £400,000 pot is all tax-free cash, where a UFPLS
    // would make a quarter of it, £25,000, tax-free (§3.5 [S50]).
    let r =
        rules_for(retired(), json!({}), vec![account("dc", "a", "uk.sipp", Role::PreTaxPension, json!({}), json!({}))])
            .unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 400_000.0, json!({}));
    let parts = withdraw(r.as_ref(), &mut state, 2026, &pot, 100_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 100_000.0);
    close(amount(&parts, &Character::PensionTaxable), 0.0);
}

#[test]
fn tax_free_cash_stops_where_the_lump_sum_allowance_runs_out() {
    // PTM063300 [S50]: the tax-free part of a UFPLS is the lower of 25% and the allowances left.
    // £268,275 − £263,275 = £5,000 left; a UFPLS of £40,000 would be £10,000 tax-free, so £5,000 is
    // and £35,000 is taxable. Then nothing more is tax-free.
    let r = rules_for(
        retired(),
        json!({ "lump_sum_allowance_used": 263_275.0 }),
        vec![pension("dc", "uk.sipp", json!({}), "ufpls")],
    )
    .unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 500_000.0, json!({}));
    let parts = withdraw(r.as_ref(), &mut state, 2026, &pot, 40_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 5_000.0);
    close(amount(&parts, &Character::PensionTaxable), 35_000.0);
    let reached = parts.warnings.iter().find(|w| w.code == "uk.lump_sum_allowance_reached").map(|w| w.data.clone());
    assert_eq!(reached, Some(json!({ "allowance": "lump_sum_allowance", "withheld": 5_000.0 })));
    let parts = withdraw(r.as_ref(), &mut state, 2027, &pot, 40_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 0.0);
}

#[test]
fn the_lump_sum_allowance_used_never_exceeds_the_allowance() {
    // §3.3: each event uses only what is left (s.637Q(4)). Relation: whatever the withdrawals, by
    // either method and from two pots, the allowance used stays within £268,275.
    for method in ["ufpls", "drawdown"] {
        let r = rules_for(
            retired(),
            json!({}),
            vec![pension("one", "uk.sipp", json!({}), method), pension("two", "uk.sipp", json!({}), method)],
        )
        .unwrap();
        let mut state = r.initial_state();
        for (year, gross) in [(2026, 150_000.0), (2027, 400_000.0), (2028, 90_000.0), (2029, 1_000_000.0)] {
            for id in ["one", "two"] {
                let pot = View::new(id, "uk.sipp", 2_000_000.0, json!({}));
                withdraw(r.as_ref(), &mut state, year, &pot, gross);
                let used = uk(&state).unwrap().lsa_used.get("a").copied().unwrap_or(0.0);
                assert!(used <= 268_275.0 + TOLERANCE, "{method}: {used}");
            }
        }
    }
}

#[test]
fn after_a_ufpls_a_contribution_above_the_mpaa_is_credited_with_a_warning() {
    // Appendix E case 2. A UFPLS in 2026/27 triggers the MPAA (§3.7). In 2027/28 £12,000 gross
    // against £10,000: all £12,000 lands, £2,000 over, with a warning; the charge is not modelled
    // (§15.5). At relief at source the member pays 80% of it: £9,600.
    let r = rules_for(retired(), json!({}), vec![pension("dc", "uk.sipp", json!({}), "ufpls")]).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    let result = contribute(r.as_ref(), &mut state, 2027, &pot, 50_000.0, 12_000.0, 0.0);
    close(result.to_pot, 12_000.0);
    close(result.refused, 0.0);
    close(result.cost_to_member, 9_600.0);
    assert_eq!(codes(&result.warnings), vec!["uk.mpaa_exceeded"]);
    let over = result.warnings.first().and_then(|w| w.data["over_by"].as_f64());
    close(over.unwrap(), 2_000.0);
    // The relief-at-source record is the accepted amount (#75 review): here all of it.
    close(uk(&state).unwrap().ras_gross.get(&("a".to_owned(), 2027)).copied().unwrap(), 12_000.0);
}

#[test]
fn the_employer_match_is_credited_with_the_member_s_contribution_above_the_mpaa() {
    // #50: a matched share follows what the member pays, and above the MPAA the member's
    // contribution is still accepted (§15.5). The MPAA's £10,000 is £6,000 used; the member's
    // £3,000 and the employer's £2,500 match both land, £11,500 in all, £1,500 over.
    let mut dc = pension("dc", "uk.dc_workplace", json!({ "relief": "relief_at_source" }), "ufpls");
    dc.policy.employer = Some(EmployerRule {
        fixed_percent: 0.0,
        tiers: vec![MatchTier { employee_percent: 0.05, match_percent: 1.0 }],
    });
    let r = rules_for(retired(), json!({ "mpaa_triggered": { "year": 2025, "month": 6 } }), vec![dc]).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.dc_workplace", 100_000.0, json!({ "relief": "relief_at_source" }));
    let first = contribute(r.as_ref(), &mut state, 2026, &pot, 50_000.0, 6_000.0, 0.0);
    close(first.to_pot, 6_000.0);
    assert!(first.warnings.is_empty());
    let second = contribute(r.as_ref(), &mut state, 2026, &pot, 50_000.0, 3_000.0, 2_500.0);
    close(second.to_pot, 5_500.0);
    let over = second.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").and_then(|w| w.data["over_by"].as_f64());
    close(over.unwrap(), 1_500.0);
}

#[test]
fn inputs_paid_before_the_trigger_in_its_year_are_tested_at_the_year_end() {
    // §3.7, §8 S3: in the trigger year only inputs after the trigger count, and the trigger falls
    // inside its month, so that month counts (#348). £12,000 accrues evenly April 2026 to March
    // 2027; a UFPLS triggers the MPAA in April 2026, so all 12 months count: £12,000 × 12/12 =
    // £12,000, £2,000 over £10,000 (before #348, 11/12 and £1,000 over). It was paid before the
    // trigger was known, so it is credited and `end_period` warns.
    let r = rules_for(retired(), json!({}), vec![pension("dc", "uk.sipp", json!({}), "ufpls")]).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let paid = contribute(r.as_ref(), &mut state, 2026, &pot, 50_000.0, 12_000.0, 0.0);
    close(paid.to_pot, 12_000.0);
    withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    let alive = vec!["a".to_owned()];
    let end = r.end_period(&ctx(2026, &alive, &state), &[pot.view()], &income(&[(Character::Earnings, 50_000.0)]));
    assert!(codes(&end.warnings).contains(&"uk.mpaa_triggered"));
    let over = end.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(over.flatten().unwrap(), 2_000.0);
}

#[test]
fn the_mpaa_trigger_month_is_the_retirement_month_when_it_falls_inside_the_period() {
    // Seam walk-through decision 4: retiring in October 2026, inside 2026/27, puts the trigger in
    // October. October to March count, the trigger month included (§3.7; #348): 6 of 12 months.
    // £20,000 over the year counts £20,000 × 6/12 = £10,000, within £10,000; £36,000 counts
    // £18,000, over by £8,000. (Before #348 only November to March counted, 5/12: £24,000 was
    // the amount at £10,000, and £36,000 was £5,000 over.)
    let pension = || pension("dc", "uk.sipp", json!({}), "ufpls");
    let r = rules_retiring(retired(), Some(ym(2026, 10)), json!({}), vec![pension()]).unwrap();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let mut state = r.initial_state();
    withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&ym(2026, 10)));
    let within = contribute(r.as_ref(), &mut state.clone(), 2026, &pot, 50_000.0, 20_000.0, 0.0);
    assert!(!codes(&within.warnings).contains(&"uk.mpaa_exceeded"));
    let over = contribute(r.as_ref(), &mut state, 2026, &pot, 50_000.0, 36_000.0, 0.0);
    let by = over.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 8_000.0);
}

#[test]
fn relief_at_source_grosses_up_eighty_pounds_to_one_hundred() {
    // PTM044220 [S57]: £100 gross costs the member £80; the scheme claims £20 at the basic rate.
    let r = rules_for(retired(), json!({}), vec![pension("sipp", "uk.sipp", json!({}), "drawdown")]).unwrap();
    let mut state = r.initial_state();
    let sipp = View::new("sipp", "uk.sipp", 0.0, json!({}));
    let result = contribute(r.as_ref(), &mut state, 2026, &sipp, 30_000.0, 100.0, 0.0);
    close(result.to_pot, 100.0);
    close(result.cost_to_member, 80.0);
    assert!(result.warnings.is_empty());
}

#[test]
fn a_workplace_pension_with_no_relief_method_takes_relief_at_source() {
    // uk.md §23.1, decided by the lead: not entered, relief at source. So PTM044220 [S57] holds:
    // £100 gross costs the member £80, where net pay would cost the whole £100 (§5.3 [S58]).
    let r = rules_for(retired(), json!({}), vec![pension("dc", "uk.dc_workplace", json!({}), "drawdown")]).unwrap();
    let mut state = r.initial_state();
    let dc = View::new("dc", "uk.dc_workplace", 0.0, json!({}));
    let result = contribute(r.as_ref(), &mut state, 2026, &dc, 30_000.0, 100.0, 0.0);
    close(result.to_pot, 100.0);
    close(result.cost_to_member, 80.0);
}

#[test]
fn relief_at_source_without_earnings_stops_at_the_basic_amount() {
    // §15.1, s.190 [S115], gov.uk [S116]: with no earnings relief is on up to £3,600 gross, £2,880
    // paid. £5,000 gross asked: £3,600 relieved, costing £2,880; the other £1,400 is credited
    // without relief and costs £1,400 in full: £4,280.
    let r = rules_for(retired(), json!({}), vec![pension("sipp", "uk.sipp", json!({}), "drawdown")]).unwrap();
    let mut state = r.initial_state();
    let sipp = View::new("sipp", "uk.sipp", 0.0, json!({}));
    let result = contribute(r.as_ref(), &mut state, 2026, &sipp, 0.0, 5_000.0, 0.0);
    close(result.to_pot, 5_000.0);
    close(result.cost_to_member, 4_280.0);
    assert_eq!(codes(&result.warnings), vec!["uk.relief_limit_exceeded"]);
}

#[test]
fn net_pay_takes_the_contribution_off_earnings_before_tax() {
    // §5.3 [S58]: £50,000 of pay with £5,000 by net pay. Taxable (£50,000 − £5,000) − £12,570 =
    // £32,430 at 20% = £6,486, against (£50,000 − £12,570) × 20% = £7,486 without: relief of £1,000,
    // 20% of £5,000, with nothing added to the pot.
    let facts = json!({ "relief": "net_pay" });
    let r = rules_for(retired(), json!({}), vec![pension("dc", "uk.dc_workplace", facts.clone(), "drawdown")]).unwrap();
    let alive = vec!["a".to_owned()];
    let pay = income(&[(Character::Earnings, 50_000.0)]);
    let before = r.initial_state();
    close(r.tax(&ctx(2026, &alive, &before), &pay).total, 7_486.0);
    let mut state = r.initial_state();
    let dc = View::new("dc", "uk.dc_workplace", 0.0, facts);
    let result = contribute(r.as_ref(), &mut state, 2026, &dc, 50_000.0, 5_000.0, 0.0);
    close(result.to_pot, 5_000.0);
    close(result.cost_to_member, 5_000.0);
    let taxed = r.tax(&ctx(2026, &alive, &state), &pay);
    close(taxed.total, 6_486.0);
    let line = taxed.lines.iter().find(|l| l.label_key == "Net pay pension contributions taken off earnings");
    close(line.unwrap().base, 5_000.0);
}

#[test]
fn a_contribution_never_raises_the_member_s_tax() {
    // §5.2, §5.3: relief at source extends the bands and lowers adjusted net income; net pay lowers
    // earnings. Relation over a grid of earnings and contributions, by both methods.
    for relief in ["relief_at_source", "net_pay"] {
        let facts = json!({ "relief": relief });
        let r =
            rules_for(retired(), json!({}), vec![pension("dc", "uk.dc_workplace", facts.clone(), "drawdown")]).unwrap();
        let alive = vec!["a".to_owned()];
        for earnings in [0.0, 8_000.0, 30_000.0, 55_000.0, 105_000.0, 130_000.0, 300_000.0] {
            let pay = income(&[(Character::Earnings, earnings)]);
            let without = r.tax(&ctx(2026, &alive, &r.initial_state()), &pay).total;
            for gross in [500.0, 3_600.0, 20_000.0, 70_000.0] {
                let mut state = r.initial_state();
                let dc = View::new("dc", "uk.dc_workplace", 0.0, facts.clone());
                contribute(r.as_ref(), &mut state, 2026, &dc, earnings, gross, 0.0);
                let with = r.tax(&ctx(2026, &alive, &state), &pay).total;
                assert!(with <= without + TOLERANCE, "{relief} {earnings} {gross}: {with} > {without}");
            }
        }
    }
}

#[test]
fn the_annual_allowance_tapers_and_a_contribution_above_it_is_named() {
    // §15.2: adjusted income £300,000 and threshold income above £200,000 cut the allowance by
    // (£300,000 − £260,000) / 2 = £20,000, to £40,000. Pay of £255,000 and £45,000 from the
    // employer: threshold income £255,000; adjusted income £255,000 + £45,000 = £300,000. Inputs of
    // £45,000 pass £40,000 by £5,000: a warning only, the contribution is credited.
    let facts = json!({ "relief": "net_pay" });
    let r = rules_for(retired(), json!({}), vec![pension("dc", "uk.dc_workplace", facts.clone(), "drawdown")]).unwrap();
    let alive = vec!["a".to_owned()];
    let dc = View::new("dc", "uk.dc_workplace", 0.0, facts);
    let year_end = |earnings: f64| {
        let mut state = r.initial_state();
        let paid = contribute(r.as_ref(), &mut state, 2026, &dc, earnings, 0.0, 45_000.0);
        close(paid.to_pot, 45_000.0);
        let pay = income(&[(Character::Earnings, earnings)]);
        r.end_period(&ctx(2026, &alive, &state), &[dc.view()], &pay).warnings
    };
    let warnings = year_end(255_000.0);
    let found = warnings.iter().find(|w| w.code == "uk.annual_allowance_exceeded").map(|w| w.data.clone()).unwrap();
    close(found["allowance"].as_f64().unwrap(), 40_000.0);
    close(found["over_by"].as_f64().unwrap(), 5_000.0);
    assert_eq!(found["tapered"], json!(true));
    // With pay of £100,000 there is no taper, and £45,000 is within £60,000.
    assert!(!codes(&year_end(100_000.0)).contains(&"uk.annual_allowance_exceeded"));
}

#[test]
fn the_pack_maximum_is_relievable_earnings() {
    // §15.1, s.190 [S115]: relief up to relevant UK earnings, or £3,600 at relief at source if
    // higher; none at 75 or over; within the MPAA once it applies (§3.7).
    let alive = vec!["a".to_owned()];
    let months = (ym(2026, 4), ym(2027, 3));
    let most = |birth: Date, facts: Value, kind: &str, relief: Value, earnings: f64| {
        let r = rules_for(birth, facts, vec![pension("dc", kind, relief.clone(), "drawdown")]).unwrap();
        let state = r.initial_state();
        let acct = View::new("dc", kind, 0.0, relief);
        r.contribution_maximum(
            &ctx(2026, &alive, &state),
            &income(&[(Character::Earnings, earnings)]),
            &acct.view(),
            months,
        )
    };
    let ras = json!({ "relief": "relief_at_source" });
    let net = json!({ "relief": "net_pay" });
    close(most(retired(), json!({}), "uk.sipp", json!({}), 20_000.0).unwrap(), 20_000.0);
    close(most(retired(), json!({}), "uk.sipp", json!({}), 0.0).unwrap(), 3_600.0);
    close(most(retired(), json!({}), "uk.dc_workplace", ras, 2_000.0).unwrap(), 3_600.0);
    close(most(retired(), json!({}), "uk.dc_workplace", net, 2_000.0).unwrap(), 2_000.0);
    // Born 1950: 75 in 2025, before the year starts.
    close(most(date(1950, 5, 15), json!({}), "uk.sipp", json!({}), 20_000.0).unwrap(), 0.0);
    let triggered = json!({ "mpaa_triggered": { "year": 2025, "month": 6 } });
    close(most(retired(), triggered, "uk.sipp", json!({}), 20_000.0).unwrap(), 10_000.0);
}

#[test]
fn contributions_in_months_from_the_75th_birthday_month_get_no_relief() {
    // s.188(3)(a), §9 Q11 (an age is reached in the birthday month): born October 1951, so October
    // 2026 to March 2027 is after 75. £12,000 paid in those months gets none: it costs the full
    // £12,000 and is named. The same £12,000 paid in April to September 2026 costs £9,600.
    let born = date(1951, 10, 15);
    let r = rules_for(born, json!({}), vec![pension("dc", "uk.sipp", json!({}), "drawdown")]).unwrap();
    let alive = vec!["a".to_owned()];
    let sipp = View::new("dc", "uk.sipp", 0.0, json!({}));
    let state = r.initial_state();
    let pay = income(&[(Character::Earnings, 20_000.0)]);
    let pay_in = |months: (YearMonth, YearMonth)| {
        let request = ContributionRequest { account: sipp.id.clone(), employee: 12_000.0, employer: 0.0, months };
        r.contribute(&ctx(2026, &alive, &state), &pay, &[sipp.view()], &[request]).remove(0)
    };
    let after = pay_in((ym(2026, 10), ym(2027, 3)));
    close(after.cost_to_member, 12_000.0);
    let unrelieved =
        after.warnings.iter().find(|w| w.code == "uk.no_relief_after_75").map(|w| w.data["unrelieved"].as_f64());
    close(unrelieved.flatten().unwrap(), 12_000.0);
    let before = pay_in((ym(2026, 4), ym(2026, 9)));
    close(before.cost_to_member, 9_600.0);
    assert!(before.warnings.is_empty(), "{:?}", codes(&before.warnings));
}

#[test]
fn tax_free_cash_moves_to_cash_within_a_quarter_of_the_pot() {
    // docs/07 §7.8, seam walk-through S2: the conversion pair is PCLS only (§3.4). From £400,000
    // uncrystallised the most is £100,000 (PTM063240 example 1 [S49]), designating £300,000: all of
    // the £300,000 left is in drawdown. £100,001 is refused.
    let r = rules_for(retired(), json!({}), vec![pension("sipp", "uk.sipp", json!({}), "drawdown")]).unwrap();
    assert!(r.conversions().iter().any(|c| c.from == "uk.sipp" && c.to == "uk.cash"));
    let mut state = r.initial_state();
    let alive = vec!["a".to_owned()];
    let sipp = View::new("sipp", "uk.sipp", 400_000.0, json!({}));
    let cash = View::new("cash", "uk.cash", 0.0, json!({}));
    let refused = r.characterise_conversion(&ctx(2026, &alive, &state), &sipp.view(), &cash.view(), 100_001.0);
    assert_eq!(refused.err().map(|i| i.code), Some("uk.tax_free_cash_above_limit".to_owned()));
    let parts = r.characterise_conversion(&ctx(2026, &alive, &state), &sipp.view(), &cash.view(), 100_000.0).unwrap();
    close(amount(&parts, &Character::PensionTaxFree), 100_000.0);
    r.apply(&mut state, &parts.effects);
    close(uk(&state).unwrap().drawdown_share.get("sipp").copied().unwrap(), 1.0);
    close(uk(&state).unwrap().lsa_used.get("a").copied().unwrap(), 100_000.0);
    assert!(uk(&state).unwrap().mpaa_triggered.is_empty(), "a PCLS is not a trigger (PTM056530 [S56])");

    // §3.1: none before the minimum pension age. Born 1980, 46 in 2026/27.
    let young =
        rules_for(date(1980, 5, 15), json!({}), vec![pension("sipp", "uk.sipp", json!({}), "drawdown")]).unwrap();
    let state = young.initial_state();
    assert!(young.characterise_conversion(&ctx(2026, &alive, &state), &sipp.view(), &cash.view(), 1_000.0).is_err());
}

#[test]
fn funds_in_drawdown_before_the_2028_rise_keep_paying_but_nothing_new_is_taken() {
    // §3.1, §9 Q7. Born 15 May 1972: 55 in May 2027, but 57 is the age in force from 2028/29 and
    // is not met until May 2029. Funds designated before the rise, entered as already in
    // drawdown, keep paying. A pot with nothing
    // in drawdown is closed; one with funds in drawdown is open and pays from them alone, all
    // taxable, designating nothing new.
    let birth = date(1972, 5, 15);
    let alive = vec!["a".to_owned()];
    let r = rules_for(
        birth,
        json!({}),
        vec![
            pension("none", "uk.sipp", json!({}), "drawdown"),
            pension("some", "uk.sipp", json!({ "crystallised": 40_000.0 }), "drawdown"),
        ],
    )
    .unwrap();
    let mut state = r.initial_state();
    let none = View::new("none", "uk.sipp", 100_000.0, json!({}));
    let some = View::new("some", "uk.sipp", 100_000.0, json!({ "crystallised": 40_000.0 }));
    assert_eq!(r.access(&ctx(2028, &alive, &state), &none.view()), retirecraft_core::Access::Closed);
    assert_eq!(r.access(&ctx(2028, &alive, &state), &some.view()), retirecraft_core::Access::Open);
    let parts = withdraw(r.as_ref(), &mut state, 2028, &some, 10_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 0.0);
    close(amount(&parts, &Character::PensionTaxable), 10_000.0);
    // £40,000 − £10,000 of £90,000 left is in drawdown: a third.
    close(uk(&state).unwrap().drawdown_share.get("some").copied().unwrap(), 1.0 / 3.0);
}

/// Rules for "a" with one SIPP "dc" and one planned annuity from it with this escalation.
fn rules_buying(facts: Value, escalation: Escalation, account_facts: Value) -> Result<Box<dyn Rules>, Vec<Issue>> {
    rules_buying_from(facts, escalation, pension("dc", "uk.sipp", account_facts, "drawdown"))
}

/// As [`rules_buying`], from the SIPP given, whose id is "dc".
pub(crate) fn rules_buying_from(
    facts: Value,
    escalation: Escalation,
    dc: PlanAccount,
) -> Result<Box<dyn Rules>, Vec<Issue>> {
    let uk = UkPack::new();
    let mut a = person("a", retired());
    a.person.pack = PackData(facts);
    let mut p: Plan = plan(Some("eng"), vec![a]);
    p.accounts = vec![dc];
    p.annuities = vec![annuity(escalation, ym(2026, 6))];
    uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02))
}

/// An annuity bought from "dc" in `when` with all of the pot, tax-free cash first.
pub(crate) fn annuity(escalation: Escalation, when: YearMonth) -> AnnuityEvent {
    AnnuityEvent {
        from: "dc".to_owned(),
        when: retirecraft_core::model::stream::StreamBoundary::Date(when),
        amount: AnnuityAmount::Share(1.0),
        tax_free_first: true,
        rate: 0.06,
        escalation,
        survivor: None,
        guarantee_years: None,
    }
}

/// Buys an annuity with this escalation with `amount` from the pot in June 2026, in tax year 2026,
/// and applies the effects, as the core does.
pub(crate) fn buy(
    r: &dyn Rules,
    state: &mut PackState,
    pot: &View,
    escalation: Escalation,
    amount: f64,
    tax_free_first: bool,
) -> Result<AnnuityFunding, Issue> {
    buy_in(r, state, pot, escalation, ym(2026, 6), amount, tax_free_first)
}

/// As [`buy`], bought in `when`, in the tax year that month falls in (April to March).
fn buy_in(
    r: &dyn Rules,
    state: &mut PackState,
    pot: &View,
    escalation: Escalation,
    when: YearMonth,
    amount: f64,
    tax_free_first: bool,
) -> Result<AnnuityFunding, Issue> {
    let alive = vec!["a".to_owned()];
    let year = if when.month >= 4 { when.year } else { when.year - 1 };
    let event = annuity(escalation, when);
    let funding = r.annuity_purchase(&ctx(year, &alive, state), &pot.view(), &event, when, amount, tax_free_first)?;
    r.apply(state, &funding.effects);
    Ok(funding)
}

fn lsa_left(r: &dyn Rules, state: &PackState) -> Option<f64> {
    r.state_view(state).into_iter().find(|l| l.label_key == "Lump sum allowance remaining").map(|l| l.value)
}

#[test]
fn a_purchase_takes_a_quarter_tax_free_and_the_rest_buys_taxable_income() {
    // §3.6 [S53; S49 para 2B]: £100,000 from uncrystallised funds. T = min(100,000 / 4, £268,275,
    // £1,073,100) = £25,000 tax-free; the premium is £75,000, of which a third is £25,000, the
    // tax-free cash. It uses £25,000 of both allowances: £268,275 − £25,000 = £243,275 left.
    let r = rules_buying(json!({}), Escalation::Level, json!({})).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let funding = buy(r.as_ref(), &mut state, &pot, Escalation::Level, 100_000.0, true).unwrap();
    close(funding.tax_free_cash, 25_000.0);
    close(funding.premium, 75_000.0);
    close(funding.premium / 3.0, funding.tax_free_cash);
    // Its income is pension income, taxed through the NSND band (§2.4, §3.6).
    assert_eq!(funding.income_character, Character::Annuity);
    close(lsa_left(r.as_ref(), &state).unwrap(), 243_275.0);
    close(uk(&state).unwrap().lsdba_used.get("a").copied().unwrap(), 25_000.0);
}

#[test]
fn a_purchase_without_tax_free_first_takes_no_cash() {
    let r = rules_buying(json!({}), Escalation::Level, json!({})).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let funding = buy(r.as_ref(), &mut state, &pot, Escalation::Level, 100_000.0, false).unwrap();
    close(funding.tax_free_cash, 0.0);
    close(funding.premium, 100_000.0);
    close(lsa_left(r.as_ref(), &state).unwrap(), 268_275.0);
}

#[test]
fn a_short_lump_sum_allowance_leaves_less_tax_free() {
    // §3.6, §3.3: £250,000 of the £268,275 allowance used leaves £18,275. A quarter of £100,000 is
    // £25,000, so the allowance binds: T = £18,275 and the premium £100,000 − £18,275 = £81,725.
    let r = rules_buying(
        json!({ "lump_sum_allowance_used": 250_000.0, "lump_sum_and_death_benefit_allowance_used": 250_000.0 }),
        Escalation::Level,
        json!({}),
    )
    .unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let funding = buy(r.as_ref(), &mut state, &pot, Escalation::Level, 100_000.0, true).unwrap();
    close(funding.tax_free_cash, 18_275.0);
    close(funding.premium, 81_725.0);
    close(lsa_left(r.as_ref(), &state).unwrap(), 0.0);
}

#[test]
fn money_already_in_drawdown_buys_with_no_tax_free_cash() {
    // §3.6 [S53; S47]: 40% of the £100,000 is in the drawdown fund, so £100,000 splits £60,000
    // uncrystallised and £40,000 from the fund. T = 60,000 / 4 = £15,000; the premium is £85,000.
    let facts = json!({ "crystallised": 40_000.0 });
    let r = rules_buying(json!({}), Escalation::Level, facts.clone()).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, facts);
    let funding = buy(r.as_ref(), &mut state, &pot, Escalation::Level, 100_000.0, true).unwrap();
    close(funding.tax_free_cash, 15_000.0);
    close(funding.premium, 85_000.0);
    // The whole pot in drawdown: none.
    let all = json!({ "crystallised": 100_000.0 });
    let r = rules_buying(json!({}), Escalation::Level, all.clone()).unwrap();
    let mut state = r.initial_state();
    let funding =
        buy(r.as_ref(), &mut state, &View::new("dc", "uk.sipp", 100_000.0, all), Escalation::Level, 100_000.0, true)
            .unwrap();
    close(funding.tax_free_cash, 0.0);
    close(funding.premium, 100_000.0);
}

#[test]
fn only_an_annuity_that_can_fall_triggers_the_mpaa_and_a_later_contribution_over_it_warns() {
    // §3.6 [S55 item 6; S56 item 5]: an annuity that can decrease triggers the MPAA; one that
    // cannot does not. A level or rising annuity cannot. A fixed rate of −2% a year falls. A
    // price-linked one whose account doesn't say how far it can fall is taken to fall by more than
    // the retail prices index allows, so it triggers (§3.6, §9 Q10, #175). After the trigger
    // £12,000 against £10,000 is credited in full, £2,000 over, with a warning (§3.7, §15.5).
    for (escalation, triggers) in [
        (Escalation::Level, false),
        (Escalation::Fixed(0.03), false),
        (Escalation::Inflation, true),
        (Escalation::Fixed(-0.02), true),
    ] {
        let r = rules_buying(json!({}), escalation, json!({})).unwrap();
        let mut state = r.initial_state();
        let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
        buy(r.as_ref(), &mut state, &pot, escalation, 100_000.0, true).unwrap();
        assert_eq!(uk(&state).unwrap().mpaa_triggered.contains_key("a"), triggers, "{escalation:?}");
        let result = contribute(r.as_ref(), &mut state, 2027, &pot, 50_000.0, 12_000.0, 0.0);
        close(result.to_pot, 12_000.0);
        if triggers {
            assert_eq!(codes(&result.warnings), vec!["uk.mpaa_exceeded"]);
            close(result.warnings.first().and_then(|w| w.data["over_by"].as_f64()).unwrap(), 2_000.0);
        } else {
            assert!(result.warnings.is_empty(), "{escalation:?}");
        }
    }
}

/// Rules for "a" with one SIPP "dc" funding a level annuity bought in June 2026 and one that falls
/// 2% a year bought in October 2026.
fn rules_buying_level_and_falling() -> Result<Box<dyn Rules>, Vec<Issue>> {
    let uk = UkPack::new();
    let mut p: Plan = plan(Some("eng"), vec![person("a", retired())]);
    p.accounts = vec![pension("dc", "uk.sipp", json!({}), "drawdown")];
    p.annuities = vec![annuity(Escalation::Level, ym(2026, 6)), annuity(Escalation::Fixed(-0.02), ym(2026, 10))];
    uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02))
}

#[test]
fn of_two_annuities_from_one_pension_only_the_one_that_can_fall_triggers_the_mpaa_from_its_first_payment() {
    // §3.6 [S56 item 5; S55 item 6]: a level annuity cannot decrease, so buying it is no flexible
    // access; one that falls 2% a year can, and triggers the MPAA immediately before its first
    // payment, which is the month after purchase (docs/07 §7.11 step 3): bought in October 2026,
    // first paid in November 2026. Each purchase is judged on its own annuity, not the pension's
    // other purchases (#129).
    let r = rules_buying_level_and_falling().unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    buy_in(r.as_ref(), &mut state, &pot, Escalation::Level, ym(2026, 6), 50_000.0, true).unwrap();
    assert!(!uk_state_triggered(&state), "the level annuity does not trigger");
    let rest = View::new("dc", "uk.sipp", 50_000.0, json!({}));
    buy_in(r.as_ref(), &mut state, &rest, Escalation::Fixed(-0.02), ym(2026, 10), 50_000.0, true).unwrap();
    let purchase = ym(2026, 10);
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&purchase.add_months(1)));
}

#[test]
fn an_annuity_bought_in_the_last_month_of_a_tax_year_triggers_the_mpaa_from_the_next() {
    // §3.6, §3.7 [S54; S55 item 6]: bought in March 2027, the last month of 2026/27, the annuity
    // that can fall is first paid in April 2027 (docs/07 §7.11 step 3), so the MPAA applies from
    // 2027/28 and every later year, not from 2026/27: the user is told it started in 2027/28.
    // £30,000 of inputs in 2026/27 meets only the annual allowance of £60,000 (§15.2); the same in
    // 2027/28 is far over £10,000.
    let r = rules_buying_level_and_falling().unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    buy_in(r.as_ref(), &mut state, &pot, Escalation::Fixed(-0.02), ym(2027, 3), 100_000.0, true).unwrap();
    let trigger = uk(&state).unwrap().mpaa_triggered.get("a").copied().unwrap();
    assert!(trigger >= ym(2027, 4), "{trigger:?} is in 2026/27");
    let fresh = View::new("dc", "uk.sipp", 0.0, json!({}));
    let purchase_year = contribute(r.as_ref(), &mut state, 2026, &fresh, 100_000.0, 30_000.0, 0.0);
    assert!(!codes(&purchase_year.warnings).contains(&"uk.mpaa_exceeded"));
    let alive = vec!["a".to_owned()];
    let earned = income(&[(Character::Earnings, 100_000.0)]);
    let end = r.end_period(&ctx(2026, &alive, &state), &[fresh.view()], &earned);
    assert!(!codes(&end.warnings).contains(&"uk.mpaa_exceeded"), "{:?}", codes(&end.warnings));
    assert!(!codes(&end.warnings).contains(&"uk.mpaa_triggered"), "told in 2026/27: {:?}", codes(&end.warnings));
    let next_year = contribute(r.as_ref(), &mut state, 2027, &fresh, 100_000.0, 30_000.0, 0.0);
    assert!(codes(&next_year.warnings).contains(&"uk.mpaa_exceeded"));
    let next_end = r.end_period(&ctx(2027, &alive, &state), &[fresh.view()], &earned);
    assert!(codes(&next_end.warnings).contains(&"uk.mpaa_triggered"), "{:?}", codes(&next_end.warnings));
}

#[test]
fn in_the_year_an_annuity_triggers_the_mpaa_only_inputs_after_its_first_payment_count() {
    // §3.7, §15.3 [S54; S55 item 6]: bought in September 2026 and first paid in October 2026
    // (docs/07 §7.11 step 3). The trigger falls immediately before that payment, inside October, so
    // of inputs accruing evenly April 2026 to March 2027 the six months from October count (#348).
    // £18,000 counts £18,000 × 6/12 = £9,000, within £10,000; £30,000 counts £30,000 × 6/12 =
    // £15,000, over it by £5,000.
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let fresh = View::new("dc", "uk.sipp", 0.0, json!({}));
    let r = rules_buying_level_and_falling().unwrap();
    let mut bought = r.initial_state();
    buy_in(r.as_ref(), &mut bought, &pot, Escalation::Fixed(-0.02), ym(2026, 9), 100_000.0, true).unwrap();
    let within = contribute(r.as_ref(), &mut bought.clone(), 2026, &fresh, 100_000.0, 18_000.0, 0.0);
    assert!(!codes(&within.warnings).contains(&"uk.mpaa_exceeded"), "{:?}", within.warnings);
    let over = contribute(r.as_ref(), &mut bought, 2026, &fresh, 100_000.0, 30_000.0, 0.0);
    let by = over.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 5_000.0);
}

#[test]
fn inputs_in_the_month_an_annuity_is_first_paid_count_against_the_mpaa() {
    // §3.6, §3.7 [S54; S55 item 6]: an annuity that can fall, bought in September 2026, is first
    // paid in October 2026 (docs/07 §7.11 step 3); the MPAA is triggered immediately before that
    // payment, so inputs later in October are after the trigger (#348). £12,000 paid in October
    // alone, and nothing else after it in 2026/27, counts in full: £12,000 − £10,000 = £2,000 over.
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let fresh = View::new("dc", "uk.sipp", 0.0, json!({}));
    let r = rules_buying_level_and_falling().unwrap();
    let mut state = r.initial_state();
    buy_in(r.as_ref(), &mut state, &pot, Escalation::Fixed(-0.02), ym(2026, 9), 100_000.0, true).unwrap();
    let october = (ym(2026, 10), ym(2026, 10));
    let paid = contribute_in(r.as_ref(), &mut state, 2026, &fresh, 100_000.0, (12_000.0, 0.0), october);
    close(paid.to_pot, 12_000.0);
    let by = paid.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 2_000.0);
}

#[test]
fn inputs_in_the_month_of_the_first_flexible_withdrawal_count_against_the_mpaa() {
    // §3.5, §3.7 [S54; S55 items 1 and 4]: the first UFPLS triggers the MPAA immediately before it
    // is paid. Retiring in October 2026 puts that withdrawal, and so the trigger, in October (seam
    // walk-through decision 4). Inputs later in October are after it (#348): £12,000 paid in
    // October alone counts in full, £2,000 over £10,000.
    let pension = || pension("dc", "uk.sipp", json!({}), "ufpls");
    let r = rules_retiring(retired(), Some(ym(2026, 10)), json!({}), vec![pension()]).unwrap();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let mut state = r.initial_state();
    withdraw(r.as_ref(), &mut state, 2026, &pot, 10_000.0);
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&ym(2026, 10)));
    let october = (ym(2026, 10), ym(2026, 10));
    let paid = contribute_in(r.as_ref(), &mut state, 2026, &pot, 50_000.0, (12_000.0, 0.0), october);
    close(paid.to_pot, 12_000.0);
    let by = paid.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 2_000.0);
}

#[test]
fn a_trigger_in_march_counts_march_s_inputs_in_that_year_and_the_whole_next_year() {
    // §3.6, §3.7 [S54; S55 item 6]: an annuity that can fall, bought in February 2027, is first
    // paid in March 2027, the last month of 2026/27 (docs/07 §7.11 step 3). The trigger falls
    // inside March, so £12,000 paid in March counts in 2026/27: £2,000 over £10,000 (#348).
    // Inputs before March that year don't count: £50,000 accruing April 2026 to February 2027 is
    // within it. From 2027/28 the MPAA applies to the whole year [S54]: £12,000 accruing April
    // 2027 to March 2028 counts in full, £2,000 over.
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let fresh = View::new("dc", "uk.sipp", 0.0, json!({}));
    let r = rules_buying_level_and_falling().unwrap();
    let mut state = r.initial_state();
    buy_in(r.as_ref(), &mut state, &pot, Escalation::Fixed(-0.02), ym(2027, 2), 100_000.0, true).unwrap();
    assert_eq!(uk(&state).unwrap().mpaa_triggered.get("a"), Some(&ym(2027, 3)));
    let before = (ym(2026, 4), ym(2027, 2));
    let earlier = contribute_in(r.as_ref(), &mut state.clone(), 2026, &fresh, 100_000.0, (50_000.0, 0.0), before);
    assert!(!codes(&earlier.warnings).contains(&"uk.mpaa_exceeded"), "{:?}", codes(&earlier.warnings));
    let march = (ym(2027, 3), ym(2027, 3));
    let paid = contribute_in(r.as_ref(), &mut state, 2026, &fresh, 100_000.0, (12_000.0, 0.0), march);
    let by = paid.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 2_000.0);
    let next_year = contribute(r.as_ref(), &mut state, 2027, &fresh, 100_000.0, 12_000.0, 0.0);
    let by = next_year.warnings.iter().find(|w| w.code == "uk.mpaa_exceeded").map(|w| w.data["over_by"].as_f64());
    close(by.flatten().unwrap(), 2_000.0);
}

#[test]
fn the_tax_free_cash_of_a_purchase_never_exceeds_the_allowances_left_or_the_amount() {
    for used in [0.0, 100_000.0, 260_000.0, 268_275.0, 400_000.0] {
        for amount in [0.0, 1_000.0, 50_000.0, 100_000.0] {
            for tax_free_first in [true, false] {
                let facts =
                    json!({ "lump_sum_allowance_used": used, "lump_sum_and_death_benefit_allowance_used": used });
                let r = rules_buying(facts, Escalation::Level, json!({})).unwrap();
                let mut state = r.initial_state();
                let before = lsa_left(r.as_ref(), &state).unwrap();
                let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
                let funding = buy(r.as_ref(), &mut state, &pot, Escalation::Level, amount, tax_free_first).unwrap();
                assert!(funding.tax_free_cash <= before + TOLERANCE, "{used} {amount}");
                assert!(funding.tax_free_cash <= amount / 4.0 + TOLERANCE, "{used} {amount}");
                assert!(funding.premium >= 0.0);
                close(funding.premium + funding.tax_free_cash, amount);
                close(lsa_left(r.as_ref(), &state).unwrap(), before - funding.tax_free_cash);
            }
        }
    }
}

#[test]
fn a_purchase_before_the_minimum_pension_age_is_refused_and_nothing_is_bought() {
    // §3.1: born 1975, aged 52 in 2027, under the NMPA of 55 (57 from April 2028). The pack refuses
    // with `uk.annuity_before_minimum_pension_age`; the core turns that into `annuity_refused` and
    // buys nothing, so no cash is paid either.
    let uk = UkPack::new();
    let mut p: Plan = plan(Some("eng"), vec![person("a", date(1975, 5, 15))]);
    p.accounts = vec![pension("dc", "uk.sipp", json!({}), "drawdown")];
    let event = annuity(Escalation::Level, ym(2027, 4));
    p.annuities = vec![event.clone()];
    let r = uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02)).unwrap();
    let state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
    let alive = vec!["a".to_owned()];
    let refused = r.annuity_purchase(&ctx(2027, &alive, &state), &pot.view(), &event, ym(2027, 4), 100_000.0, true);
    assert_eq!(refused.err().map(|i| i.code), Some("uk.annuity_before_minimum_pension_age".to_owned()));
    close(lsa_left(r.as_ref(), &state).unwrap(), 268_275.0);
    assert!(!uk_state_triggered(&state));
}

fn uk_state_triggered(state: &PackState) -> bool {
    uk(state).is_some_and(|s| s.mpaa_triggered.contains_key("a"))
}

#[test]
fn buying_with_the_whole_pot_leaves_nothing_in_drawdown_for_later_use() {
    // §3.6: 40% of £100,000 in drawdown, all of it bought. Nothing is left, so the share is 0. A
    // later £10,000 withdrawal from a new £50,000 pot takes tax-free cash of min(£10,000, a quarter
    // of the uncrystallised funds, §3.4). With share 0 that is min(10,000, 50,000 / 4) = £10,000.
    // With a stale 40% share the fund is £20,000 and the uncrystallised £30,000, so it would be
    // min(10,000, 30,000 / 4) = £7,500.
    let facts = json!({ "crystallised": 40_000.0 });
    let r = rules_buying(json!({}), Escalation::Level, facts.clone()).unwrap();
    let mut state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, facts);
    buy(r.as_ref(), &mut state, &pot, Escalation::Level, 100_000.0, true).unwrap();
    close(uk(&state).unwrap().drawdown_share.get("dc").copied().unwrap(), 0.0);
    let later = View::new("dc", "uk.sipp", 50_000.0, json!({}));
    let parts = withdraw(r.as_ref(), &mut state, 2027, &later, 10_000.0);
    close(amount(&parts, &Character::PensionTaxFree), 10_000.0);
}

#[test]
fn before_the_minimum_pension_age_only_funds_already_in_drawdown_can_buy() {
    // §3.1, §9 Q7: born January 1972, 56 in 2028-29, under the NMPA of 57. £100,000 with 40% in
    // drawdown: £40,000 may buy, with no tax-free cash; £100,000 would spend £60,000 never
    // crystallised, so it is refused rather than shrunk.
    let facts = json!({ "crystallised": 40_000.0 });
    let uk = UkPack::new();
    let mut p: Plan = plan(Some("eng"), vec![person("a", date(1972, 1, 15))]);
    p.accounts = vec![pension("dc", "uk.sipp", facts.clone(), "drawdown")];
    let r = uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02)).unwrap();
    let state = r.initial_state();
    let pot = View::new("dc", "uk.sipp", 100_000.0, facts);
    let alive = vec!["a".to_owned()];
    let c = ctx(2028, &alive, &state);
    let event = annuity(Escalation::Level, ym(2028, 6));
    let refused = r.annuity_purchase(&c, &pot.view(), &event, ym(2028, 6), 100_000.0, true);
    assert_eq!(refused.err().map(|i| i.code), Some("uk.annuity_before_minimum_pension_age".to_owned()));
    let bought = r.annuity_purchase(&c, &pot.view(), &event, ym(2028, 6), 40_000.0, true).unwrap();
    close(bought.tax_free_cash, 0.0);
    close(bought.premium, 40_000.0);
}
