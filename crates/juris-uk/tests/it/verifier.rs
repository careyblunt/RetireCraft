//! The UK Verifier's cases (#78; docs/07 §16.2, R21).
//!
//! Every expected value here was worked out by the Verifier, apart from the implementation, from a
//! published source or from arithmetic on cited figures. Each test names its source, the figures
//! and the arithmetic. The arithmetic was also run in a script of the Verifier's own, kept with the
//! report in `docs/verifier/uk-2026.md`. Sources were read on 2026-12-04.
//!
//! Figures for 2026/27 (uk.md §2.5–§2.8, each cited there): personal allowance £12,570, tapered by
//! half the adjusted net income above £100,000 and rounded up (ITA 2007 s.35); basic and higher
//! rate limits £37,700 and £125,140 on taxable income, at 20%, 40% and 45%; Scottish limits £3,967,
//! £16,956, £31,092, £62,430 and £125,140, at 19%, 20%, 21%, 42%, 45% and 48%; starting rate for
//! savings 0% on up to £5,000; savings allowance £1,000, £500 or nil; dividend allowance £500; and
//! dividend rates 10.75%, 35.75% and 39.35%.

use retirecraft_core::model::account::Role;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_core::{
    AccountView, Character, ContributionRequest, ContributionResult, Issue, Jurisdiction, PackData, PackState, Rules,
    YearMonth,
};
use retirecraft_juris_uk::UkPack;
use serde_json::{Value, json};

use crate::fixture::{account, date, entitlement, figures, person, plan, prepared};
use crate::income_tax::{close, ctx, ids, income, rules, single, tax_of};

/// The tax on one person "a"'s income in `region` for the whole of 2026/27.
fn tax_one(region: &str, parts: &[(Character, f64)]) -> Result<retirecraft_core::TaxResult, Vec<Issue>> {
    let parts: Vec<_> = parts.iter().map(|(c, a)| ("a", c.clone(), *a)).collect();
    single(region).map(|r| tax_of(r.as_ref(), region, &["a"], &parts))
}

#[test]
fn gov_uk_starting_rate_example_leaves_two_hundred_pounds_of_interest_untaxed() {
    // gov.uk, "Tax on savings interest: how much is tax free",
    // https://www.gov.uk/apply-tax-free-interest-on-savings/how-much-is-tax-free [uk.md S69]: £16,000
    // of wages and £200 of interest. The allowance covers £12,570 of wages; the other £3,430 cuts
    // the £5,000 starting rate to £1,570, so the £200 of interest is not taxed. The wages bear
    // £3,430 × 20% = £686, so the interest adds nothing to the tax.
    let wages = tax_one("eng", &[(Character::Earnings, 16_000.0)]).unwrap().total;
    let both = tax_one("eng", &[(Character::Earnings, 16_000.0), (Character::Interest, 200.0)]).unwrap().total;
    close(wages, 686.0);
    close(both, wages);
}

#[test]
fn gov_uk_savings_allowance_example_taxes_three_hundred_pounds_at_twenty_percent() {
    // Same page [S69]: a basic-rate taxpayer with £1,300 of interest pays nothing on the first
    // £1,000 and 20% on £300: £60. The page gives no wages; £30,000 is chosen here. With it the
    // starting rate is used up (£17,430 of other taxable income is above £5,000) and taxable
    // income £18,730 stays basic rate. Wages:
    // £17,430 × 20% = £3,486; total £3,546.
    let wages = tax_one("eng", &[(Character::Earnings, 30_000.0)]).unwrap().total;
    let both = tax_one("eng", &[(Character::Earnings, 30_000.0), (Character::Interest, 1_300.0)]).unwrap().total;
    close(wages, 3_486.0);
    close(both - wages, 60.0);
}

