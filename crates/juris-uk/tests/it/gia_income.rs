//! A general investment account's interest and dividends, taxed each year while the money stays
//! invested (uk.md §14.2, §16.1), through the pack's hooks and through a run.
//!
//! R21: each expected value is arithmetic shown in the test, from the 2026/27 figures: the
//! personal allowance £12,570, the basic rate 20%, the basic rate limit £37,700, the starting rate
//! for savings on up to £5,000, the personal savings allowance £1,000 (basic rate), the dividend
//! allowance £500 and the dividend ordinary rate 10.75%.

use retirecraft_core::model::account::{AllocationRef, Role};
use retirecraft_core::model::plan::{Plan, PlanAccount};
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
};
use retirecraft_core::{AccountView, Character, Growth, IncomeParts, Jurisdiction, PackData, YearMonth};
use serde_json::{Value, json};

use crate::fixture::{account, date, person, plan, prepared};
use crate::income_tax::{close, ctx, ids, line, tax_of};

fn gia(id: &str, owner: &str, balance: f64, policy: Value) -> PlanAccount {
    let mut a = account(id, owner, "uk.gia", Role::Taxable, json!({}), policy);
    if let Some(o) = a.account.observations.first_mut() {
        o.balance = balance;
    }
    a
}

fn plan_with(people: &[&str], accounts: Vec<PlanAccount>) -> Plan {
    let mut p = plan(Some("eng"), people.iter().map(|id| person(id, date(1960, 5, 15))).collect());
    p.accounts = accounts;
    p
}

/// What the account `id` of `p` pays as income in the share `fraction` of a year, at `balance`.
fn income_over(p: &Plan, id: &str, balance: f64, fraction: f64) -> Option<IncomeParts> {
    let r = prepared(p).ok()?;
    let state = r.initial_state();
    let alive = ids(&["a", "b"]);
    let a = p.accounts.iter().find(|a| a.account.id == id)?;
    let kind = a.account.kind.clone();
    let view = AccountView {
        id: &a.account.id,
        owner: &a.account.owner,
        kind: &kind,
        role: Role::Taxable,
        balance,
        cost_basis: None,
        pack: &PackData::default(),
    };
    Some(r.characterise_growth(
        &ctx("eng", &alive, &state, fraction),
        &view,
        Growth { rate: 0.05, amount: balance * 0.05 },
    ))
}

/// The same over a whole year.
fn income_of(p: &Plan, id: &str, balance: f64) -> Option<IncomeParts> {
    income_over(p, id, balance, 1.0)
}

fn of(parts: &IncomeParts, who: &str, character: &Character) -> f64 {
    parts.parts.iter().filter(|(w, c, _)| w == who && c == character).map(|(_, _, a)| a).sum()
}

#[test]
fn a_part_year_pays_that_share_of_a_whole_year_s_income() {
    // docs/07 §7.7: a period of half a year pays half of the year's dividends and interest.
    let p =
        plan_with(&["a"], vec![gia("gia", "a", 40_000.0, json!({ "dividend_yield": 0.03, "interest_yield": 0.02 }))]);
    let whole = income_of(&p, "gia", 40_000.0).unwrap();
    let half = income_over(&p, "gia", 40_000.0, 0.5).unwrap();
    for character in [Character::Dividends, Character::Interest] {
        let year = of(&whole, "a", &character);
        assert!(year > 0.0, "{character:?}");
        close(of(&half, "a", &character), year / 2.0);
    }
}

