//! Tests for debts and property (#30): the schedule against the closed-form amortisation,
//! overpayments, property growth, sales and purchases, and net worth across them.

use std::collections::BTreeMap;

use retirecraft_core::debt::{
    DebtObservation, DebtSchedule, Liability, LiabilityKind, RateStep, Repayment, cleared_dates, debt_schedule,
    debt_schedules,
};
use retirecraft_core::grid::grid;
use retirecraft_core::model::event::{Overpayment, PlannedLoan, PlannedProperty};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::model::stream::GrowthRule;
use retirecraft_core::pack_data::PackData;
use retirecraft_core::property::{
    Property, PropertyUse, ValueObservation, property_value_at, property_values, purchase, sale_outcome,
    sale_overpayments, secured_on,
};
use retirecraft_core::time::{FiscalYear, YearMonth};

const JANUARY: FiscalYear = FiscalYear { start_month: 1 };

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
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

fn balance_after_payment(s: &DebtSchedule, month: YearMonth) -> f64 {
    s.months.iter().find(|m| m.month == month).map_or(f64::NAN, |m| m.balance)
}

#[test]
fn term_schedule_matches_closed_form_and_clears_at_its_end() {
    let ends = ym(2054, 12);
    let l = loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.06)]);
    let s = debt_schedule(&l, &[]).expect("schedule");
    let r: f64 = 0.06 / 12.0;
    let n: i32 = 300;
    let p = 200_000.0 * r / (1.0 - (1.0 + r).powi(-n));
    // Tolerance: a thousandth of a currency unit over 300 compounded months.
    for (k, m) in s.months.iter().enumerate() {
        let expected = closed_form(200_000.0, r, p, k as i32 + 1);
        assert!(near(m.balance, expected.max(0.0), 1e-3), "month {k}: {} vs {expected}", m.balance);
    }
    assert_eq!(s.cleared, Some(ends));
    assert_eq!(s.months.len(), n as usize);
    // A level payment: it does not move between months.
    assert!(near(s.months[0].payment, s.months[100].payment, 1e-9));
    // An amortising loan's balance falls every month.
    assert!(s.months.windows(2).all(|w| w[1].balance < w[0].balance));
}

#[test]
fn payment_repayment_gives_the_cleared_date() {
    let l = loan(Repayment::Payment { monthly: 1_500.0 }, &[(ym(2030, 1), 0.06)]);
    let s = debt_schedule(&l, &[]).expect("schedule");
    let r: f64 = 0.06 / 12.0;
    let n = -(1.0 - 200_000.0 * r / 1_500.0).ln() / (1.0 + r).ln();
    let cleared = s.cleared.expect("cleared");
    // The clearing payment is the first at or past the real-valued term.
    assert_eq!(s.start.months_until(cleared) + 1, n.ceil() as i64);
    // A bigger payment clears sooner.
    let faster =
        debt_schedule(&loan(Repayment::Payment { monthly: 2_000.0 }, &[(ym(2030, 1), 0.06)]), &[]).expect("schedule");
    assert!(faster.cleared.expect("cleared") < cleared);
}

#[test]
fn a_payment_below_the_interest_never_clears() {
    let l = loan(Repayment::Payment { monthly: 100.0 }, &[(ym(2030, 1), 0.06)]);
    let s = debt_schedule(&l, &[]).expect("schedule");
    assert_eq!(s.cleared, None);
    assert!(s.months.last().expect("months").balance > 200_000.0);
    assert!(cleared_dates(&BTreeMap::from([(l.id.clone(), s)])).is_empty());
}

#[test]
fn a_rate_step_changes_the_payment_but_not_the_end() {
    let ends = ym(2054, 12);
    let flat = debt_schedule(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.04)]), &[]).expect("schedule");
    let stepped = debt_schedule(&loan(Repayment::Term { ends }, &[(ym(2030, 1), 0.04), (ym(2035, 1), 0.08)]), &[])
        .expect("schedule");
    assert_eq!(stepped.cleared, Some(ends));
    let before = stepped.months[0].payment;
    let after = stepped.months[6 * 12].payment;
    assert!(after > before);
    assert!(near(flat.months[0].payment, before, 1e-9));
}

