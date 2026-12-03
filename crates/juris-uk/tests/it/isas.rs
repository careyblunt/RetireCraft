//! ISAs and the Lifetime ISA (uk.md §13) through the pack's hooks.
//!
//! R21: each expected value is a worked example uk.md cites, or arithmetic shown step by step
//! from its figures: the overall subscription limit £20,000 a year (§13.1 [S66]); the Lifetime
//! ISA limit £4,000 within it, nothing from the 50th birthday (§13.3 [S92]); the bonus of 25%,
//! up to £1,000 a year (§13.3 [S94 para 1(1); S92]); and the withdrawal charge of 25% before 60
//! (§13.3 [S94 para 5(b); S93]).

use retirecraft_core::model::account::{OneTimeContribution, Role};
use retirecraft_core::model::plan::{Plan, PlanAccount};
use retirecraft_core::model::stream::{GrowthRule, StreamBoundary};
use retirecraft_core::{
    Access, AccountView, ContributionRequest, ContributionResult, Date, IncomeBreakdown, PackData, PackState,
    PeriodCtx, PersonId, Rules, YearMonth,
};
use serde_json::json;

use crate::fixture::{account, date, person, plan, prepared};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn isa(id: &str, kind: &str) -> PlanAccount {
    account(id, "a", kind, Role::TaxFreeWrapper, json!({}), json!({}))
}

fn rules(birth: Date) -> Result<Box<dyn Rules>, Vec<retirecraft_core::Issue>> {
    let mut p = plan(Some("eng"), vec![person("a", birth)]);
    p.accounts = vec![isa("isa1", "uk.isa"), isa("isa2", "uk.isa"), isa("lisa", "uk.lifetime_isa")];
    prepared(&p)
}

/// Someone aged 36 in 2026/27, well before 40 and 50.
fn young() -> Date {
    date(1990, 5, 15)
}

struct View {
    id: String,
    owner: String,
    kind: String,
    pack: PackData,
}

impl View {
    fn new(id: &str, kind: &str) -> Self {
        Self { id: id.to_owned(), owner: "a".to_owned(), kind: kind.to_owned(), pack: PackData(json!({})) }
    }

    fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: Role::TaxFreeWrapper,
            balance: 10_000.0,
            cost_basis: None,
            pack: &self.pack,
        }
    }
}

