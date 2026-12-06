//! The UK Verifier's part 2 (#78; docs/07 §16.2, R21), through the core's run: docs/07 Appendix
//! E's UK cases 1–8, then an annuity purchase, the ISA limits, the Lifetime ISA charge and capital
//! gains tax.
//!
//! Every expected value was worked out by the Verifier from a cited source or by arithmetic on the
//! cited figures, never from what the pack prints. Where the core's solver decides an amount (how
//! much to withdraw to meet spending), the test either solves the same equation by hand or reads
//! the amount the run withdrew and works out the tax on it independently. Sources were read on
//! 2026-12-04; the arithmetic is also in the Verifier's script in `docs/verifier/uk-2026.md`.
//!
//! Each run here uses prices that do not change (`PriceLevel::Constant(0.0)`) and no investment
//! return, so the 2026/27 figures hold in every year: the frozen personal allowance and basic rate
//! limit (uk.md §2.12) stay frozen to 2030/31 and, with CPI never higher, are not indexed after it
//! (ITA 2007 s.57(2), s.21(1)). Figures (uk.md §2.5–§2.8, §3.3, §3.7, each cited there): personal
//! allowance £12,570; basic rate limit £37,700 at 20%, then 40%; the Scottish limits £3,967,
//! £16,956, £31,092 and £62,430 at 19%, 20%, 21% and 42%; the savings allowance £1,000; the
//! dividend allowance £500 and the dividend ordinary rate 10.75%; the lump sum allowance £268,275;
//! the MPAA £10,000.

use retirecraft_core::model::account::{AccountPolicy, Contribution, ContributionRule, Role};
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::drawdown::{
    DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackEntry, StackSource,
};
use retirecraft_core::model::plan::{Plan, PlanAccount};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{Character, Date, Issue, PackData, YearMonth};
use retirecraft_juris_uk::UkPack;
use serde_json::{Value, json};

use crate::fixture::{account, date, entitlement, figures, person, plan};

/// Solver tolerance: the run's settle meets spending to within a penny or so.
const PENNY: f64 = 0.02;

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < PENNY, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// A plan in `region` with prices that never change.
fn flat_plan(region: &str, people: Vec<retirecraft_core::model::plan::PlanPerson>) -> Plan {
    let mut p = plan(Some(region), people);
    p.assumptions.inflation = Some(0.0);
    p
}

/// The plan run through the core with prices that never change and no investment return.
fn project_flat(p: &Plan) -> Result<Projection, Vec<Issue>> {
    let uk = UkPack::new();
    let prepared = prepare_run(p, &uk, &figures(&uk), &PriceLevel::Constant(0.0))?;
    Ok(simulate(&prepared, &FixedReturns::new(StrategyRates::default()), 0))
}

fn year(run: &Projection, tax_year: i32) -> Option<&PeriodSnapshot> {
    run.periods.iter().find(|p| p.tax_year == tax_year)
}

fn drawn(period: &PeriodSnapshot, id: &str) -> f64 {
    period.withdrawals.get(id).copied().unwrap_or(0.0)
}

fn stream(
    id: &str,
    owner: Option<&str>,
    direction: StreamDirection,
    amount: f64,
    character: Character,
) -> CashFlowStream {
    CashFlowStream {
        id: id.to_owned(),
        name: id.to_owned(),
        owner: owner.map(str::to_owned),
        direction,
        annual_amount: amount,
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character,
        class: SpendingClass::Essential,
    }
}

/// The household's spending of `amount` a year, in money that never changes.
fn spending(amount: f64) -> CashFlowStream {
    stream("spend", None, StreamDirection::Expense, amount, Character::Earnings)
}

fn pension(id: &str, owner: &str, facts: Value, method: &str, balance: f64) -> PlanAccount {
    let mut a = account(id, owner, "uk.sipp", Role::PreTaxPension, facts, json!({ "access_method": method }));
    for o in &mut a.account.observations {
        o.balance = balance;
    }
    a
}

