//! Tests for debts and property (#30): the schedule against the closed-form amortisation,
//! overpayments, property growth, sales and purchases, and net worth across them.

use std::collections::BTreeMap;

use retirecraft_core::debt::{
    DebtObservation, DebtPayoff, DebtSchedule, Liability, LiabilityKind, RateStep, Repayment, cleared_dates,
    debt_schedule, debt_schedules,
};
use retirecraft_core::grid::grid;
use retirecraft_core::model::event::{Overpayment, PlannedLoan, PlannedProperty};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::model::stream::GrowthRule;
use retirecraft_core::pack_data::PackData;
use retirecraft_core::property::{
    Property, PropertyUse, ValueObservation, property_value_at, property_values, purchase, sale_outcome, sale_payoffs,
    secured_on,
};
use retirecraft_core::time::{FiscalYear, YearMonth};

const JANUARY: FiscalYear = FiscalYear { start_month: 1 };

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// Far enough that no test schedule is cut short.
fn far() -> YearMonth {
    ym(2200, 1)
}

fn loan(repayment: Repayment, rates: &[(YearMonth, f64)]) -> Liability {
    Liability {
        id: "loan".to_string(),
        name: "Loan".to_string(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("me".to_string(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2030, 1), balance: 200_000.0 }],
        rate: rates.iter().map(|&(from, annual_rate)| RateStep { from, annual_rate }).collect(),
        repayment,
        secured_on: Some("home".to_string()),
    }
}

#[cfg(test)]
fn sched(l: &Liability, payoffs: &[(YearMonth, DebtPayoff)]) -> DebtSchedule {
    debt_schedule(l, payoffs, far()).expect("schedule")
}

fn home(growth: GrowthRule) -> Property {
    Property {
        id: "home".to_string(),
        name: "Home".to_string(),
        usage: PropertyUse::MainHome,
        owners: vec![("me".to_string(), 1.0)],
        observations: vec![ValueObservation { as_of: ym(2030, 1), value: 400_000.0 }],
        cost_basis: None,
        growth,
        pack: PackData::default(),
    }
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn prices() -> PriceCurve {
    PriceCurve::new(&PriceLevel::Constant(0.02), JANUARY)
}

/// The balance after `k` level payments of `p` at monthly rate `r`: the textbook formula.
fn closed_form(balance: f64, r: f64, p: f64, k: i32) -> f64 {
    let g = (1.0 + r).powi(k);
    balance * g - p * (g - 1.0) / r
}

/// The level payment that clears `balance` in `n` payments at monthly rate `r`.
fn level_payment(balance: f64, r: f64, n: i32) -> f64 {
    balance * r / (1.0 - (1.0 + r).powi(-n))
}

fn balance_after_payment(s: &DebtSchedule, month: YearMonth) -> f64 {
    s.months.iter().find(|m| m.month == month).map_or(f64::NAN, |m| m.balance + m.overpayment + m.balloon)
}

#[test]
fn term_schedule_matches_closed_form_and_clears_at_its_end() {
    let ends = ym(2054, 12);
    let s = sched(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.06)]), &[]);
    let r: f64 = 0.06 / 12.0;
    let n: i32 = 300;
    let p = level_payment(200_000.0, r, n);
    // Tolerance: a thousandth of a currency unit over 300 compounded months.
    for (k, m) in s.months.iter().enumerate() {
        let expected = closed_form(200_000.0, r, p, k as i32 + 1);
        assert!(near(m.balance, expected.max(0.0), 1e-3), "month {k}: {} vs {expected}", m.balance);
    }
    assert_eq!(s.cleared, Some(ends));
    assert_eq!(s.months.len(), n as usize);
    assert!(near(s.months[0].payment, s.months[100].payment, 1e-9));
    // An amortising loan's balance falls every month.
    assert!(s.months.windows(2).all(|w| w[1].balance < w[0].balance));
}