#[test]
fn zero_interest_term_splits_the_balance_evenly() {
    let l = loan(Repayment::Term { ends: ym(2031, 12) }, &[(ym(2030, 1), 0.0)]);
    let s = debt_schedule(&l, &[]).expect("schedule");
    assert_eq!(s.months.len(), 24);
    assert!(near(s.months[0].payment, 200_000.0 / 24.0, 1e-9));
    assert_eq!(s.cleared, Some(ym(2031, 12)));
}

#[test]
fn overpayment_brings_the_cleared_date_forward() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.06)]);
    let base = debt_schedule(&l, &[]).expect("schedule");
    let over = debt_schedule(&l, &[(ym(2035, 6), Overpayment::Fixed(50_000.0))]).expect("schedule");
    assert!(over.cleared.expect("cleared") < base.cleared.expect("cleared"));
    // From the month it is paid, the debt is lower than it would have been.
    assert!(near(over.overpaid_in(ym(2035, 6)), 50_000.0, 1e-9));
    assert!(over.balance_at(ym(2035, 7)) < base.balance_at(ym(2035, 7)) - 49_000.0);
    // An overpayment cannot exceed what is owed.
    let huge = debt_schedule(&l, &[(ym(2035, 6), Overpayment::Fixed(1e12))]).expect("schedule");
    assert_eq!(huge.cleared, Some(ym(2035, 6)));
}

#[test]
fn clear_in_full_clears_in_that_month() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.06)]);
    let s = debt_schedule(&l, &[(ym(2033, 3), Overpayment::ClearInFull)]).expect("schedule");
    assert_eq!(s.cleared, Some(ym(2033, 3)));
    let last = s.months.last().expect("months");
    assert_eq!(last.balance, 0.0);
    assert!(last.overpayment > 0.0);
    assert_eq!(s.balance_at(ym(2040, 1)), 0.0);
}

#[test]
fn interest_only_falls_due_as_a_balloon() {
    let ends = ym(2040, 6);
    let l = loan(Repayment::InterestOnly { ends }, &[(ym(2030, 1), 0.06)]);
    let s = debt_schedule(&l, &[]).expect("schedule");
    assert!(near(s.months[0].payment, 1_000.0, 1e-9));
    assert!(s.months.iter().take(s.months.len() - 1).all(|m| near(m.balance, 200_000.0, 1e-9) && m.balloon == 0.0));
    let last = s.months.last().expect("months");
    assert_eq!(last.month, ends);
    assert!(near(last.balloon, 200_000.0, 1e-9));
    assert_eq!(s.cleared, Some(ends));
}