/// A phased policy that draws down `ids` in that order from the plan's start.
fn in_order(ids: &[&str]) -> DrawdownPolicy {
    DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "order".to_owned(),
        name: "order".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::Stack,
        stack: ids.iter().map(|id| StackEntry { source: StackSource::Account((*id).to_owned()), floor: 0.0 }).collect(),
    }])
}

fn codes(run: &Projection) -> Vec<&'static str> {
    run.warnings.iter().map(|w| w.code).collect()
}

#[test]
fn case_1_two_pots_at_the_allowance_cap_share_what_is_left_of_it() {
    // Appendix E case 1; uk.md §3.3, §3.5. ITEPA 2003 s.637Q(3)–(5) [uk.md S45]: the lump sum
    // allowance belongs to the individual and each lump sum uses what earlier ones left. PTM063300
    // [S50]: a UFPLS is 25% tax-free, capped by the available allowance, and the rest is pension
    // income. Born 15 May 1960, no other income; £260,000 of the £268,275 already used, so £8,275 is
    // left. Two pots, both taken as UFPLS, drawn in proportion in the same year: the cap is per
    // person, so the two together get £8,275 tax-free, not £8,275 each (the C1 seam change).
    // Spending £40,000. If W is withdrawn in all and W/4 > £8,275, the tax is
    // 20% × (W − £8,275 − £12,570) while that stays under the £37,700 basic rate limit, and settle
    // meets spending: W − 0.2 × (W − £20,845) = £40,000, so 0.8W = £40,000 − £4,169 and
    // W = £44,788.75; tax £4,788.75 (W/4 = £11,197 > £8,275, and taxable £23,943.75 < £37,700).
    // The next year nothing is left, so all of W is taxable: 0.8W = £40,000 − £2,514, W =
    // £46,857.50, tax £6,857.50.
    let mut a = person("a", date(1960, 5, 15));
    a.person.pack = PackData(
        json!({ "lump_sum_allowance_used": 260_000.0, "lump_sum_and_death_benefit_allowance_used": 260_000.0 }),
    );
    let mut p = flat_plan("eng", vec![a]);
    p.accounts.push(pension("first", "a", json!({}), "ufpls", 100_000.0));
    p.accounts.push(pension("second", "a", json!({}), "ufpls", 100_000.0));
    p.streams.push(spending(40_000.0));
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    assert!(drawn(first, "first") > 0.0 && drawn(first, "second") > 0.0, "{:?}", first.withdrawals);
    near(drawn(first, "first") + drawn(first, "second"), 44_788.75);
    near(first.taxes, 4_788.75);
    let second = year(&run, 2027).unwrap();
    near(drawn(second, "first") + drawn(second, "second"), 46_857.50);
    near(second.taxes, 6_857.50);
}

#[test]
fn case_2_flexible_access_then_a_contribution_over_the_mpaa_the_next_year() {
    // Appendix E case 2; uk.md §3.7, §15.3. PTM056510 [S54]: from the year of the
    // first flexible access, money purchase inputs above £10,000 are over the MPAA; PTM056520 item
    // 4 [S55]: the first UFPLS is a flexible access. A UFPLS in 2026/27 (spending £40,000 above
    // earnings of £30,000 is met from the pot), then £15,000 gross paid in during 2027/28, which
    // the £30,000 of earnings relieves in full (s.190): £15,000 − £10,000 = £5,000 over.
    let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15))]);
    let mut dc = pension("dc", "a", json!({}), "ufpls", 100_000.0);
    dc.policy = AccountPolicy {
        contributions: vec![Contribution {
            id: "c".to_owned(),
            name: "c".to_owned(),
            rule: ContributionRule::FlatAmount { amount: 15_000.0, growth: GrowthRule::None },
            start: StreamBoundary::Date(ym(2027, 4)),
            end: StreamBoundary::Date(ym(2028, 4)),
        }],
        ..dc.policy
    };
    p.accounts.push(dc);
    p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 30_000.0, Character::Earnings));
    p.streams.push(spending(40_000.0));
    let run = project_flat(&p).unwrap();
    assert!(drawn(year(&run, 2026).unwrap(), "dc") > 0.0);
    let over: Vec<_> = run.warnings.iter().filter(|w| w.code == "uk.mpaa_exceeded").collect();
    assert_eq!(over.len(), 1, "{:?}", codes(&run));
    let warning = over.first().unwrap();
    assert_eq!(warning.period, year(&run, 2027).map(|p| p.period));
    near(warning.data["over_by"].as_f64().unwrap(), 5_000.0);
}