#[test]
fn a_rate_step_matches_closed_form_across_the_step() {
    let ends = ym(2054, 12);
    let s = sched(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.04), (ym(2035, 1), 0.08)]), &[]);
    let (r1, r2): (f64, f64) = (0.04 / 12.0, 0.08 / 12.0);
    let p1 = level_payment(200_000.0, r1, 300);
    // Month index 60 is 2035-01: the balance before it is 60 payments at the first rate, and the
    // new payment clears that balance over the 240 months that remain.
    let at_step = closed_form(200_000.0, r1, p1, 60);
    let p2 = level_payment(at_step, r2, 240);
    assert!(near(s.months[59].balance, at_step, 1e-6));
    assert!(near(s.months[0].payment, p1, 1e-9));
    assert!(near(s.months[60].payment, p2, 1e-6));
    assert!(near(s.months[60 + 99].balance, closed_form(at_step, r2, p2, 100), 1e-3));
    assert_eq!(s.cleared, Some(ends));
}

#[test]
fn payment_repayment_gives_the_cleared_date() {
    let l = loan(Repayment::Payment { monthly: 1_500.0 }, &[(ym(2030, 1), 0.06)]);
    let s = sched(&l, &[]);
    let r: f64 = 0.06 / 12.0;
    let n = -(1.0 - 200_000.0 * r / 1_500.0).ln() / (1.0 + r).ln();
    let cleared = s.cleared.expect("cleared");
    // The clearing payment is the first at or past the real-valued term.
    assert_eq!(s.start.months_until(cleared) + 1, n.ceil() as i64);
    assert!(s.warning.is_none());
    // A bigger payment clears sooner.
    let faster = sched(&loan(Repayment::Payment { monthly: 2_000.0 }, &[(ym(2030, 1), 0.06)]), &[]);
    assert!(faster.cleared.expect("cleared") < cleared);
}

#[test]
fn a_debt_that_never_clears_is_reported_and_stops_at_the_horizon() {
    let horizon = ym(2050, 1);
    for monthly in [100.0, 0.0] {
        let l = loan(Repayment::Payment { monthly }, &[(ym(2030, 1), 0.06)]);
        let (schedules, issues) = debt_schedules(std::slice::from_ref(&l), &BTreeMap::new(), horizon);
        assert_eq!(issues.len(), 1, "payment {monthly}");
        assert_eq!(issues[0].code, "debt.never_clears");
        assert!(issues[0].path.contains("loan"));
        let s = &schedules["loan"];
        assert_eq!(s.cleared, None);
        // It stops where the plan's grid ends, not 1,800 months on.
        assert_eq!(s.months.len() as i64, s.start.months_until(horizon));
        assert!(cleared_dates(&schedules).is_empty());
    }
    // A zero-rate zero-payment debt is also reported.
    let free = loan(Repayment::Payment { monthly: 0.0 }, &[(ym(2030, 1), 0.0)]);
    assert!(debt_schedule(&free, &[], horizon).expect("schedule").warning.is_some());
    // A debt that merely outlasts the plan is not.
    let long = loan(Repayment::Term { ends: ym(2080, 1) }, &[(ym(2030, 1), 0.05)]);
    let s = debt_schedule(&long, &[], horizon).expect("schedule");
    assert_eq!((s.cleared, s.warning), (None, None));
}

#[test]
fn a_rate_step_changes_the_payment_but_not_the_end() {
    let ends = ym(2054, 12);
    let flat = sched(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.04)]), &[]);
    let stepped = sched(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.04), (ym(2035, 1), 0.08)]), &[]);
    assert_eq!(stepped.cleared, Some(ends));
    assert!(stepped.months[6 * 12].payment > stepped.months[0].payment);
    assert!(near(flat.months[0].payment, stepped.months[0].payment, 1e-9));
}

#[test]
fn a_rate_cut_lowers_the_payment_even_after_a_tiny_overpayment() {
    let ends = ym(2054, 12);
    let l = loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.08), (ym(2040, 1), 0.02)]);
    let clean = sched(&l, &[]);
    let nudged = sched(&l, &[(ym(2035, 1), DebtPayoff::Fixed(10.0))]);
    let after = 10 * 12;
    assert!(nudged.months[after].payment < nudged.months[after - 1].payment);
    // The ten units barely move the new payment, and the debt still ends with its term.
    assert!(near(nudged.months[after].payment, clean.months[after].payment, 1.0));
    assert_eq!(nudged.cleared, Some(ends));
}

