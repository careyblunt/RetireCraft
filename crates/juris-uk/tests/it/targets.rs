//! The fill targets (uk.md §19) through `targets` and `target_room`.
//!
//! R21: each expected value is arithmetic shown step by step from the 2026/27 figures uk.md cites:
//! the personal allowance £12,570, withdrawn by £1 for every £2 of adjusted net income above
//! £100,000 (§2.5); the basic rate limit £37,700 and the higher rate limit £125,140 (§2.6); the
//! Scottish limits on taxable income £16,956, £31,092, £62,430 and £125,140 (§2.7); relief at
//! source extending the limits (§5.2); and the lump sum allowance £268,275 (§3.3).

use retirecraft_core::model::account::Role;
use retirecraft_core::model::drawdown::{DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart};
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_core::{
    AccountView, Character, IncomeBreakdown, PackData, PackState, PeriodCtx, PersonId, Rules, TargetScope, YearMonth,
};
use retirecraft_juris_uk::rules::UkState;
use serde_json::json;

use crate::fixture::{account, date, person, plan, prepared};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} is not {expected}");
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn rules() -> Result<Box<dyn Rules>, Vec<retirecraft_core::Issue>> {
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account(
        "dc",
        "a",
        "uk.sipp",
        Role::PreTaxPension,
        json!({}),
        json!({ "access_method": "drawdown" }),
    ));
    prepared(&p)
}

fn ctx<'a>(region: &'a str, alive: &'a [PersonId], state: &'a PackState) -> PeriodCtx<'a> {
    PeriodCtx {
        period: 0,
        tax_year: 2026,
        start: ym(2026, 4),
        end: ym(2027, 4),
        fraction: 1.0,
        region: Some(region),
        alive,
        state,
    }
}

fn income(parts: &[(Character, f64)]) -> IncomeBreakdown {
    let mut out = IncomeBreakdown::default();
    for (character, amount) in parts {
        *out.by_person.entry("a".to_owned()).or_default().entry(character.clone()).or_insert(0.0) += amount;
    }
    out
}

/// The room under `target` for "a" with `income`, in `region`, with the state given.
fn room(r: &dyn Rules, state: &PackState, region: &str, target: &str, inc: &IncomeBreakdown) -> f64 {
    let alive = vec!["a".to_owned()];
    r.target_room(&ctx(region, &alive, state), &target.to_owned(), Some(&"a".to_owned()), inc)
}

fn pension(amount: f64) -> IncomeBreakdown {
    income(&[(Character::PensionTaxable, amount)])
}

#[test]
fn every_target_of_section_19_is_offered_for_each_person() {
    let r = rules().unwrap();
    let ids: Vec<&str> = r.targets().iter().map(|t| t.id.as_str()).collect();
    for id in [
        "uk.personal_allowance",
        "uk.basic_rate_top",
        "uk.higher_rate_top",
        "uk.taper_start",
        "uk.tax_free_only",
        "uk.scottish_basic_top",
        "uk.scottish_intermediate_top",
        "uk.uk_basic_rate_limit",
        "uk.scottish_higher_top",
    ] {
        assert!(ids.contains(&id), "{id} is missing from {ids:?}");
    }
    assert!(r.targets().iter().all(|t| t.scope == TargetScope::Person));
}

#[test]
fn the_rest_of_the_uk_levels_are_the_allowance_and_the_limits_above_it() {
    let r = rules().unwrap();
    let state = r.initial_state();
    let now = pension(10_000.0);
    // 12,570 − 10,000.
    close(room(r.as_ref(), &state, "eng", "uk.personal_allowance", &now), 2_570.0);
    // 12,570 + 37,700 − 10,000.
    close(room(r.as_ref(), &state, "eng", "uk.basic_rate_top", &now), 40_270.0);
    close(room(r.as_ref(), &state, "eng", "uk.uk_basic_rate_limit", &now), 40_270.0);
    // Where the additional rate starts, taxable income of £125,140, the allowance is nil:
    // 100,000 + 2 × 12,570 = 125,140. From £110,000 that is 15,140 more.
    close(room(r.as_ref(), &state, "eng", "uk.higher_rate_top", &pension(110_000.0)), 15_140.0);
    close(room(r.as_ref(), &state, "eng", "uk.higher_rate_top", &now), 115_140.0);
    // Adjusted net income of £100,000, with £5,000 of interest on top of the pension:
    // 100,000 − 10,000 − 5,000.
    let with_interest = income(&[(Character::PensionTaxable, 10_000.0), (Character::Interest, 5_000.0)]);
    close(room(r.as_ref(), &state, "eng", "uk.taper_start", &with_interest), 85_000.0);
    // Above a level there is no room, never less.
    close(room(r.as_ref(), &state, "eng", "uk.personal_allowance", &pension(20_000.0)), 0.0);
}