#[test]
fn case_3_a_scottish_taxpayer_s_savings_and_dividends_through_a_run() {
    // Appendix E case 3, with the inputs of `verifier::a_scottish_taxpayer_s_savings_and_dividends_
    // use_the_uk_bands_appendix_e_case_3` (part 1), now as streams through the run: £45,000 of
    // earnings, £2,000 of interest and £3,000 of dividends, a Scottish taxpayer. ITA 2007 s.11A,
    // s.12B(8), s.16 [uk.md §2.9]: earnings at Scottish rates, £6,882.05; savings £1,000 at 0% and
    // £1,000 at 20%, £200; dividends £500 at 0% and £2,500 × 10.75%, £268.75. £7,350.80.
    // Margins per person: the next pound of pension income is at the top of non-savings income,
    // taxable £32,431, in the Scottish higher band (£31,092 to £62,430): 42%. It moves savings and
    // dividends up a pound, but taxable income £37,431 is still within £37,700, so nothing else
    // changes rate.
    let mut p = flat_plan("sct", vec![person("a", date(1960, 5, 15))]);
    p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 45_000.0, Character::Earnings));
    p.streams.push(stream("interest", Some("a"), StreamDirection::Income, 2_000.0, Character::Interest));
    p.streams.push(stream("dividends", Some("a"), StreamDirection::Income, 3_000.0, Character::Dividends));
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    near(first.taxes, 7_350.80);
    near(first.margins.get("a").map(|m| m.marginal_rate).unwrap(), 0.42);
}

#[test]
fn case_4_relief_at_source_for_a_higher_rate_taxpayer_through_a_run() {
    // Appendix E case 4; FA 2004 s.192(1)–(4) [uk.md S59], PTM044220 [S57]. £60,000 of earnings and
    // £8,000 gross paid into a relief-at-source SIPP: the pot gets £8,000, the member pays 80%, and
    // the basic and higher rate limits rise by £8,000. Taxable £60,000 − £12,570 = £47,430; basic
    // rate on £45,700, £9,140; higher rate on £1,730, £692. £9,832, against £11,432 with no
    // contribution: £1,600 less, 20% of £8,000.
    let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15))]);
    let mut dc = pension("dc", "a", json!({}), "drawdown", 0.0);
    dc.policy.contributions.push(Contribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        rule: ContributionRule::FlatAmount { amount: 8_000.0, growth: GrowthRule::None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::Date(ym(2027, 4)),
    });
    p.accounts.push(dc);
    p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 60_000.0, Character::Earnings));
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    near(first.contributions_by_account.get("dc").copied().unwrap(), 8_000.0);
    near(first.taxes, 9_832.0);
}