#[test]
fn zero_interest_term_splits_the_balance_evenly() {
    let s = sched(&loan(Repayment::Term { ends: ym(2031, 12) }, &[(ym(2030, 1), 0.0)]), &[]);
    assert_eq!(s.months.len(), 24);
    assert!(near(s.months[0].payment, 200_000.0 / 24.0, 1e-9));
    assert_eq!(s.cleared, Some(ym(2031, 12)));
}

#[test]
fn overpayment_brings_the_cleared_date_forward() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.06)]);
    let base = sched(&l, &[]);
    let over = sched(&l, &[(ym(2035, 6), Overpayment::Fixed(50_000.0).into())]);
    assert!(over.cleared.expect("cleared") < base.cleared.expect("cleared"));
    assert!(near(over.overpaid_in(ym(2035, 6)), 50_000.0, 1e-9));
    assert!(over.balance_at(ym(2035, 7)) < base.balance_at(ym(2035, 7)) - 49_000.0);
    // An overpayment cannot exceed what is owed.
    let huge = sched(&l, &[(ym(2035, 6), DebtPayoff::Fixed(1e12))]);
    assert_eq!(huge.cleared, Some(ym(2035, 6)));
}

#[test]
fn clear_in_full_clears_in_that_month() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.06)]);
    let s = sched(&l, &[(ym(2033, 3), Overpayment::ClearInFull.into())]);
    assert_eq!(s.cleared, Some(ym(2033, 3)));
    let last = s.months.last().expect("months");
    assert_eq!(last.balance, 0.0);
    assert!(last.overpayment > 0.0);
    assert_eq!(s.balance_at(ym(2040, 1)), 0.0);
}

#[test]
fn interest_only_falls_due_as_a_balloon() {
    let ends = ym(2040, 6);
    let s = sched(&loan(Repayment::InterestOnly { ends }, &[(ym(2030, 1), 0.06)]), &[]);
    assert!(near(s.months[0].payment, 1_000.0, 1e-9));
    assert!(s.months.iter().take(s.months.len() - 1).all(|m| near(m.balance, 200_000.0, 1e-9) && m.balloon == 0.0));
    let last = s.months.last().expect("months");
    assert_eq!(last.month, ends);
    assert!(near(last.balloon, 200_000.0, 1e-9));
    assert_eq!(s.cleared, Some(ends));
    assert!(s.warning.is_none());
}

#[test]
fn a_sale_in_the_balloon_month_repays_the_balloon_from_the_sale() {
    let ends = ym(2040, 6);
    let l = loan(Repayment::InterestOnly { ends }, &[(ym(2030, 1), 0.06)]);
    let s = sched(&l, &[(ends, DebtPayoff::ClearInFull)]);
    assert!(near(s.overpaid_in(ends), 200_000.0, 1e-9));
    assert_eq!(s.months.last().expect("months").balloon, 0.0);
    // A part sale repays its share and leaves the rest of the balance to fall due.
    let half = sched(&l, &[(ends, DebtPayoff::ShareOfBalance(0.5))]);
    let last = half.months.last().expect("months");
    assert!(near(last.overpayment, 100_000.0, 1e-9) && near(last.balloon, 100_000.0, 1e-9));
}

#[test]
fn period_sums_reconcile_with_the_balance() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.05)]);
    let s = sched(&l, &[(ym(2036, 9), DebtPayoff::Fixed(20_000.0))]);
    let periods = grid(ym(2030, 1), ym(2056, 12), JANUARY);
    let mut open = 200_000.0;
    for p in &periods {
        let d = s.period(p);
        let expected = open + d.interest - d.payment - d.overpayment - d.balloon;
        assert!(near(d.closing_balance, expected.max(0.0), 1e-6), "period {}", p.index);
        open = d.closing_balance;
    }
    assert_eq!(open, 0.0);
    assert_eq!(periods.iter().filter(|p| s.period(p).cleared).count(), 1);
}