#[test]
fn gov_uk_dividend_example_for_2026_27() {
    // gov.uk, "Tax on dividends: how dividends are taxed",
    // https://www.gov.uk/tax-on-dividends/how-dividends-are-taxed [uk.md S68], 2026 to 2027: £29,570
    // of wages and £3,000 of dividends. Taxable income £20,000, all basic rate: 20% on £17,000 of
    // wages, £3,400; nothing on £500 of dividends (the allowance); 10.75% on £2,500, £268.75. Total
    // £3,668.75.
    close(tax_one("eng", &[(Character::Earnings, 29_570.0), (Character::Dividends, 3_000.0)]).unwrap().total, 3_668.75);
}

#[test]
fn a_scottish_taxpayer_s_savings_and_dividends_use_the_uk_bands_appendix_e_case_3() {
    // A case chosen for docs/07 Appendix E case 3, which gives no figures: the inputs are ours and
    // the expected value is the arithmetic shown. uk.md §2.9 (ITA 2007 s.11A, s.12B(8)(a)(iv),
    // s.16). £45,000 of earnings, £2,000 of interest, £3,000 of dividends, a Scottish taxpayer.
    // Earnings: taxable £32,430 at Scottish rates. £3,967 × 19% = £753.73; £12,989 × 20% =
    // £2,597.80; £14,136 × 21% = £2,968.56; £1,338 × 42% = £561.96. £6,882.05.
    // Savings sit at £32,430–£34,430 of taxable income, past the £5,000 starting rate. Total taxable
    // income is £37,430, within the UK basic rate limit, so as if not Scottish none of it is at the
    // higher rate: the savings allowance is £1,000, though £1,338 of earnings pays the Scottish 42%.
    // £1,000 at 0% and £1,000 at 20%, £200.
    // Dividends at £34,430–£37,430: £500 at 0% and £2,500 × 10.75% = £268.75.
    // Total £6,882.05 + £200 + £268.75 = £7,350.80.
    let parts = [(Character::Earnings, 45_000.0), (Character::Interest, 2_000.0), (Character::Dividends, 3_000.0)];
    close(tax_one("sct", &parts).unwrap().total, 7_350.80);

    // £1,000 more of dividends takes taxable income to £38,430, past the UK basic rate limit, so the
    // savings allowance halves to £500 (s.12B(3)). Savings: £500 at 0%, £1,500 × 20% = £300.
    // Dividends at £34,430–£38,430: £500 at 0%; £34,930 to £37,700 is £2,770 × 10.75% = £297.775;
    // £730 × 35.75% = £260.975. Total £6,882.05 + £300 + £297.775 + £260.975 = £7,740.80.
    let parts = [(Character::Earnings, 45_000.0), (Character::Interest, 2_000.0), (Character::Dividends, 4_000.0)];
    close(tax_one("sct", &parts).unwrap().total, 7_740.80);
}

#[test]
fn the_taper_in_scotland_s_advanced_band_costs_one_and_a_half_times_forty_five_percent() {
    // ITA 2007 s.35(2)–(3) [uk.md S12]; Scottish bands [S29]. £120,000 of earnings: the allowance
    // falls by (£120,000 − £100,000)/2 = £10,000, to £2,570. Taxable £117,430: £753.73 + £2,597.80
    // + £2,968.56; higher £31,338 × 42% = £13,161.96; advanced (£117,430 − £62,430) £55,000 × 45% =
    // £24,750. Total £44,232.05. Each further pound costs 45% and removes 50p of allowance, taxed at
    // 45%: 67.5% (uk.md §2.5).
    let result = tax_one("sct", &[(Character::Earnings, 120_000.0)]).unwrap();
    close(result.total, 44_232.05);
    close(result.margins.get("a").map(|m| m.marginal_rate).unwrap(), 0.675);
}