fn ctx<'a>(year: i32, alive: &'a [PersonId], state: &'a PackState) -> PeriodCtx<'a> {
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

/// Subscribes `asks` (account, amount) in one `contribute` call in tax year `year`, all year, and
/// applies the effects.
fn subscribe(r: &dyn Rules, state: &mut PackState, year: i32, asks: &[(&View, f64)]) -> Vec<ContributionResult> {
    let alive = vec!["a".to_owned()];
    let views: Vec<AccountView> = asks.iter().map(|(v, _)| v.view()).collect();
    let req: Vec<ContributionRequest> = asks
        .iter()
        .map(|(v, amount)| ContributionRequest {
            account: v.id.clone(),
            employee: *amount,
            employer: 0.0,
            months: (ym(year, 4), ym(year + 1, 3)),
        })
        .collect();
    let out = r.contribute(&ctx(year, &alive, state), &IncomeBreakdown::default(), &views, &req);
    for result in &out {
        r.apply(state, &result.effects);
    }
    out
}

#[test]
fn subscriptions_to_all_isas_share_one_twenty_thousand_pound_limit() {
    // §13.1: £15,000 and then £8,000 in one year: the second takes the £5,000 left and £3,000 is
    // refused, with a warning (§13.2 "Model at 1.0": the excess is reduced).
    let r = rules(young()).unwrap();
    let mut state = r.initial_state();
    let (one, two) = (View::new("isa1", "uk.isa"), View::new("isa2", "uk.isa"));
    let out = subscribe(r.as_ref(), &mut state, 2026, &[(&one, 15_000.0), (&two, 8_000.0)]);
    close(out[0].to_pot, 15_000.0);
    close(out[1].to_pot, 5_000.0);
    close(out[1].refused, 3_000.0);
    close(out[1].cost_to_member, 5_000.0);
    assert!(out[1].warnings.iter().any(|w| w.code == "uk.isa_subscription_limit_exceeded"));
    // The next tax year has its own limit.
    let next = subscribe(r.as_ref(), &mut state, 2027, &[(&one, 20_000.0)]);
    close(next[0].to_pot, 20_000.0);
    close(next[0].refused, 0.0);
}

#[test]
fn a_lifetime_isa_takes_four_thousand_pounds_with_a_quarter_on_top() {
    // §13.3: £4,000 earns the full £1,000 bonus; £5,000 asked is held to £4,000.
    let r = rules(young()).unwrap();
    let mut state = r.initial_state();
    let lisa = View::new("lisa", "uk.lifetime_isa");
    let out = subscribe(r.as_ref(), &mut state, 2026, &[(&lisa, 5_000.0)]);
    close(out[0].cost_to_member, 4_000.0);
    close(out[0].to_pot, 4_000.0 + 0.25 * 4_000.0);
    close(out[0].refused, 1_000.0);
    // The Lifetime ISA's £4,000 counts towards the £20,000 (§13.1): an ISA then takes £16,000 of
    // £17,000 asked.
    let isa = View::new("isa1", "uk.isa");
    let out = subscribe(r.as_ref(), &mut state, 2026, &[(&isa, 17_000.0)]);
    close(out[0].to_pot, 16_000.0);
    close(out[0].refused, 1_000.0);
}

#[test]
fn the_lifetime_isa_bonus_does_not_use_the_isa_limit() {
    // §13.2: the test is on subscriptions before the bonus: £4,000 and £16,000 fit exactly.
    let r = rules(young()).unwrap();
    let mut state = r.initial_state();
    let (lisa, isa) = (View::new("lisa", "uk.lifetime_isa"), View::new("isa1", "uk.isa"));
    let out = subscribe(r.as_ref(), &mut state, 2026, &[(&lisa, 4_000.0), (&isa, 16_000.0)]);
    close(out[0].refused + out[1].refused, 0.0);
}

#[test]
fn a_lifetime_isa_takes_nothing_from_the_fiftieth_birthday() {
    // §13.3: someone born 10 October 1977 is 50 in October 2027. In 2027/28, six of the twelve
    // months (April to September) are before it: of £4,000 asked over the year, £2,000 is
    // subscribed with a £500 bonus and £2,000 refused.
    let r = rules(date(1977, 10, 10)).unwrap();
    let mut state = r.initial_state();
    let lisa = View::new("lisa", "uk.lifetime_isa");
    let out = subscribe(r.as_ref(), &mut state, 2027, &[(&lisa, 4_000.0)]);
    close(out[0].to_pot, 2_000.0 + 500.0);
    close(out[0].refused, 2_000.0);
    assert!(out[0].warnings.iter().any(|w| w.code == "uk.lifetime_isa_after_50"));
    let after = subscribe(r.as_ref(), &mut state, 2028, &[(&lisa, 4_000.0)]);
    close(after[0].to_pot, 0.0);
}

#[test]
fn the_pack_maximum_is_the_limit_left() {
    let r = rules(young()).unwrap();
    let mut state = r.initial_state();
    let (isa, lisa) = (View::new("isa1", "uk.isa"), View::new("lisa", "uk.lifetime_isa"));
    let alive = vec!["a".to_owned()];
    let months = (ym(2026, 4), ym(2027, 3));
    let most = |r: &dyn Rules, state: &PackState, v: &View| {
        r.contribution_maximum(&ctx(2026, &alive, state), &IncomeBreakdown::default(), &v.view(), months)
    };
    close(most(r.as_ref(), &state, &isa).unwrap(), 20_000.0);
    close(most(r.as_ref(), &state, &lisa).unwrap(), 4_000.0);
    // After £17,000 into an ISA: £3,000 left for either.
    subscribe(r.as_ref(), &mut state, 2026, &[(&isa, 17_000.0)]);
    close(most(r.as_ref(), &state, &isa).unwrap(), 3_000.0);
    close(most(r.as_ref(), &state, &lisa).unwrap(), 3_000.0);
}

#[test]
fn a_lifetime_isa_withdrawal_before_60_bears_the_charge_and_never_after() {
    // HMRC's example [S93], uk.md §13.3: to receive £4,000, £5,333.33 is withdrawn and 25% of it,
    // £1,333.33, is the charge.
    let r = rules(date(1975, 7, 20)).unwrap();
    let state = r.initial_state();
    let alive = vec!["a".to_owned()];
    let lisa = View::new("lisa", "uk.lifetime_isa");
    let Access::Penalised { rate } = r.access(&ctx(2026, &alive, &state), &lisa.view()) else {
        panic!("a Lifetime ISA at 51 is charged")
    };
    close(rate, 0.25);
    let withdrawn: f64 = 5_333.33;
    assert!((withdrawn * rate - 1_333.33).abs() < 0.01);
    assert!((withdrawn * (1.0 - rate) - 4_000.0).abs() < 0.01);
    // Born 20 July 1975, 60 on 20 July 2035: every period starting on or after it is free of the
    // charge (§1 whole-period access), through to 100.
    for year in 2036..2075 {
        assert_eq!(r.access(&ctx(year, &alive, &state), &lisa.view()), Access::Open, "{year}");
    }
    // An ISA is never charged.
    let plain = View::new("isa1", "uk.isa");
    assert_eq!(r.access(&ctx(2026, &alive, &state), &plain.view()), Access::Open);
}

#[test]
fn a_lifetime_isa_paid_into_at_40_or_over_when_it_holds_nothing_is_refused() {
    // §13.3: the first payment must be made before 40. Someone born in 1980 is 46 in 2026.
    let mut lisa = isa("lisa", "uk.lifetime_isa");
    lisa.account.observations[0].balance = 0.0;
    lisa.policy.one_time.push(OneTimeContribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        amount: 1_000.0,
        growth: GrowthRule::None,
        date: StreamBoundary::PlanStart,
    });
    let mut p: Plan = plan(Some("eng"), vec![person("a", date(1980, 1, 1))]);
    p.accounts.push(lisa.clone());
    let issues = prepared(&p).err().unwrap_or_default();
    assert!(issues.iter().any(|i| i.code == "uk.lifetime_isa_opened_after_40"), "{issues:?}");
    // With money already in it, it was opened in time.
    p.accounts[0].account.observations[0].balance = 5_000.0;
    assert!(prepared(&p).is_ok());
}