#[test]
fn unusable_debts_are_refused_with_an_issue() {
    let mut none = loan(Repayment::Term { ends: ym(2054, 12) }, &[]);
    none.observations.clear();
    assert_eq!(debt_schedule(&none, &[], far()).expect_err("no balance").code, "debt_no_balance");
    let early = loan(Repayment::Term { ends: ym(2029, 1) }, &[]);
    assert_eq!(debt_schedule(&early, &[], far()).expect_err("early").code, "debt_ends_before_balance");
    let (schedules, issues) = debt_schedules(&[early, none], &BTreeMap::new(), far());
    assert!(schedules.is_empty());
    assert_eq!(issues.len(), 2);
}

/// Hostile numbers never reach a schedule as inf or NaN: each is refused, or the schedule stays
/// finite. A rate below 0 or above 100% a year is refused, not silently clamped.
#[test]
fn hostile_rates_payments_and_balances_are_refused_or_stay_finite() {
    let term = Repayment::Term { ends: ym(2054, 12) };
    for rate in [f64::NAN, f64::INFINITY, -0.01, 1.01, 1e308] {
        let l = loan(term.clone(), &[(ym(2030, 1), rate)]);
        assert_eq!(debt_schedule(&l, &[], far()).expect_err("rate").code, "debt_rate_invalid", "rate {rate}");
        let l = loan(Repayment::Payment { monthly: 500.0 }, &[(ym(2030, 1), rate)]);
        assert_eq!(debt_schedule(&l, &[], far()).expect_err("rate").code, "debt_rate_invalid", "rate {rate}");
    }
    for monthly in [f64::NAN, f64::INFINITY, -5.0] {
        let l = loan(Repayment::Payment { monthly }, &[(ym(2030, 1), 0.05)]);
        assert_eq!(debt_schedule(&l, &[], far()).expect_err("payment").code, "debt_payment_invalid");
    }
    for balance in [f64::NAN, f64::INFINITY, -1.0] {
        let mut l = loan(term.clone(), &[(ym(2030, 1), 0.05)]);
        l.observations[0].balance = balance;
        assert_eq!(debt_schedule(&l, &[], far()).expect_err("balance").code, "debt_balance_invalid");
    }
    // A balance near the top of the range overflows: refused, not NaN.
    let mut huge = loan(Repayment::Payment { monthly: 1.0 }, &[(ym(2030, 1), 1.0)]);
    huge.observations[0].balance = 1e308;
    match debt_schedule(&huge, &[], far()) {
        Ok(s) => assert!(s.months.iter().all(|m| m.balance.is_finite() && m.interest.is_finite())),
        Err(i) => assert_eq!(i.code, "debt_not_finite"),
    }
    // Hostile payoffs are harmless.
    let l = loan(term, &[(ym(2030, 1), 0.05)]);
    let s =
        sched(&l, &[(ym(2031, 1), DebtPayoff::Fixed(f64::NAN)), (ym(2032, 1), DebtPayoff::ShareOfBalance(f64::NAN))]);
    assert!(s.months.iter().all(|m| m.balance.is_finite()));
}

#[test]
fn cleared_dates_feed_the_timeline() {
    let l = loan(Repayment::Term { ends: ym(2045, 3) }, &[(ym(2030, 1), 0.05)]);
    let (schedules, issues) = debt_schedules(std::slice::from_ref(&l), &BTreeMap::new(), far());
    assert!(issues.is_empty());
    assert_eq!(cleared_dates(&schedules).get(&l.id), Some(&ym(2045, 3)));
}

#[test]
fn property_grows_by_its_own_rule() {
    let start = ym(2030, 1);
    let later = ym(2040, 1);
    let flat = home(GrowthRule::None);
    let fixed = home(GrowthRule::Fixed(0.03));
    let inflation = home(GrowthRule::Inflation { floor: None, cap: None });
    assert_eq!(property_value_at(&flat, later, start, &prices()), 400_000.0);
    assert!(near(property_value_at(&fixed, later, start, &prices()), 400_000.0 * 1.03_f64.powi(10), 1e-6));
    assert!(near(property_value_at(&inflation, later, start, &prices()), 400_000.0 * 1.02_f64.powi(10), 1e-6));
    // Before its observation it is worth what was observed.
    assert_eq!(property_value_at(&fixed, ym(2025, 1), start, &prices()), 400_000.0);
    let periods = grid(start, ym(2045, 12), JANUARY);
    let values = property_values(&fixed, &periods, start, &prices());
    assert!(values.windows(2).all(|w| w[1] > w[0]));
}