#[test]
fn the_allowance_falls_in_the_taper_as_the_pension_rises() {
    // £110,000 of interest and no pension: each £1 of pension cuts the allowance by 50p, so the
    // pension x that meets it solves x = 12,570 − (x + 110,000 − 100,000) / 2, which is 1.5x =
    // 7,570, x = 5,046.67.
    let r = rules().unwrap();
    let state = r.initial_state();
    let interest = income(&[(Character::Interest, 110_000.0)]);
    close(room(r.as_ref(), &state, "eng", "uk.personal_allowance", &interest), 7_570.0 / 1.5);
}

#[test]
fn scottish_levels_are_the_scottish_bands_and_the_uk_basic_rate_limit() {
    let r = rules().unwrap();
    let state = r.initial_state();
    let now = pension(10_000.0);
    // The Scottish basic band ends at taxable income of £16,956: 12,570 + 16,956 − 10,000.
    close(room(r.as_ref(), &state, "sct", "uk.basic_rate_top", &now), 19_526.0);
    close(room(r.as_ref(), &state, "sct", "uk.scottish_basic_top", &now), 19_526.0);
    // 12,570 + 31,092 − 10,000.
    close(room(r.as_ref(), &state, "sct", "uk.scottish_intermediate_top", &now), 33_662.0);
    // The UK limit that governs savings and dividends: 12,570 + 37,700 − 10,000.
    close(room(r.as_ref(), &state, "sct", "uk.uk_basic_rate_limit", &now), 40_270.0);
    // Where 45% starts, taxable £62,430: 12,570 + 62,430 − 10,000.
    close(room(r.as_ref(), &state, "sct", "uk.scottish_higher_top", &now), 65_000.0);
    // Where 48% starts, taxable £125,140, the allowance nil, as in the rest of the UK.
    close(room(r.as_ref(), &state, "sct", "uk.higher_rate_top", &pension(110_000.0)), 15_140.0);
}

#[test]
fn relief_at_source_extends_the_limits() {
    // §5.2: £1,000 gross paid with relief at source lifts the basic rate limit to £38,700:
    // 12,570 + 38,700 − 10,000.
    let r = rules().unwrap();
    let mut state = r.initial_state();
    if let Some(s) = state.get_mut::<UkState>() {
        s.ras_gross.insert(("a".to_owned(), 2026), 1_000.0);
    }
    close(room(r.as_ref(), &state, "eng", "uk.basic_rate_top", &pension(10_000.0)), 41_270.0);
    // For a Scottish taxpayer it lifts only the Scottish limits (s.192(4A); §9 Q5, #243): the UK
    // basic rate limit stays 12,570 + 37,700 − 10,000, and the Scottish basic band's top rises to
    // 12,570 + 31,092 + 1,000 − 10,000.
    close(room(r.as_ref(), &state, "sct", "uk.uk_basic_rate_limit", &pension(10_000.0)), 40_270.0);
    close(room(r.as_ref(), &state, "sct", "uk.scottish_intermediate_top", &pension(10_000.0)), 34_662.0);
}

#[test]
fn rooms_never_rise_as_the_pension_rises() {
    let r = rules().unwrap();
    let state = r.initial_state();
    for region in ["eng", "sct"] {
        for target in r.targets().iter().map(|t| t.id.clone()).filter(|t| t != "uk.tax_free_only") {
            let mut previous = f64::INFINITY;
            for step in 0..300 {
                let now = room(r.as_ref(), &state, region, &target, &pension(f64::from(step) * 500.0));
                assert!(now >= 0.0 && now <= previous + 1e-9, "{target} in {region} at step {step}: {now}");
                previous = now;
            }
        }
    }
}