#[test]
fn case_5_a_defined_benefit_pension_with_commutation_and_a_bridging_amount() {
    // Appendix E case 5; uk.md §12.4, §12.5. Born 10 April 1966: normal pension age 65 in April
    // 2031, State Pension age 67 on 10 April 2033 (uk.md §11.2).
    // £30,000 a year before commutation at a factor of 15, the most commuted, and a bridging pension
    // of £8,000 a year to State Pension age.
    // - Bridging (PTM062340 [S88]): the step-down at 67 is within 60 to the later of 65 and State
    //   Pension age, and £8,000 is within 2 × £241.30 × 52 = £25,095.20.
    // - The lump sum is the PCLS maximum with the bridging pension in C, as it is paid from the
    //   day of entitlement (finding D6, #242): 20f(g + b)/(20 + 3f) = 20 × 15 × £38,000 / 65 =
    //   £175,384.62 (FA 2004 Sch 29 para 2C(2) [S49]; PTM062340 [S88]), well within the £268,275
    //   lump sum allowance, so tax-free; the main pension left is £30,000 − £175,384.62/15 =
    //   £18,307.69. In 2031/32 the scheme pays £18,307.69 + £175,384.62 = £193,692.31.
    // - 2031/32: taxable £18,307.69 + £8,000 = £26,307.69; tax 20% × (£26,307.69 − £12,570) =
    //   £2,747.54. The lump sum is not taxed.
    // - 2032/33 and 2033/34 pay the main pension, £18,307.69. In 2033/34 the bridging pension has
    //   stopped at the State Pension age milestone: tax 20% × (£18,307.69 − £12,570) = £1,147.54.
    // Updated with the D6 fix (#242); the Citation Checker recomputed these figures.
    let lump = 20.0 * 15.0 * 38_000.0 / 65.0;
    let main = 30_000.0 - lump / 15.0;
    let mut p = flat_plan("eng", vec![person("a", date(1966, 4, 10))]);
    p.entitlements.push(entitlement(
        "db",
        "a",
        "uk.defined_benefit",
        json!({
            "annual_pension": 30_000.0,
            "normal_pension_age": 65,
            "revaluation": "none",
            "indexation": "none",
            "commutation_factor": 15.0,
            "bridging_pension": 8_000.0,
        }),
        json!({ "lump_sum": "maximum" }),
    ));
    let run = project_flat(&p).unwrap();
    let paid =
        |tax_year: i32, id: &str| year(&run, tax_year).and_then(|q| q.income_by_stream.get(id)).copied().unwrap_or(0.0);
    near(paid(2030, "db") + paid(2030, "db.bridging"), 0.0);
    near(paid(2031, "db"), main + lump);
    near(paid(2031, "db.bridging"), 8_000.0);
    near(year(&run, 2031).unwrap().taxes, 0.2 * (main + 8_000.0 - 12_570.0));
    near(paid(2032, "db"), main);
    near(paid(2033, "db.bridging"), 0.0);
    near(paid(2033, "db"), main);
    near(year(&run, 2033).unwrap().taxes, 0.2 * (main - 12_570.0));
}

/// A couple: "a", born on `born`, who dies at `dies_at`, with a SIPP wholly in drawdown and an ISA;
/// "b", born 1 March 1962, with nothing of their own. They spend £30,000 a year.
fn couple(born: Date, dies_at: u8) -> Plan {
    let mut a = person("a", born);
    a.policy.life_expectancy_age = dies_at;
    let mut p = flat_plan("eng", vec![a, person("b", date(1962, 3, 1))]);
    p.accounts.push(pension("dc", "a", json!({ "crystallised": 500_000.0 }), "drawdown", 500_000.0));
    p.accounts.push(account("isa", "a", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({})));
    p.streams.push(spending(30_000.0));
    p
}