#[test]
fn a_property_observed_before_the_plan_start_grows_from_its_observation() {
    let observed = home(GrowthRule::Fixed(0.05));
    let plan_start = ym(2033, 1);
    // Three years of growth have happened by the plan start, as a debt would have amortised.
    let at_start = property_value_at(&observed, plan_start, plan_start, &prices());
    assert!(near(at_start, 400_000.0 * 1.05_f64.powi(3), 1e-6));
    assert!(at_start > property_value_at(&observed, ym(2030, 1), plan_start, &prices()));
}

#[test]
fn a_sale_clears_the_secured_debt_and_the_rest_is_the_proceeds() {
    let start = ym(2030, 1);
    let sale_month = ym(2036, 4);
    let property = home(GrowthRule::Fixed(0.03));
    let liabilities = [loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)])];
    let secured = secured_on(&property.id, &liabilities);
    assert_eq!(secured.len(), 1);

    let base = sched(&liabilities[0], &[]);
    let by_debt: BTreeMap<_, _> =
        sale_payoffs(1.0, &secured).into_iter().map(|(id, what)| (id, vec![(sale_month, what)])).collect();
    let (schedules, issues) = debt_schedules(&liabilities, &by_debt, far());
    assert!(issues.is_empty());
    let s = &schedules["loan"];
    assert_eq!(s.cleared, Some(sale_month));

    let repaid = s.overpaid_in(sale_month);
    let out = sale_outcome(&property, 1.0, 8_000.0, sale_month, start, &prices(), vec![("loan".to_string(), repaid)]);
    let value = property_value_at(&property, sale_month, start, &prices());
    assert!(near(out.sale.proceeds, value, 1e-9));
    assert!(near(out.net_proceeds, value - 8_000.0 - repaid, 1e-9));
    // What the sale repaid is what was still owed after that month's regular payment.
    assert!(near(repaid, balance_after_payment(&base, sale_month), 1e-6));
}

#[test]
fn a_part_sale_repays_its_share_of_what_is_left_after_earlier_overpayments() {
    let start = ym(2030, 1);
    let property = home(GrowthRule::None);
    let mortgage = loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)]);
    let early = (ym(2032, 1), DebtPayoff::Fixed(80_000.0));
    let sale_month = ym(2034, 1);
    let secured = [&mortgage];

    let before = sched(&mortgage, &[early]);
    let owed = balance_after_payment(&before, sale_month);
    let mut payoffs = vec![early];
    payoffs.extend(sale_payoffs(0.5, &secured).into_iter().map(|(_, what)| (sale_month, what)));
    let with_sale = sched(&mortgage, &payoffs);
    let repaid = with_sale.overpaid_in(sale_month);
    // Half of what stands after that month's payment, not half of some earlier balance.
    assert!(near(repaid, owed * 0.5, 1e-6), "{repaid} vs {}", owed * 0.5);
    let remaining = with_sale.months.iter().find(|m| m.month == sale_month).expect("month").balance;
    assert!(near(remaining, owed * 0.5, 1e-6));

    let out = sale_outcome(&property, 0.5, 0.0, sale_month, start, &prices(), vec![("loan".to_string(), repaid)]);
    assert!(near(out.net_proceeds, 400_000.0 * 0.5 - owed * 0.5, 1e-6));
    assert!(near(out.sale.share, 0.5, 1e-12));
}

#[test]
fn two_half_sales_do_not_clear_more_than_the_debt() {
    let mortgage = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.05)]);
    let (first, second) = (ym(2034, 1), ym(2036, 1));
    let s = sched(&mortgage, &[(first, DebtPayoff::ShareOfBalance(0.5)), (second, DebtPayoff::ShareOfBalance(0.5))]);
    let base = sched(&mortgage, &[]);
    assert!(s.cleared.is_none_or(|c| c > second), "the debt must outlive the second half-sale");
    let owed_then = balance_after_payment(&s, second);
    assert!(near(s.overpaid_in(second), owed_then * 0.5, 1e-6));
    assert!(s.overpaid_in(first) + s.overpaid_in(second) < base.balance_at(first));
}