#[test]
fn dividends_within_the_dividend_allowance_pay_no_tax_and_above_it_pay_the_ordinary_rate() {
    let rules = prepared(&plan_with(&["a"], Vec::new())).unwrap();
    // £50,000 at 1% pays £500 of dividends, the whole dividend allowance; at 3%, £1,500.
    let within = plan_with(&["a"], vec![gia("gia", "a", 50_000.0, json!({ "dividend_yield": 0.01 }))]);
    let above = plan_with(&["a"], vec![gia("gia", "a", 50_000.0, json!({ "dividend_yield": 0.03 }))]);
    let tax = |p: &Plan| {
        let dividends = of(&income_of(p, "gia", 50_000.0).unwrap(), "a", &Character::Dividends);
        tax_of(
            rules.as_ref(),
            "eng",
            &["a"],
            &[("a", Character::Earnings, 30_000.0), ("a", Character::Dividends, dividends)],
        )
    };
    // £30,000 of earnings: taxable £17,430 at 20% is £3,486.
    close(tax(&within).total, 3_486.0);
    // £1,500 of dividends: the first £500 at the nil rate, £1,000 at 10.75% is £107.50.
    let result = tax(&above);
    close(result.total, 3_486.0 + 107.5);
    assert_eq!(line(&result, "a", "Dividend allowance"), Some((500.0, 0.0)));
}

#[test]
fn interest_uses_the_starting_rate_for_savings_and_the_personal_savings_allowance() {
    let p = plan_with(&["a"], vec![gia("gia", "a", 40_000.0, json!({ "interest_yield": 0.04 }))]);
    let interest = of(&income_of(&p, "gia", 40_000.0).unwrap(), "a", &Character::Interest);
    close(interest, 1_600.0);
    let rules = prepared(&plan_with(&["a"], Vec::new())).unwrap();
    // A £14,000 pension: taxable £1,430 at 20% is £286. The starting rate for savings covers up to
    // £5,000 of taxable income, so all £1,600 of interest is at 0%.
    let result = tax_of(
        rules.as_ref(),
        "eng",
        &["a"],
        &[("a", Character::PensionTaxable, 14_000.0), ("a", Character::Interest, interest)],
    );
    close(result.total, 286.0);
    assert_eq!(line(&result, "a", "Starting rate for savings"), Some((1_600.0, 0.0)));
    // £30,000 of earnings leave no starting rate (taxable £17,430). The personal savings allowance
    // of £1,000 is at 0% and the other £600 at 20% is £120, on top of £3,486.
    let result = tax_of(
        rules.as_ref(),
        "eng",
        &["a"],
        &[("a", Character::Earnings, 30_000.0), ("a", Character::Interest, interest)],
    );
    close(result.total, 3_486.0 + 120.0);
    assert_eq!(line(&result, "a", "Personal savings allowance"), Some((1_000.0, 0.0)));
}

#[test]
fn a_joint_account_is_two_accounts_and_each_owner_has_their_own_share_and_allowances() {
    // uk.md §6, docs/07 §5.2: £50,000 held jointly is £25,000 in each name, at 4% dividends.
    let yields = json!({ "dividend_yield": 0.04 });
    let p =
        plan_with(&["a", "b"], vec![gia("gia-a", "a", 25_000.0, yields.clone()), gia("gia-b", "b", 25_000.0, yields)]);
    let a = income_of(&p, "gia-a", 25_000.0).unwrap();
    let b = income_of(&p, "gia-b", 25_000.0).unwrap();
    // £25,000 × 4% = £1,000 each, to its own owner and no one else.
    close(of(&a, "a", &Character::Dividends), 1_000.0);
    close(of(&b, "b", &Character::Dividends), 1_000.0);
    assert!(a.parts.iter().all(|(who, _, _)| who == "a") && b.parts.iter().all(|(who, _, _)| who == "b"));
    // Each has £30,000 of earnings, £3,486 of tax, and £1,000 of dividends less their own £500
    // allowance at 10.75%: £53.75 each.
    let rules = prepared(&plan_with(&["a", "b"], Vec::new())).unwrap();
    let result = tax_of(
        rules.as_ref(),
        "eng",
        &["a", "b"],
        &[
            ("a", Character::Earnings, 30_000.0),
            ("b", Character::Earnings, 30_000.0),
            ("a", Character::Dividends, of(&a, "a", &Character::Dividends)),
            ("b", Character::Dividends, of(&b, "b", &Character::Dividends)),
        ],
    );
    close(result.total, 2.0 * (3_486.0 + 53.75));
}