#[test]
fn an_additional_rate_taxpayer_has_no_savings_allowance() {
    // ITA 2007 s.12B(4) [uk.md S6]; s.35 [S12]. £150,000 of earnings: no allowance (past £125,140).
    // £37,700 × 20% = £7,540; (£125,140 − £37,700) £87,440 × 40% = £34,976; £24,860 × 45% =
    // £11,187. £53,703. £1,000 of interest sits above it, all additional rate, with no savings
    // allowance and no starting rate: £1,000 × 45% = £450, so £54,153.
    close(tax_one("eng", &[(Character::Earnings, 150_000.0)]).unwrap().total, 53_703.0);
    close(tax_one("eng", &[(Character::Earnings, 150_000.0), (Character::Interest, 1_000.0)]).unwrap().total, 54_153.0);
}

#[test]
fn marriage_allowance_is_refused_when_nil_rate_dividends_would_be_upper_rate() {
    // ITA 2007 s.55B(2)(ba), https://www.legislation.gov.uk/ukpga/2007/3/section/55B: a receiver
    // liable at the dividend nil rate must not be one who, without s.13A, would be liable at the
    // dividend upper rate. "a" (the giver) has an £8,000 pension and pays nothing either way.
    let r = rules("eng", &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
    let r = r.as_ref();
    let couple = |earnings: f64| {
        let parts = income(&[
            ("a", Character::PensionTaxable, 8_000.0),
            ("b", Character::Earnings, earnings),
            ("b", Character::Dividends, 500.0),
        ]);
        let state = r.initial_state();
        let alive = ids(&["a", "b"]);
        let c = ctx("eng", &alive, &state, 1.0);
        let total = r.tax(&c, &parts).total;
        let refused =
            r.end_period(&c, &[], &parts).warnings.iter().any(|w| w.code == "uk.marriage_allowance_not_applied");
        (total, refused)
    };
    // "b" earns £49,770: taxable earnings £37,200, dividends at £37,200–£37,700, all within the basic
    // rate limit. Eligible: £37,200 × 20% = £7,440, less £1,260 × 20% = £252, so £7,188.
    let (total, refused) = couple(49_770.0);
    close(total, 7_188.0);
    assert!(!refused);
    // "b" earns £50,000: taxable earnings £37,430, dividends at £37,430–£37,930. All £500 is at the
    // nil rate, but £230 of it would be at the upper rate without s.13A, so no transfer: £37,430 ×
    // 20% = £7,486.
    let (total, refused) = couple(50_000.0);
    close(total, 7_486.0);
    assert!(refused);
}

#[test]
fn a_giver_a_pound_over_the_allowance_is_told_by_how_much() {
    // #78, from the re-review of #107. uk.md §16.3, §9 Q29b: the pack checks gov.uk's condition that
    // the giver's income is below the personal allowance [S121,
    // https://www.gov.uk/marriage-allowance]. A giver with £12,571 is £1 over £12,570, so there is no
    // transfer, the giver pays £1 × 20% = £0.20 and the receiver's £3,486 is not reduced.
    let r = rules("eng", &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
    let state = r.initial_state();
    let alive = ids(&["a", "b"]);
    let c = ctx("eng", &alive, &state, 1.0);
    let parts = income(&[("a", Character::PensionTaxable, 12_571.0), ("b", Character::Earnings, 30_000.0)]);
    close(r.tax(&c, &parts).total, 3_486.20);
    let end = r.end_period(&c, &[], &parts);
    let warning = end.warnings.iter().find(|w| w.code == "uk.marriage_allowance_not_applied").unwrap();
    assert_eq!(warning.person.as_deref(), Some("a"));
    assert_eq!(warning.data["reason"], json!("giver_income_above_allowance"));
    close(warning.data["over_by"].as_f64().unwrap(), 1.0);
}

/// Rules for "a", aged 66, with a relief-at-source workplace pension "dc".
fn with_ras_pension() -> Result<(Box<dyn Rules>, Value), Vec<Issue>> {
    let uk = UkPack::new();
    let facts = json!({ "relief": "relief_at_source" });
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account(
        "dc",
        "a",
        "uk.dc_workplace",
        Role::PreTaxPension,
        facts.clone(),
        json!({ "access_method": "drawdown" }),
    ));
    uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02)).map(|r| (r, facts))
}