#[test]
fn case_6_death_before_75_leaves_the_survivor_a_tax_free_pension_and_the_isa() {
    // Appendix E case 6; uk.md §6.2–§6.4. gov.uk "Tax on a private pension you inherit" [S61] and
    // PTM072430 [S65]: a beneficiary's drawdown from a member who died under 75 is tax-free;
    // from one who died at 75 or over it is the beneficiary's pension income. ISA Regulations as
    // described on gov.uk [S66; S67]: the ISA stays tax-free and the surviving partner may put its
    // value into their own ISA on top of their own limit.
    // "a" dies at 70 in May 2030 (2030/31). In 2031/32 only "b" is alive, with no income of their
    // own; whatever "b" draws from the inherited pension and the ISA is tax-free, so no tax.
    let run = project_flat(&couple(date(1960, 5, 15), 70)).unwrap();
    let after = year(&run, 2031).unwrap();
    assert!(drawn(after, "dc") > 0.0, "{:?}", after.withdrawals);
    assert!(after.balances.contains_key("isa"), "{:?}", after.balances);
    near(after.taxes, 0.0);
    // Before the death, "a"'s own drawdown income is taxed: in 2026/27, 20% of what is drawn from
    // the pension above £12,570.
    let before = year(&run, 2026).unwrap();
    near(before.taxes, 0.2 * (drawn(before, "dc") - 12_570.0).max(0.0));

    // "a" born 15 May 1952 dies at 76 in May 2028 (2028/29). In 2029/30 the inherited pension is
    // "b"'s pension income: 20% of what "b" draws from it above "b"'s own £12,570.
    let run = project_flat(&couple(date(1952, 5, 15), 76)).unwrap();
    let after = year(&run, 2029).unwrap();
    assert!(drawn(after, "dc") > 12_570.0, "{:?}", after.withdrawals);
    near(after.taxes, 0.2 * (drawn(after, "dc") - 12_570.0));
}

#[test]
fn case_7_a_couple_fills_one_allowance_from_a_pension_while_the_other_earns() {
    // Appendix E case 7; uk.md §4, §19. "a", 66, draws pension income up to their own personal
    // allowance, £12,570, and pays no tax on it (ITA 2007 s.35); "b" earns £30,000 and pays
    // 20% × (£30,000 − £12,570) = £3,486 on their own. The rest of the £40,000 spending comes from
    // "a"'s cash. Each person's allowance is their own (ITA 2007 s.35; uk.md §2.1).
    let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15)), person("b", date(1964, 6, 1))]);
    p.accounts.push(pension("dc", "a", json!({ "crystallised": 100_000.0 }), "drawdown", 100_000.0));
    p.accounts.push(account("cash", "a", "uk.cash", Role::Cash, json!({}), json!({})));
    p.streams.push(stream("pay", Some("b"), StreamDirection::Income, 30_000.0, Character::Earnings));
    p.streams.push(spending(40_000.0));
    p.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "fill".to_owned(),
        name: "fill".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::FillTarget { target: "uk.personal_allowance".to_owned(), person: Some("a".to_owned()) },
        stack: Vec::new(),
    }]);
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    near(drawn(first, "dc"), 12_570.0);
    near(first.taxes, 3_486.0);
}