#[test]
fn an_account_with_no_yield_pays_no_income_and_is_named() {
    let named = |p: &Plan| {
        let uk = retirecraft_juris_uk::UkPack::new();
        let figs = crate::fixture::figures(&uk);
        let rules = uk.prepare(p, &figs, &retirecraft_core::model::price_level::PriceLevel::Constant(0.02)).unwrap();
        rules
            .entitlement_streams()
            .warnings
            .iter()
            .filter(|w| w.code == "uk.gia_yield_not_entered")
            .map(|w| (w.account.clone(), w.data.clone()))
            .collect::<Vec<_>>()
    };
    let none = plan_with(&["a"], vec![gia("bare", "a", 50_000.0, json!({}))]);
    assert!(income_of(&none, "bare", 50_000.0).unwrap().parts.is_empty());
    assert_eq!(
        named(&none),
        vec![(Some("bare".to_owned()), json!({ "not_entered": ["dividend_yield", "interest_yield"] }))]
    );
    // One yield entered: only the other is named. A yield of nil, entered, is an answer.
    let some = plan_with(&["a"], vec![gia("part", "a", 50_000.0, json!({ "dividend_yield": 0.02 }))]);
    assert_eq!(named(&some), vec![(Some("part".to_owned()), json!({ "not_entered": ["interest_yield"] }))]);
    let both =
        plan_with(&["a"], vec![gia("all", "a", 50_000.0, json!({ "dividend_yield": 0.0, "interest_yield": 0.0 }))]);
    assert!(named(&both).is_empty());
    // A plan with no general investment account raises neither warning.
    assert!(named(&plan_with(&["a"], Vec::new())).is_empty());
    // The blanket warning is gone, for every plan with a general investment account.
    let uk = retirecraft_juris_uk::UkPack::new();
    let rules = uk
        .prepare(
            &none,
            &crate::fixture::figures(&uk),
            &retirecraft_core::model::price_level::PriceLevel::Constant(0.02),
        )
        .unwrap();
    assert!(rules.entitlement_streams().warnings.iter().all(|w| w.code != "uk.tax_not_computed"));
}

/// The capital gains tax a run charges in its second year, where one person lives off a general
/// investment account that pays `dividend_yield`.
fn gains_tax_in_year_two(dividend_yield: f64) -> Option<f64> {
    let mut p = plan_with(&["a"], vec![gia("gia", "a", 100_000.0, json!({ "dividend_yield": dividend_yield }))]);
    if let Some(a) = p.accounts.first_mut() {
        a.account.allocation = AllocationRef::FixedRate(0.05);
        if let Some(o) = a.account.observations.first_mut() {
            o.cost_basis = Some(50_000.0);
        }
    }
    p.streams.push(CashFlowStream {
        id: "spend".to_owned(),
        name: "spend".to_owned(),
        owner: None,
        direction: StreamDirection::Expense,
        annual_amount: 30_000.0,
        start: StreamBoundary::Date(YearMonth { year: 2027, month: 4 }),
        end: StreamBoundary::PlanEnd,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::Earnings,
        class: SpendingClass::Essential,
    });
    let run = crate::fixture::project(&p).ok()?;
    let second = run.periods.get(1)?;
    let gains: f64 =
        second.tax_lines.iter().filter(|l| l.label_key.starts_with("Capital gains tax")).map(|l| l.amount).sum();
    Some(gains)
}

#[test]
fn income_that_was_taxed_while_invested_is_not_taxed_again_as_a_gain_on_a_sale() {
    // £100,000 grows 5% a year from a cost of £50,000. Paying 4% as dividends is £4,000 of income
    // in the first year, inside the £12,570 personal allowance of a person with nothing else, so
    // no tax is due on it. The core adds it to the cost, so the gain in the £30,000
    // sold in the second year is smaller than with no yield.
    let with = gains_tax_in_year_two(0.04).unwrap();
    let without = gains_tax_in_year_two(0.0).unwrap();
    assert!(without > 0.0, "the sale is a taxable gain: {without}");
    assert!(with < without, "{with} is not below {without}");
}