/// Pays `employee` (gross) and `employer` into "dc" over 2026/27 and returns the result and state.
fn pay_in(
    r: &dyn Rules,
    facts: &Value,
    earnings: f64,
    employee: f64,
    employer: f64,
) -> (ContributionResult, PackState) {
    let mut state = r.initial_state();
    let (id, owner, kind, pack) =
        ("dc".to_owned(), "a".to_owned(), "uk.dc_workplace".to_owned(), PackData(facts.clone()));
    let view = AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance: 0.0,
        cost_basis: None,
        pack: &pack,
    };
    let request = ContributionRequest {
        account: id.clone(),
        employee,
        employer,
        months: (YearMonth { year: 2026, month: 4 }, YearMonth { year: 2027, month: 3 }),
    };
    let alive = ids(&["a"]);
    let pay = income(&[("a", Character::Earnings, earnings)]);
    let mut results = r.contribute(&ctx("eng", &alive, &state, 1.0), &pay, &[view], &[request]);
    let result = results.remove(0);
    r.apply(&mut state, &result.effects);
    (result, state)
}

#[test]
fn the_annual_allowance_taper_needs_threshold_income_over_200_000_after_relief_at_source() {
    // FA 2004 s.228ZA, https://www.legislation.gov.uk/ukpga/2004/12/section/228ZA [uk.md S112]:
    // high income needs adjusted income over £260,000 and threshold income over £260,000 − £60,000
    // = £200,000 (s.228ZA(3)). Threshold income is net income less the gross relief-at-source
    // contributions (s.228ZA(5)(c)). Adjusted income is net income plus the pension input amount
    // less the member's own contributions (s.228ZA(4)(d)), so the employer's stay in it.
    let (r, facts) = with_ras_pension().unwrap();
    let r = r.as_ref();
    let year_end = |employee: f64, employer: f64| {
        let (_, state) = pay_in(r, &facts, 215_000.0, employee, employer);
        let alive = ids(&["a"]);
        let pay = income(&[("a", Character::Earnings, 215_000.0)]);
        let warnings = r.end_period(&ctx("eng", &alive, &state, 1.0), &[], &pay).warnings;
        warnings.iter().find(|w| w.code == "uk.annual_allowance_exceeded").map(|w| w.data.clone())
    };
    // Pay £215,000, £20,000 gross from the member at source and £60,000 from the employer.
    // Threshold income £215,000 − £20,000 = £195,000: not high income, though adjusted income is
    // £215,000 + £80,000 − £20,000 = £275,000. Allowance £60,000; inputs £80,000, £20,000 over.
    let found = year_end(20_000.0, 60_000.0).unwrap();
    close(found["allowance"].as_f64().unwrap(), 60_000.0);
    close(found["over_by"].as_f64().unwrap(), 20_000.0);
    // The same £80,000 all from the employer: threshold income £215,000, adjusted £295,000. The
    // allowance falls by (£295,000 − £260,000)/2 = £17,500, to £42,500: £37,500 over.
    let found = year_end(0.0, 80_000.0).unwrap();
    close(found["allowance"].as_f64().unwrap(), 42_500.0);
    close(found["over_by"].as_f64().unwrap(), 37_500.0);
}