#[test]
fn case_8_the_2028_minimum_pension_age_closes_new_access_but_designated_funds_keep_paying() {
    // Appendix E case 8; uk.md §3.1, §9 Q7. FA 2004 s.279(1) as amended by FA 2022 s.10(2)
    // [S36]: the normal minimum pension age is 55 before 6 April 2028 and 57 on and after it, for
    // everyone without a protected pension age. FA 2004 s.165(1) pension rule 1: "No payment of
    // pension may be made before the day on which the member reaches normal minimum pension age".
    // The draft Taxation of Pension Schemes (Transitional Provisions) (Amendment) Order 2026
    // (HMRC consultation, 6 August 2026, not yet made) art 43A: for a member aged 55 or 56 on
    // 5 April 2028, funds designated for drawdown on or before that date keep paying; nothing
    // protects a UFPLS.
    // The expected years come from uk.md §3.1's model, not the statute alone: access is decided
    // for the whole period, `Open` only for a period that starts on or after the day the owner
    // reaches the age in force for it (§1, whole-period access). s.165(1) tests each payment, so
    // by statute access would open on the birthdays themselves, within a tax year.
    // Born 1 March 1972: 55 on 1 March 2027, inside 2026/27, so under §3.1 open from 2027/28, the
    // first period that starts after it; 56 on 6 April 2028, so closed for new access in 2028/29;
    // 57 on 1 March 2029, inside 2028/29, so under §3.1 open again from 2029/30 (by statute, a
    // UFPLS could be paid from 1 March 2029). The UFPLS pot pays in 2027/28 and 2029/30 and
    // nothing in 2028/29. The pot entered with £40,000 already in drawdown pays in 2028/29, all of
    // it taxable pension income: 20% above £12,570.
    let mut p = flat_plan("eng", vec![person("a", date(1972, 3, 1))]);
    p.accounts.push(pension("uf", "a", json!({}), "ufpls", 100_000.0));
    p.accounts.push(pension("dd", "a", json!({ "crystallised": 40_000.0 }), "drawdown", 100_000.0));
    p.accounts.push(account("cash", "a", "uk.cash", Role::Cash, json!({}), json!({})));
    let mut spend = spending(20_000.0);
    spend.start = StreamBoundary::Date(ym(2027, 4));
    p.streams.push(spend);
    p.drawdown = in_order(&["uf", "dd", "cash"]);
    let run = project_flat(&p).unwrap();
    let at = |y: i32| year(&run, y).unwrap();
    assert!(drawn(at(2027), "uf") > 0.0, "{:?}", at(2027).withdrawals);
    near(drawn(at(2028), "uf"), 0.0);
    assert!(drawn(at(2028), "dd") > 0.0, "{:?}", at(2028).withdrawals);
    near(at(2028).taxes, 0.2 * (drawn(at(2028), "dd") - 12_570.0).max(0.0));
    assert!(drawn(at(2029), "uf") > 0.0, "{:?}", at(2029).withdrawals);
    assert!(codes(&run).contains(&"uk.nmpa_transition_unsettled"), "{:?}", codes(&run));
}

// Items 1–3 of part 2: annuities, ISAs and the Lifetime ISA, and capital gains tax, through a run.

#[test]
fn an_annuity_bought_with_tax_free_cash_first_pays_on_three_quarters_of_the_pot() {
    // #128; uk.md §3.6. PTM062400 [S53] and FA 2004 Sch 29 para 2B [S49]: buying a lifetime
    // annuity from uncrystallised funds allows a PCLS of a third of the annuity purchase price,
    // within the lump sum allowance. From a £100,000 pot, T = (£100,000 − T)/3 gives T = £25,000
    // tax-free and a premium of £75,000. At the plan's rate of 6% a year that buys £4,500 a year,
    // taxed as pension income (PTM062400). With £20,000 of earnings: in 2028/29, the first whole
    // year, tax 20% × (£20,000 + £4,500 − £12,570) = £2,386. In 2027/28, the year of purchase, the
    // £25,000 is not taxed: 20% of the earnings and whatever annuity income was paid, above £12,570.
    // A level annuity cannot decrease, so it is not a flexible access (PTM056530 item 5 [S56]).
    use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
    let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(pension("dc", "a", json!({}), "drawdown", 100_000.0));
    p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 20_000.0, Character::Earnings));
    p.annuities.push(AnnuityEvent {
        from: "dc".to_owned(),
        when: StreamBoundary::Date(ym(2027, 4)),
        amount: AnnuityAmount::Share(1.0),
        tax_free_first: true,
        rate: 0.06,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    });
    let run = project_flat(&p).unwrap();
    let annuity = |y: i32| year(&run, y).and_then(|q| q.income_by_stream.get("annuity.dc.0")).copied().unwrap_or(0.0);
    near(annuity(2028), 4_500.0);
    near(year(&run, 2028).unwrap().taxes, 2_386.0);
    near(year(&run, 2027).unwrap().taxes, 0.2 * (20_000.0 + annuity(2027) - 12_570.0));
    assert!(!codes(&run).contains(&"uk.mpaa_exceeded"), "{:?}", codes(&run));
}

