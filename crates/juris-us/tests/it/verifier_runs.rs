//! The US Verifier's part 2 through the core's run (#84; docs/07 §16.2, R21): docs/07 Appendix E's
//! US cases 9–12.
//!
//! Every expected value was worked out by the Verifier from a cited source or by arithmetic on the
//! cited figures, never from what the pack prints. Each run uses prices that do not change
//! (`PriceLevel::Constant(0.0)`) and no investment return, so the 2026 figures hold in every year
//! and a balance moves only by what is paid in or out. The households spend $20,000 a year (the
//! test household's living costs) and are in Texas unless the case says otherwise, so only the
//! federal tax applies (us.md §17.3).
//!
//! 2026 figures (Rev. Proc. 2025-32 §4.01 Table 3 and §4.14, single): 10% to $12,400, 12% to
//! $50,400 (base $1,240), 22% above (base $5,800); standard deduction $16,100, plus $2,050 at 65.
//! 26 U.S.C. §151(d)(5)(C): $6,000 at 65, less 6% of MAGI over $75,000. 26 CFR 1.401(a)(9)-9(c)
//! Table 2: divisor 23.7 at 76 and 22.9 at 77.

use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::drawdown::{
    DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackEntry, StackSource,
};
use retirecraft_core::model::household::{Household, compose};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::policy::{ConversionPolicy, ConversionRule, RegionMove};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{Character, PackData, YearMonth};
use retirecraft_juris_us::UsPack;
use retirecraft_juris_us::kinds::{ROTH_IRA, SAVINGS, TRAD_IRA};
use retirecraft_juris_us::rules::{RMD_PRIOR_BALANCE_ESTIMATED, STUB_YEAR_PRORATED};
use serde_json::{Value, json};

use crate::support::{Who, account, figures, household, person, single};

/// The run settles spending and tax to within a cent or so.
const CENT: f64 = 0.02;

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < CENT, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// The household's one scenario as a plan with prices that never change.
fn flat(h: &Household) -> Plan {
    let mut p = compose(h, &h.scenarios[0]).unwrap();
    p.assumptions.inflation = Some(0.0);
    p
}

fn project(p: &Plan) -> Projection {
    let pack = UsPack::new();
    let prepared = prepare_run(p, &pack, &figures(), &PriceLevel::Constant(0.0)).unwrap();
    simulate(&prepared, &FixedReturns::new(StrategyRates::default()), 0)
}

fn year(run: &Projection, tax_year: i32) -> &PeriodSnapshot {
    run.periods.iter().find(|p| p.tax_year == tax_year).unwrap()
}

fn drawn(period: &PeriodSnapshot, id: &str) -> f64 {
    period.withdrawals.get(id).copied().unwrap_or(0.0)
}

fn warned(run: &Projection, code: &str) -> bool {
    run.warnings.iter().any(|w| w.code == code)
}

/// A defined benefit pension of `amount` a year for `owner`, for the whole plan.
fn pension(owner: &str, amount: f64) -> CashFlowStream {
    CashFlowStream {
        id: "pension".to_owned(),
        name: "pension".to_owned(),
        owner: Some(owner.to_owned()),
        direction: StreamDirection::Income,
        annual_amount: amount,
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::DefinedBenefit,
        class: SpendingClass::Essential,
    }
}

/// A drawdown that takes everything from `ids`, in that order, from the start.
fn in_order(ids: &[&str]) -> DrawdownPolicy {
    DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "order".to_owned(),
        name: "order".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::Stack,
        stack: ids.iter().map(|id| StackEntry { source: StackSource::Account((*id).to_owned()), floor: 0.0 }).collect(),
    }])
}

fn cash(id: &str, owner: &str, balance: f64) -> Value {
    account(id, owner, SAVINGS, "Cash", balance, json!({}))
}

/// The value of the pack state line `label` for `account` after the period.
fn state_line(period: &PeriodSnapshot, label: &str, account: &str) -> Option<f64> {
    period.pack_state.iter().find(|l| l.label_key == label && l.account.as_deref() == Some(account)).map(|l| l.value)
}