#[test]
fn nine_weeks_of_deferral_give_exactly_one_percent() {
    // Pensions Act 2014 s.17(2)–(3), https://www.legislation.gov.uk/ukpga/2014/19/section/17, and
    // SI 2015/173 reg 10 [uk.md S78, S79]: an increment of 1/9 of 1% per whole week, but none if
    // the increase would be less than 1%. Nine weeks give 9/900 = 1%, which is not less than 1%, so
    // it is paid. Born 26 July 1961: State Pension age 26 July 2028 (uk.md §11.2). A claim in
    // October 2028 counts whole weeks to 1 October (§9 Q22): 6 + 31 + 30 = 67 days, 9 weeks.
    // Increment £241.30 × 1% × 52 = £125.476 a year.
    let mut p = plan(Some("eng"), vec![person("a", date(1961, 7, 26))]);
    p.entitlements.push(entitlement(
        "sp",
        "a",
        "uk.state_pension",
        json!({ "basis": "forecast", "weekly_forecast": 241.30 }),
        json!({ "claim": YearMonth { year: 2028, month: 10 }, "uprating": "none" }),
    ));
    let out = prepared(&p).unwrap().entitlement_streams();
    let extra = out.streams.iter().find(|s| s.id == "sp.deferral").unwrap();
    close(extra.annual_amount, 125.476);
    assert_eq!(extra.start, StreamBoundary::Date(YearMonth { year: 2028, month: 10 }));
}

/// Findings D1–D4 of part 1, resolved on `main` and checked again in part 2 (#78). Each test was
/// written by the fix PR from the Verifier's arithmetic in `docs/verifier/uk-2026.md` and has moved
/// here unchanged from its topic's module, whose helpers it still uses.
mod resolved {
    use retirecraft_core::model::account::Role;
    use retirecraft_core::model::policy::Escalation;
    use retirecraft_core::model::price_level::PriceLevel;
    use retirecraft_core::model::stream::GrowthRule;
    use retirecraft_core::{Character, Jurisdiction, YearMonth};
    use retirecraft_juris_uk::UkPack;
    use serde_json::json;

    use crate::figures::{STATUTORY, priced};
    use crate::fixture::{account, date, entitlement, figures, person, plan, prepared};
    use crate::income_tax::close;
    use crate::pensions::{View, buy, codes, contribute, ctx, income, pension, rules_buying_from, rules_for, uk, ym};
    use crate::state_pension::{FULL, born_july_1961, output, stream, with_state_pension};

    #[test]
    fn in_the_year_of_75_relief_reaches_the_whole_year_s_earnings() {
        // FA 2004 s.188(3)(a): no relief on contributions paid after reaching 75 (a test of the payment
        // date). s.190(1): the limit is the year's relevant UK earnings, with no apportionment by age
        // (PTM044100 has none). UK Verifier D1 (docs/verifier/uk-2026.md, #78, #172): born 15 October
        // 1951, 75 in October 2026, £20,000 of earnings. £12,000 gross taken as paid in April to
        // September is all within £20,000, so all is relieved and costs £12,000 × 80% = £9,600 at
        // source, with no warning. The most offered is the whole £20,000, not £20,000 × 6/12.
        let born = date(1951, 10, 15);
        let r = rules_for(born, json!({}), vec![pension("dc", "uk.sipp", json!({}), "drawdown")]).unwrap();
        let alive = vec!["a".to_owned()];
        let sipp = View::new("dc", "uk.sipp", 0.0, json!({}));
        let mut state = r.initial_state();
        let pay = income(&[(Character::Earnings, 20_000.0)]);
        let most =
            r.contribution_maximum(&ctx(2026, &alive, &state), &pay, &sipp.view(), (ym(2026, 4), ym(2027, 3))).unwrap();
        close(most, 20_000.0);
        let paid = contribute(r.as_ref(), &mut state.clone(), 2026, &sipp, 20_000.0, 12_000.0, 0.0);
        close(paid.cost_to_member, 9_600.0);
        assert!(paid.warnings.is_empty(), "{:?}", codes(&paid.warnings));
        // Above the whole year's earnings the excess is over the limit, not after 75.
        let more = contribute(r.as_ref(), &mut state, 2026, &sipp, 20_000.0, 25_000.0, 0.0);
        assert!(codes(&more.warnings).contains(&"uk.relief_limit_exceeded"));
        assert!(!codes(&more.warnings).contains(&"uk.no_relief_after_75"));
    }