#[test]
fn the_age_40_test_is_on_the_first_payment_not_the_plan_s_start() {
    // §13.3 [S92]: the first payment must be made before 40. Born 1 January 1988, "a" is 38 when
    // the plan starts in April 2026 and 40 in January 2028.
    use retirecraft_core::model::account::{Contribution, ContributionRule};
    use retirecraft_core::model::stream::Who;
    let with_payments_from = |start: StreamBoundary| {
        let mut lisa = isa("lisa", "uk.lifetime_isa");
        lisa.account.observations[0].balance = 0.0;
        lisa.policy.contributions.push(Contribution {
            id: "c".to_owned(),
            name: "c".to_owned(),
            rule: ContributionRule::FlatAmount { amount: 1_000.0, growth: GrowthRule::None },
            start,
            end: StreamBoundary::PlanEnd,
        });
        let mut p: Plan = plan(Some("eng"), vec![person("a", date(1988, 1, 1))]);
        p.accounts.push(lisa);
        p
    };
    let refused =
        |p: &Plan| prepared(p).err().unwrap_or_default().iter().any(|i| i.code == "uk.lifetime_isa_opened_after_40");
    // Payments from 42, in January 2030: the first is after 40.
    assert!(refused(&with_payments_from(StreamBoundary::AtAge(Who::Person("a".to_owned()), 42))));
    // From the plan's start, at 38: before 40.
    assert!(!refused(&with_payments_from(StreamBoundary::PlanStart)));
    // From retirement, which only the timeline places: not refused, but the run says it can't tell.
    let unknown = with_payments_from(StreamBoundary::AtRetirement("a".to_owned()));
    assert!(!refused(&unknown));
    let warnings = prepared(&unknown).unwrap().entitlement_streams().warnings;
    assert!(warnings.iter().any(|w| w.code == "uk.lifetime_isa_first_payment_unknown"), "{warnings:?}");
}

#[test]
fn a_lifetime_isa_whose_contributions_an_event_pauses_is_not_known_to_start_before_40() {
    // §13.3 [S92]. Born 1 January 1991, "a" is 35 when the plan starts in April 2026, 40 in
    // January 2031 and 42 in January 2033. Contributions run from the plan's start, but an event
    // pauses them until 42, so the first payment may be after 40: the run warns, and the plan is
    // neither refused nor passed as before 40.
    use retirecraft_core::model::account::{Contribution, ContributionRule};
    use retirecraft_core::model::event::{Effect, Event, EventCategory, EventEnd};
    use retirecraft_core::model::stream::Who;
    let mut lisa = isa("lisa", "uk.lifetime_isa");
    lisa.account.observations[0].balance = 0.0;
    lisa.policy.contributions.push(Contribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        rule: ContributionRule::FlatAmount { amount: 1_000.0, growth: GrowthRule::None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
    });
    let mut p: Plan = plan(Some("eng"), vec![person("a", date(1991, 1, 1))]);
    p.accounts.push(lisa);
    p.events.push(Event {
        id: "pause".to_owned(),
        name: "pause".to_owned(),
        category: EventCategory::Other,
        about: Some(Who::Person("a".to_owned())),
        start: StreamBoundary::PlanStart,
        end: Some(EventEnd::Until(StreamBoundary::AtAge(Who::Person("a".to_owned()), 42))),
        effects: vec![Effect::ScaleContribution { account: "lisa".to_owned(), factor: 0.0 }],
        note: String::new(),
    });
    let warnings = prepared(&p).unwrap().entitlement_streams().warnings;
    assert!(warnings.iter().any(|w| w.code == "uk.lifetime_isa_first_payment_unknown"), "{warnings:?}");
}