#[test]
fn net_worth_changes_across_a_sale_only_by_the_costs_and_a_months_growth() {
    let start = ym(2030, 1);
    // The last month of a period, so the period closes one month after the sale.
    let sale_month = ym(2036, 12);
    let property = home(GrowthRule::Fixed(0.03));
    let mortgage = loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)]);
    let base = sched(&mortgage, &[]);
    let sold = sched(&mortgage, &[(sale_month, DebtPayoff::ClearInFull)]);
    let costs = 5_000.0;
    let repaid = sold.overpaid_in(sale_month);
    let out = sale_outcome(&property, 1.0, costs, sale_month, start, &prices(), vec![("loan".to_string(), repaid)]);

    let periods = grid(start, ym(2045, 12), JANUARY);
    let values = property_values(&property, &periods, start, &prices());
    let cash = 50_000.0;
    for p in &periods {
        let kept = cash + values[p.index] - base.period(p).closing_balance;
        let after_sale = if p.index < 6 { kept } else { cash + out.net_proceeds - sold.period(p).closing_balance };
        if p.contains(sale_month) {
            // Selling moves equity into cash and loses the costs, and the property's growth in the
            // month after the sale.
            let month_growth = values[p.index] - property_value_at(&property, sale_month, start, &prices());
            assert!(near(kept - after_sale, costs + month_growth, 1e-6), "sale period");
            assert!(kept - after_sale > costs);
        } else if p.index < 6 {
            assert_eq!(kept, after_sale, "before the sale nothing differs");
        } else {
            // Later the sold plan holds only cash, so it cannot exceed what the kept one has
            // gained in value and paid off.
            assert_eq!(sold.period(p).closing_balance, 0.0);
        }
    }
    // The equity given up at the sale is the cash received plus the costs.
    let equity = property_value_at(&property, sale_month, start, &prices()) - balance_after_payment(&base, sale_month);
    assert!(near(out.net_proceeds + costs, equity, 1e-6));
}

#[test]
fn a_purchase_debits_price_and_costs_and_may_start_a_loan() {
    let planned = PlannedProperty {
        id: "flat".to_string(),
        name: "Flat".to_string(),
        usage: PropertyUse::MainHome,
        owners: vec![("me".to_string(), 0.5), ("you".to_string(), 0.5)],
        growth: GrowthRule::None,
        pack: PackData::default(),
    };
    let month = ym(2040, 5);
    let cash_only = purchase(&planned, 250_000.0, 6_000.0, month, None).expect("purchase");
    assert!(near(cash_only.cash_out, 256_000.0, 1e-9));
    assert!(cash_only.loan.is_none());
    assert_eq!(property_value_at(&cash_only.property, month, ym(2030, 1), &prices()), 250_000.0);

    let planned_loan = PlannedLoan {
        id: "new-loan".to_string(),
        name: "New loan".to_string(),
        amount: 100_000.0,
        annual_rate: 0.05,
        repayment: Repayment::Term { ends: ym(2060, 4) },
    };
    let bought = purchase(&planned, 250_000.0, 6_000.0, month, Some(&planned_loan)).expect("purchase");
    assert!(bought.cash_out < cash_only.cash_out);
    let new_loan = bought.loan.expect("loan");
    assert_eq!(new_loan.secured_on.as_deref(), Some("flat"));
    let s = sched(&new_loan, &[]);
    assert_eq!(s.cleared, Some(ym(2060, 4)));
    assert!(near(s.opening, 100_000.0, 1e-9));

    // A loan up to price plus costs is allowed; more would pay cash out (equity release).
    let all = PlannedLoan { amount: 256_000.0, ..planned_loan.clone() };
    assert!(near(purchase(&planned, 250_000.0, 6_000.0, month, Some(&all)).expect("purchase").cash_out, 0.0, 1e-9));
    let too_much = PlannedLoan { amount: 256_001.0, ..planned_loan.clone() };
    let refused = purchase(&planned, 250_000.0, 6_000.0, month, Some(&too_much)).expect_err("refused");
    assert_eq!(refused.code, "purchase_loan_exceeds_cost");
    let negative = purchase(&planned, f64::NAN, 0.0, month, None).expect_err("refused");
    assert_eq!(negative.code, "purchase_amount_invalid");
}