    #[test]
    fn a_deferral_increment_is_worked_out_on_the_protected_payment_too() {
        // The UK Verifier's D2 (docs/verifier/uk-2026.md, #173), whose arithmetic is the expected value
        // (R21). Pensions Act 2014 s.17(4) [S78] takes the increment on "the weekly rate of the state
        // pension", which for a pre-2016 record is the transitional rate, s.5(1) and Sch 2 para 4(4)
        // [S130]: the full rate plus the excess, the protected payment. Full rate £241.30 plus £20:
        // £261.30 a week, 52 weeks deferred (born 2 July 1961, claim July 2029): 52/900 × £261.30 × 52
        // = £785.06 a year of increments, a year in all of £261.30 × 52 × (1 + 52/900) = £14,372.66,
        // against £14,312.57 with the increment on the full rate alone.
        let facts = json!({ "basis": "forecast", "weekly_forecast": FULL, "protected_payment": 20.0 });
        let p =
            with_state_pension(born_july_1961(), facts.clone(), json!({ "claim": ym(2029, 7), "uprating": "none" }));
        let out = output(&p).unwrap();
        // The pack always rises the protected payment by prices (Sch 2 para 4(3); uk.md §11.1), even with
        // the full rate not uprated, so by the claim it is £20 × the growth to then. The increment is on
        // that: 52/900 of £241.30 plus the protected payment so uprated, times 52.
        let years = YearMonth { year: 2026, month: 4 }.months_until(ym(2029, 7)) as f64 / 12.0;
        let at_claim = 1.02_f64.powf(years);
        let increment = stream(&out, "sp.deferral").unwrap();
        close(increment.annual_amount, 52.0 / 900.0 * (FULL + 20.0 * at_claim) * 52.0);

        // s.17(4) takes the rate "immediately before the end of that period": with uprating on, the
        // full rate and the protected payment (Sch 2 para 4(3)) each as they stand at the claim. Both
        // rise by prices here, so the increments are 52/900 of the two together on the same growth.
        let p = with_state_pension(born_july_1961(), facts, json!({ "claim": ym(2029, 7), "uprating": "prices" }));
        let out = output(&p).unwrap();
        let (base, protected) = (stream(&out, "sp").unwrap(), stream(&out, "sp.protected").unwrap());
        // Both rise with prices. The full rate's is floored at zero (uk.md §23.3), which the plan's
        // 2% a year never reaches, so here the two rise alike.
        assert_eq!(base.growth, GrowthRule::Inflation { floor: Some(0.0), cap: None });
        assert_eq!(protected.growth, GrowthRule::Inflation { floor: None, cap: None });
        let increment = stream(&out, "sp.deferral").unwrap();
        close(increment.annual_amount, 52.0 / 900.0 * (base.annual_amount + protected.annual_amount) * at_claim);
    }