#[test]
fn a_lifetime_isa_withdrawal_before_60_follows_hmrc_s_example() {
    // HMRC, "Making Lifetime ISA withdrawal charges and charge-free withdrawals" (updated 28
    // October 2026) [uk.md S93]: the charge is 25% of the amount withdrawn, so to receive £4,000,
    // £5,333.33 is withdrawn and £1,333.33 charged. A holder aged 46, whose only money is a
    // Lifetime ISA, spends £4,000: the run withdraws £5,333.33 and pays £1,333.33 in charges, and
    // no income tax (the withdrawal is not income, uk.md §13.1).
    let mut p = flat_plan("eng", vec![person("a", date(1980, 5, 15))]);
    let mut lisa = account("lisa", "a", "uk.lifetime_isa", Role::TaxFreeWrapper, json!({}), json!({}));
    for o in &mut lisa.account.observations {
        o.balance = 10_000.0;
    }
    p.accounts.push(lisa);
    p.streams.push(spending(4_000.0));
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    near(drawn(first, "lisa"), 4_000.0 / 0.75);
    near(first.access_penalties, 4_000.0 / 0.75 - 4_000.0);
    near(first.taxes, 0.0);
}

#[test]
fn two_isas_share_one_twenty_thousand_pound_limit_in_a_run() {
    // gov.uk, "Individual Savings Accounts" [uk.md S66]: £20,000 a year in all of a person's ISAs.
    // £15,000 planned into each of two ISAs from £60,000 of earnings: £20,000 goes in, and the run
    // says the rest was not.
    let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15))]);
    for id in ["isa1", "isa2"] {
        let mut isa = account(id, "a", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({}));
        isa.policy.contributions.push(Contribution {
            id: "c".to_owned(),
            name: "c".to_owned(),
            rule: ContributionRule::FlatAmount { amount: 15_000.0, growth: GrowthRule::None },
            start: StreamBoundary::PlanStart,
            end: StreamBoundary::Date(ym(2027, 4)),
        });
        p.accounts.push(isa);
    }
    p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 60_000.0, Character::Earnings));
    let run = project_flat(&p).unwrap();
    let first = year(&run, 2026).unwrap();
    let paid: f64 = ["isa1", "isa2"].iter().filter_map(|id| first.contributions_by_account.get(*id)).sum();
    near(paid, 20_000.0);
    assert!(codes(&run).contains(&"uk.isa_subscription_limit_exceeded"), "{:?}", codes(&run));
}

#[test]
fn gov_uk_s_capital_gains_examples_through_a_run() {
    // gov.uk, "Capital Gains Tax: rates" [uk.md S103], 2026 to 2027: taxable income £20,000. Gains
    // of £12,600: £9,600 after the £3,000 allowance, all at 18%, £1,728. Gains of £52,600: £49,600,
    // £17,700 at 18% and £31,900 at 24%, £10,842. Here the income is £32,570 of earnings (£20,000
    // taxable, £4,000 of income tax) and the gains come from a general investment account with a
    // cost of nil, so every pound withdrawn is gain (uk.md §14.2). Spending is set so that the
    // withdrawal the example needs is exactly what meets it: £32,570 − £4,000 + £12,600 − £1,728 =
    // £39,442, and £28,570 + £52,600 − £10,842 = £70,328.
    for (spend, gains, cgt) in [(39_442.0, 12_600.0, 1_728.0), (70_328.0, 52_600.0, 10_842.0)] {
        let mut p = flat_plan("eng", vec![person("a", date(1960, 5, 15))]);
        let mut gia = account(
            "gia",
            "a",
            "uk.gia",
            Role::Taxable,
            json!({}),
            json!({ "dividend_yield": 0.0, "interest_yield": 0.0 }),
        );
        for o in &mut gia.account.observations {
            o.cost_basis = Some(0.0);
        }
        p.accounts.push(gia);
        p.streams.push(stream("pay", Some("a"), StreamDirection::Income, 32_570.0, Character::Earnings));
        p.streams.push(spending(spend));
        let run = project_flat(&p).unwrap();
        let first = year(&run, 2026).unwrap();
        near(drawn(first, "gia"), gains);
        near(first.taxes, 4_000.0 + cgt);
    }
}