#[test]
fn period_sums_reconcile_with_the_balance() {
    let l = loan(Repayment::Term { ends: ym(2054, 12) }, &[(ym(2030, 1), 0.05)]);
    let s = debt_schedule(&l, &[(ym(2036, 9), Overpayment::Fixed(20_000.0))]).expect("schedule");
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
fn a_debt_without_a_balance_or_ending_before_it_is_refused() {
    let mut l = loan(Repayment::Term { ends: ym(2054, 12) }, &[]);
    l.observations.clear();
    assert_eq!(debt_schedule(&l, &[]).expect_err("no balance").code, "debt_no_balance");
    let early = loan(Repayment::Term { ends: ym(2029, 1) }, &[]);
    let (schedules, issues) = debt_schedules(&[early, l], &BTreeMap::new());
    assert!(schedules.is_empty());
    assert_eq!(issues.len(), 2);
}

#[test]
fn cleared_dates_feed_the_timeline() {
    let l = loan(Repayment::Term { ends: ym(2045, 3) }, &[(ym(2030, 1), 0.05)]);
    let (schedules, issues) = debt_schedules(std::slice::from_ref(&l), &BTreeMap::new());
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
fn a_sale_clears_the_secured_debt_and_the_rest_is_the_proceeds() {
    let start = ym(2030, 1);
    let sale_month = ym(2036, 4);
    let property = home(GrowthRule::Fixed(0.03));
    let liabilities = [loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)])];
    let secured = secured_on(&property.id, &liabilities);
    assert_eq!(secured.len(), 1);

    let base = debt_schedule(&liabilities[0], &[]).expect("schedule");
    let overpayments = sale_overpayments(1.0, &secured, |_| base.balance_at(sale_month));
    let by_debt: BTreeMap<_, _> = overpayments.into_iter().map(|(id, what)| (id, vec![(sale_month, what)])).collect();
    let (schedules, issues) = debt_schedules(&liabilities, &by_debt);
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
fn a_part_sale_repays_its_share_of_the_debt() {
    let start = ym(2030, 1);
    let property = home(GrowthRule::None);
    let mortgage = loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)]);
    let month = ym(2032, 1);
    let owed = debt_schedule(&mortgage, &[]).expect("schedule").balance_at(month);
    let overpayments = sale_overpayments(0.4, &[&mortgage], |_| owed);
    assert_eq!(overpayments, vec![("loan".to_string(), Overpayment::Fixed(owed * 0.4))]);
    let out = sale_outcome(&property, 0.4, 0.0, month, start, &prices(), vec![("loan".to_string(), owed * 0.4)]);
    assert!(near(out.net_proceeds, 400_000.0 * 0.4 - owed * 0.4, 1e-9));
    assert!(near(out.sale.share, 0.4, 1e-12));
}

#[test]
fn net_worth_is_accounts_plus_property_minus_debts_through_a_sale() {
    let start = ym(2030, 1);
    let sale_month = ym(2036, 1);
    let property = home(GrowthRule::Fixed(0.03));
    let mortgage = loan(Repayment::Term { ends: ym(2054, 12) }, &[(start, 0.05)]);
    let base = debt_schedule(&mortgage, &[]).expect("schedule");
    let sold = debt_schedule(&mortgage, &[(sale_month, Overpayment::ClearInFull)]).expect("schedule");
    let repaid = sold.overpaid_in(sale_month);
    let costs = 5_000.0;
    let out = sale_outcome(&property, 1.0, costs, sale_month, start, &prices(), vec![("loan".to_string(), repaid)]);

    let periods = grid(start, ym(2045, 12), JANUARY);
    let values = property_values(&property, &periods, start, &prices());
    let mut cash = 50_000.0;
    let mut sold_yet = false;
    for p in &periods {
        let sale_here = p.contains(sale_month);
        let (value, debt) = if sold_yet || sale_here {
            (0.0, sold.period(p).closing_balance)
        } else {
            (values[p.index], base.period(p).closing_balance)
        };
        if sale_here {
            cash += out.net_proceeds;
            sold_yet = true;
        }
        let net_worth = cash + value - debt;
        if sold_yet {
            // No property and no debt remain: net worth is the cash alone.
            assert_eq!(debt, 0.0);
            assert!(near(net_worth, cash, 1e-9));
        } else {
            assert!(near(net_worth, 50_000.0 + values[p.index] - base.period(p).closing_balance, 1e-9));
        }
    }
    // At the sale month, the equity given up is the cash received plus the costs.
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
    let cash_only = purchase(&planned, 250_000.0, 6_000.0, month, None);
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
    let bought = purchase(&planned, 250_000.0, 6_000.0, month, Some(&planned_loan));
    assert!(bought.cash_out < cash_only.cash_out);
    let new_loan = bought.loan.expect("loan");
    assert_eq!(new_loan.secured_on.as_deref(), Some("flat"));
    let s = debt_schedule(&new_loan, &[]).expect("schedule");
    assert_eq!(s.cleared, Some(ym(2060, 4)));
    assert!(near(s.opening, 100_000.0, 1e-9));
}