    #[test]
    fn d2_with_no_price_growth_the_year_is_fourteen_thousand_three_hundred_and_seventy_two_pounds_sixty_six() {
        // Part 1's D2 figure, checked again at zero growth, where nothing is uprated between now and
        // the claim. Pensions Act 2014 s.17(4) and Sch 2 para 4 [uk.md S78, S130]: the increment is on
        // the full rate and the protected payment together. £261.30 a week, 52 weeks deferred (born 2
        // July 1961, claim July 2029): £261.30 × 52 × (1 + 52/900) = £13,587.60 + £785.06 =
        // £14,372.66 a year, against £14,312.57 with the increment on £241.30 alone.
        let mut p = plan(Some("eng"), vec![person("a", born_july_1961())]);
        p.entitlements.push(entitlement(
            "sp",
            "a",
            "uk.state_pension",
            json!({ "basis": "forecast", "weekly_forecast": FULL, "protected_payment": 20.0 }),
            json!({ "claim": ym(2029, 7), "uprating": "none" }),
        ));
        let uk = UkPack::new();
        let out = uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.0)).unwrap().entitlement_streams();
        let year: f64 = out.streams.iter().map(|s| s.annual_amount).sum();
        close(year, 261.30 * 52.0 * (1.0 + 52.0 / 900.0));
        assert!((year - 14_372.66).abs() < 0.005, "{year}");
    }

    #[test]
    fn after_a_fall_the_next_rise_steps_from_the_unchanged_amount() {
        // The Verifier's arithmetic (D3, "a fall, then a rise"): prices -2% in 2031/32 then +3% in
        // 2032/33. PA £12,570 + £377.10 rounded up to £380 = £12,950 (a clamp at the peak price level
        // would give £12,690); basic rate limit £37,700 x 1.03 = £38,831 up to £38,900; starting rate
        // limit £5,000 x 1.03 = £5,150.
        let b = priced(|y| {
            if y == 2031 {
                0.98
            } else if y == 2032 {
                1.03
            } else {
                1.0
            }
        });
        for id in STATUTORY {
            assert_eq!(b.get(2031, id), b.get(2030, id), "{id}");
        }
        assert_eq!(b.get(2032, "personal_allowance"), Some(12_950.0));
        assert_eq!(b.get(2032, "basic_rate_limit"), Some(38_900.0));
        assert_eq!(b.get(2032, "savings_starting_rate_limit"), Some(5_150.0));
    }

    #[test]
    fn a_price_linked_annuity_triggers_the_mpaa_only_if_it_can_fall_by_more_than_rpi() {
        // §3.6 (#175): FA 2004 s.227G(7)–(8) makes buying a lifetime annuity within Sch 28 para 3(1A)
        // a trigger when its contract allows decreases other than those allowed by regulations under
        // para 3(1)(d). SI 2006/568 reg 2(2)(a) allows variation in line with, or by a percentage not
        // exceeding, the change in the retail prices index; CPI is not named, and SI 2011/1751 reg 10
        // amends only reg 2(4). So: an annuity linked to CPI with no floor can fall by more than RPI
        // and triggers; one linked to RPI, or capped within its fall, does not; and one with a 0%
        // floor never decreases (para 3(1)(d), "cannot decrease") and does not.
        for (fall, triggers) in [("beyond_rpi", true), ("within_rpi", false), ("never", false)] {
            let dc = account(
                "dc",
                "a",
                "uk.sipp",
                Role::PreTaxPension,
                json!({}),
                json!({ "access_method": "drawdown", "annuity_fall": fall }),
            );
            let r = rules_buying_from(json!({}), Escalation::Inflation, dc).unwrap();
            let mut state = r.initial_state();
            let pot = View::new("dc", "uk.sipp", 100_000.0, json!({}));
            buy(r.as_ref(), &mut state, &pot, Escalation::Inflation, 100_000.0, true).unwrap();
            assert_eq!(uk(&state).unwrap().mpaa_triggered.contains_key("a"), triggers, "{fall}");
        }
    }

    #[test]
    fn a_bridging_pension_counts_in_the_pension_that_sets_the_largest_lump_sum() {
        // D6. FA 2004 Sch 29 para 2C(2),
        // https://www.legislation.gov.uk/ukpga/2004/12/schedule/29/part/1/crossheading/pension-commencement-lump-sum:
        // applicable amount (A + 20C)/4, where C is the pension payable in the 12 months from
        // entitlement at the rate on that day; PTM063240: "the actual post-commutation pension". A
        // bridging pension paid from that day is part of it. £30,000 commuted at 15, £8,000 bridging:
        // A ≤ (A + 20 × (£30,000 − A/15 + £8,000))/4, so A = 20 × 15 × £38,000 / 65 = £175,384.62,
        // and the main pension left is £30,000 − A/15 = £18,307.69.
        let mut p = plan(Some("eng"), vec![person("a", date(1966, 4, 10))]);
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
        let out = prepared(&p).unwrap().entitlement_streams();
        let lump = 20.0 * 15.0 * 38_000.0 / 65.0;
        close(out.lumps.first().unwrap().1.amount, lump);
        close(out.streams.iter().find(|s| s.id == "db").unwrap().annual_amount, 30_000.0 - lump / 15.0);
    }
}