#[test]
fn case_9_a_conversion_to_the_top_of_12_percent_with_its_tax_from_a_chosen_account() {
    // Appendix E case 9; us.md §5.4. Single, born 1960 (66 in 2026), retired, no income but the
    // conversion; spending comes from one cash account and the conversion's tax from another, so
    // the IRA pays nothing but the conversion (no RMD before 75 for someone born in 1960).
    // The conversion C fills taxable income to the top of the 12% band, $50,400. With MAGI = C at
    // or below $75,000, the senior deduction is the whole $6,000, so C − $16,100 − $2,050 − $6,000
    // = $50,400 and C = $74,550 (≤ $75,000, so consistent). Tax: $5,800 (the base at $50,400), all
    // of it the conversion's. Cash withdrawals are not income. With nothing changing year to year,
    // 2027 is the same, and the Roth's converted basis is $74,550 after 2026 and $149,100 after
    // 2027: the solver's trial conversions leave nothing behind in the pack state.
    let accounts = vec![
        account("ira", "a", TRAD_IRA, "PreTaxPension", 1_000_000.0, json!({})),
        account("roth", "a", ROTH_IRA, "TaxFreeWrapper", 0.0, json!({})),
        cash("spend", "a", 200_000.0),
        cash("taxpot", "a", 100_000.0),
    ];
    let who = Who { retires: (2025, 1), ..person("a", (1960, 5, 10)) };
    let mut p = flat(&household(&[who], Some("tx"), accounts, single()));
    p.drawdown = in_order(&["spend"]);
    p.conversions.push(ConversionPolicy {
        from: "ira".to_owned(),
        to: "roth".to_owned(),
        rule: ConversionRule::FillTarget { target: "us.top_of_12".to_owned(), person: None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::Date(ym(2027, 12)),
        pay_tax_from: Some("taxpot".to_owned()),
    });
    let run = project(&p);
    let label = "Roth contributions and conversions left to withdraw";
    for (tax_year, basis) in [(2026, 74_550.0), (2027, 149_100.0)] {
        let s = year(&run, tax_year);
        near(s.converted, 74_550.0);
        near(s.conversion_tax, 5_800.0);
        near(s.taxes, 5_800.0);
        near(drawn(s, "taxpot"), 5_800.0);
        near(drawn(s, "spend"), 20_000.0);
        near(drawn(s, "ira"), 0.0);
        let left = state_line(s, label, "roth");
        assert!(left.is_some_and(|v| (v - basis).abs() < CENT), "{tax_year}: {left:?}");
    }
    near(year(&run, 2027).balances.get("ira").copied().unwrap_or(0.0), 1_000_000.0 - 2.0 * 74_550.0);
}

#[test]
fn case_10_the_first_period_s_rmd_comes_from_the_prior_year_end_balance_entered() {
    // Appendix E case 10; us.md §5.3; Pub. 590-B (2025) ch. 1: the RMD for a year is the balance at
    // the end of the year before over the divisor. Single, born 1950, 76 in 2026. The IRA holds
    // $300,000 on 1 January 2026 (the observation), and the user enters the 2025 year-end balance
    // as $237,000: the 2026 RMD is $237,000 / 23.7 = $10,000. Spending comes from cash, so the IRA
    // pays its RMD and no more, and with no return it closes 2026 at $290,000; the 2027 RMD at 77
    // is $290,000 / 22.9 = $12,663.76.
    // Without the entered balance the pack falls back to the observation and says so: $300,000 /
    // 23.7 = $12,658.23 (docs/07 Appendix E case 10; the warning us.md §5.3 names).
    // eelozano took no RMD in the first period; taking one is a recorded difference (lead,
    // 2026-12-02).
    let who = || Who { retires: (2015, 1), ..person("a", (1950, 3, 3)) };
    let with = |facts: Value| {
        let accounts =
            vec![account("ira", "a", TRAD_IRA, "PreTaxPension", 300_000.0, facts), cash("cash", "a", 500_000.0)];
        let mut p = flat(&household(&[who()], Some("tx"), accounts, single()));
        p.drawdown = in_order(&["cash"]);
        project(&p)
    };
    let entered = with(json!({ "prior_year_end_balance": 237_000.0 }));
    near(year(&entered, 2026).required_withdrawals, 10_000.0);
    near(drawn(year(&entered, 2026), "ira"), 10_000.0);
    near(year(&entered, 2026).balances.get("ira").copied().unwrap_or(0.0), 290_000.0);
    near(year(&entered, 2027).required_withdrawals, 290_000.0 / 22.9);
    assert!(!warned(&entered, RMD_PRIOR_BALANCE_ESTIMATED));
    let estimated = with(json!({}));
    near(year(&estimated, 2026).required_withdrawals, 300_000.0 / 23.7);
    assert!(warned(&estimated, RMD_PRIOR_BALANCE_ESTIMATED));
}

/// A single person born 4 April 1962 (64 in 2026, 65 in 2027) with a $60,000 pension, living in
/// California, moving to Texas at `moves`.
fn californian(moves: Option<YearMonth>) -> Projection {
    let who = Who { retires: (2025, 1), ..person("a", (1962, 4, 4)) };
    let mut p = flat(&household(&[who], Some("ca"), vec![cash("cash", "a", 50_000.0)], single()));
    p.streams.push(pension("a", 60_000.0));
    p.drawdown = in_order(&["cash"]);
    if let Some(month) = moves {
        p.moves.push(RegionMove { from: StreamBoundary::Date(month), region: "tx".to_owned() });
    }
    project(&p)
}

#[test]
fn case_11_after_a_move_to_texas_the_whole_period_is_taxed_in_texas() {
    // Appendix E case 11; us.md §17.2 (the region at the end of a period applies to all of it).
    // A $60,000 pension at 64 in 2026: federal taxable income $60,000 − $16,100 = $43,900, tax
    // $1,240 + 12% × $31,500 = $5,020. California (FTB 2026 schedules and indexing): taxable
    // $60,000 − $5,900 = $54,100; $1,056.74 + 6% × $11,239 = $1,731.08, less the $158 credit:
    // $1,573.08. In 2027, at 65: federal taxable $60,000 − $18,150 − $6,000 = $35,850, tax $1,240 +
    // 12% × $23,450 = $4,054.
    // Staying: 2026 is $6,593.08. Moving in July 2026: 2026 is all Texas, $5,020. Moving in January
    // 2027: 2026 is $6,593.08 and 2027 is $4,054, with no state tax.
    near(year(&californian(None), 2026).taxes, 5_020.0 + 1_573.08);
    near(year(&californian(Some(ym(2026, 7))), 2026).taxes, 5_020.0);
    let later = californian(Some(ym(2027, 1)));
    near(year(&later, 2026).taxes, 5_020.0 + 1_573.08);
    near(year(&later, 2027).taxes, 4_054.0);
}

/// A single person born 10 May 1960 (66 in 2026) with a $60,000 pension, whose plan starts in July
/// 2026, with `facts` as their person facts.
fn stub(facts: Value) -> Projection {
    let who = Who { retires: (2025, 1), ..person("a", (1960, 5, 10)) };
    let mut h = household(&[who], Some("tx"), vec![cash("cash", "a", 50_000.0)], single());
    h.as_of = ym(2026, 7);
    for a in &mut h.accounts {
        for o in &mut a.observations {
            o.as_of = ym(2026, 7);
        }
    }
    h.people[0].pack = PackData(facts);
    let mut p = flat(&h);
    p.streams.push(pension("a", 60_000.0));
    p.drawdown = in_order(&["cash"]);
    project(&p)
}

#[test]
fn case_12_a_stub_first_period_is_prorated_without_year_to_date_facts_and_whole_with_them() {
    // Appendix E case 12; docs/07 §7.7; us.md §3.8. The plan starts in July 2026: a six-month stub,
    // fraction 0.5, with $30,000 of the pension in it.
    // Without year-to-date facts the pack scales the bands, the standard deduction and the senior
    // deduction's amount and threshold by 0.5: deduction $9,075, senior $3,000 (MAGI $30,000 under
    // $37,500), taxable $17,925; bands 10% to $6,200 and 12% to $25,200: $620 + 12% × $11,725 =
    // $2,027, with the warning `us.stub_year_prorated`.
    // With them (pensions so far $40,000, federal tax paid $1,000), the whole year's figures apply
    // to the year's $70,000: taxable $70,000 − $18,150 − $6,000 = $45,850; $1,240 + 12% × $33,450
    // = $5,254; less the $1,000 paid, $4,254 is due in the stub. No warning.
    let prorated = stub(json!({}));
    near(year(&prorated, 2026).taxes, 2_027.0);
    assert!(warned(&prorated, STUB_YEAR_PRORATED));
    let whole = stub(json!({ "year_to_date": { "pensions_and_withdrawals": 40_000.0, "federal_tax_paid": 1_000.0 } }));
    near(year(&whole, 2026).taxes, 4_254.0);
    assert!(!warned(&whole, STUB_YEAR_PRORATED));
    // 2027 is a full year at 67 either way: $60,000 of pension, taxable $60,000 − $18,150 − $6,000
    // = $35,850, tax $1,240 + 12% × $23,450 = $4,054.
    near(year(&prorated, 2027).taxes, 4_054.0);
    near(year(&whole, 2027).taxes, 4_054.0);
}