#[test]
fn tax_free_only_is_the_tax_free_cash_left_until_a_taxable_pound_is_drawn() {
    // §3.4: drawdown takes tax-free cash first. With the whole £268,275 left, £10,000 drawn from a
    // £100,000 pot is tax-free and leaves 268,275 − 10,000; a further £30,000 passes the quarter
    // of the pot and pays taxable income, so the room is nil.
    let r = rules().unwrap();
    let mut state = r.initial_state();
    let alive = vec!["a".to_owned()];
    let (id, owner, kind, pack) = ("dc".to_owned(), "a".to_owned(), "uk.sipp".to_owned(), PackData(json!({})));
    let pot = |balance| AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance,
        cost_basis: None,
        pack: &pack,
    };
    let none = IncomeBreakdown::default();
    close(room(r.as_ref(), &state, "eng", "uk.tax_free_only", &none), 268_275.0);
    let first = r.characterise(&ctx("eng", &alive, &state), &pot(100_000.0), 10_000.0);
    r.apply(&mut state, &first.effects);
    close(room(r.as_ref(), &state, "eng", "uk.tax_free_only", &none), 258_275.0);
    let second = r.characterise(&ctx("eng", &alive, &state), &pot(90_000.0), 30_000.0);
    r.apply(&mut state, &second.effects);
    close(room(r.as_ref(), &state, "eng", "uk.tax_free_only", &none), 0.0);
    // The next period starts afresh.
    let alive = vec!["a".to_owned()];
    let next =
        PeriodCtx { period: 1, tax_year: 2027, start: ym(2027, 4), end: ym(2028, 4), ..ctx("eng", &alive, &state) };
    assert!(r.target_room(&next, &"uk.tax_free_only".to_owned(), Some(&"a".to_owned()), &none) > 0.0);
}

#[test]
fn tax_free_only_from_a_ufpls_pension_is_refused() {
    // Seam walk-through S7: a UFPLS is never tax-free only (§3.5).
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account("dc", "a", "uk.sipp", Role::PreTaxPension, json!({}), json!({ "access_method": "ufpls" })));
    p.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "cash".to_owned(),
        name: "cash".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::FillTarget { target: "uk.tax_free_only".to_owned(), person: Some("a".to_owned()) },
        stack: Vec::new(),
    }]);
    let issues = prepared(&p).err().unwrap_or_default();
    assert!(issues.iter().any(|i| i.code == "uk.tax_free_only_with_ufpls"), "{issues:?}");
}

#[test]
fn a_phase_that_fills_the_personal_allowance_draws_pension_income_up_to_it_through_the_core() {
    // A retired person with £30,000 a year of spending, a SIPP all in drawdown already (so every
    // pound out is taxable, §3.2) and cash: the phase takes pension income until it reaches the
    // £12,570 allowance, so no income tax is due, and the other 30,000 − 12,570 = £17,430 comes
    // from cash (docs/07 §7.4; uk.md §19).
    use retirecraft_core::model::stream::{
        CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
    };
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account(
        "dc",
        "a",
        "uk.sipp",
        Role::PreTaxPension,
        json!({ "crystallised": 100_000.0 }),
        json!({ "access_method": "drawdown" }),
    ));
    p.accounts.push(account("cash", "a", "uk.cash", Role::Cash, json!({}), json!({})));
    p.streams.push(CashFlowStream {
        id: "spend".to_owned(),
        name: "spend".to_owned(),
        owner: None,
        direction: StreamDirection::Expense,
        annual_amount: 30_000.0,
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::Earnings,
        class: SpendingClass::Essential,
    });
    p.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "fill".to_owned(),
        name: "fill".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::FillTarget { target: "uk.personal_allowance".to_owned(), person: Some("a".to_owned()) },
        stack: Vec::new(),
    }]);
    let run = crate::fixture::project(&p).unwrap();
    let first = run.periods.first().unwrap();
    assert!(first.taxes.abs() < 0.01, "tax {}", first.taxes);
    let drawn = |id: &str| first.withdrawals.get(id).copied().unwrap_or(0.0);
    assert!((drawn("dc") - 12_570.0).abs() < 0.01, "{:?}", first.withdrawals);
    assert!((drawn("cash") - 17_430.0).abs() < 0.01, "{:?}", first.withdrawals);
}

/// A plan for "a" in `region` with a SIPP and one phase filling `target` from the plan start.
fn filling(region: &str, target: &str) -> retirecraft_core::model::plan::Plan {
    let mut p = plan(Some(region), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account(
        "dc",
        "a",
        "uk.sipp",
        Role::PreTaxPension,
        json!({ "crystallised": 100_000.0 }),
        json!({ "access_method": "drawdown" }),
    ));
    p.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "fill".to_owned(),
        name: "fill".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::FillTarget { target: target.to_owned(), person: Some("a".to_owned()) },
        stack: Vec::new(),
    }]);
    p
}

#[test]
fn a_scottish_target_for_a_plan_with_no_scottish_taxpayer_is_refused() {
    // uk.md §19: the Scottish targets need a Scottish taxpayer in some period.
    for target in ["uk.scottish_basic_top", "uk.scottish_intermediate_top", "uk.scottish_higher_top"] {
        let issues = prepared(&filling("eng", target)).err().unwrap_or_default();
        assert!(
            issues
                .iter()
                .any(|i| i.code == "uk.scottish_target_not_scottish_taxpayer" && i.path == "drawdown.phases[0].rule"),
            "{target}: {issues:?}"
        );
        assert!(prepared(&filling("sct", target)).is_ok(), "{target} in Scotland");
    }
    // A plan that moves to Scotland later has a Scottish taxpayer.
    let mut moving = filling("eng", "uk.scottish_basic_top");
    moving.moves.push(retirecraft_core::model::policy::RegionMove {
        from: StreamBoundary::Date(ym(2028, 4)),
        region: "sct".to_owned(),
    });
    assert!(prepared(&moving).is_ok());
}

#[test]
fn outside_scotland_a_scottish_target_holds_at_the_rest_of_the_uk_band_or_is_paused() {
    // uk.md §19. The Scottish basic band's top holds at the basic-rate band's top:
    // 12,570 + 37,700 − 10,000. The Scottish higher band's top at the higher-rate band's top,
    // where the allowance is nil: 125,140 − 10,000. The intermediate band has no rest-of-UK
    // counterpart: no room.
    let r = rules().unwrap();
    let state = r.initial_state();
    let now = pension(10_000.0);
    close(room(r.as_ref(), &state, "eng", "uk.scottish_basic_top", &now), 40_270.0);
    close(room(r.as_ref(), &state, "eng", "uk.scottish_higher_top", &now), 115_140.0);
    close(room(r.as_ref(), &state, "eng", "uk.scottish_intermediate_top", &now), 0.0);
}

#[test]
fn each_period_outside_scotland_warns_that_a_scottish_target_is_held_or_paused() {
    // A Scottish household moves to England in April 2028: the periods from then on warn, the
    // ones before do not (uk.md §19).
    for (target, held_at) in
        [("uk.scottish_intermediate_top", None), ("uk.scottish_basic_top", Some("uk.basic_rate_top"))]
    {
        let mut p = filling("sct", target);
        p.moves.push(retirecraft_core::model::policy::RegionMove {
            from: StreamBoundary::Date(ym(2028, 4)),
            region: "eng".to_owned(),
        });
        let run = crate::fixture::project(&p).unwrap();
        let warned: Vec<_> = run.warnings.iter().filter(|w| w.code == "uk.scottish_target_outside_scotland").collect();
        for period in &run.periods {
            let here = warned.iter().filter(|w| w.period == Some(period.period)).count();
            let expected = usize::from(period.start >= ym(2028, 4));
            assert_eq!(here, expected, "{target} in {:?}", period.start);
        }
        assert!(!warned.is_empty());
        for w in warned {
            assert_eq!(w.data["target"], json!(target));
            assert_eq!(w.data["held_at"], json!(held_at));
            assert_eq!(w.data["paused"], json!(held_at.is_none()));
        }
    }
}

#[test]
fn a_marriage_allowance_giver_s_personal_allowance_room_falls_by_the_amount_transferred() {
    // uk.md §16.3: "a" has a £8,000 pension and gives Marriage Allowance to "b", who earns
    // £30,000 at the basic rate. The amount is 10% of £12,570, £1,257, rounded up to £1,260
    // (s.55B(5)), so "a"'s allowance is 12,570 − 1,260 = £11,310 and the room under it is
    // 11,310 − 8,000 = £3,310, where without the election it is 12,570 − 8,000 = £4,570.
    let couple = |pack: serde_json::Value| {
        let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15)), person("b", date(1960, 5, 15))]);
        p.pack = PackData(pack);
        prepared(&p)
    };
    let mut inc = IncomeBreakdown::default();
    inc.by_person.entry("a".to_owned()).or_default().insert(Character::PensionTaxable, 8_000.0);
    inc.by_person.entry("b".to_owned()).or_default().insert(Character::Earnings, 30_000.0);
    let alive = vec!["a".to_owned(), "b".to_owned()];
    let room_of = |r: &dyn Rules| {
        let state = r.initial_state();
        r.target_room(&ctx("eng", &alive, &state), &"uk.personal_allowance".to_owned(), Some(&"a".to_owned()), &inc)
    };
    let giving = couple(json!({ "marriage_allowance_from": "a" })).unwrap();
    let not = couple(json!({})).unwrap();
    close(room_of(giving.as_ref()), 3_310.0);
    close(room_of(not.as_ref()), 4_570.0);
}
