//! UK income tax (uk.md §2, §5.2, §16.3) through the pack's `tax` hook.
//!
//! R21: no expected value here comes from the code. Each is worked by hand in the test's comments,
//! step by step, from the 2026/27 figures and rules in uk.md: the personal allowance £12,570 and its
//! taper above £100,000 of adjusted net income, rounded up to a whole pound (§2.5); the basic rate
//! limit £37,700 and higher rate limit £125,140, at 20%, 40% and 45% (§2.6); the Scottish limits on
//! taxable income £3,967, £16,956, £31,092, £62,430 and £125,140, at 19%, 20%, 21%, 42%, 45% and 48%
//! (§2.7); the starting rate for savings 0% on up to £5,000, the savings allowance £1,000 or £500,
//! the dividend allowance £500 and the dividend rates 10.75% and 35.75% (§2.6, §2.8); relief at
//! source extending the limits (§5.2, §9 Q5); and Marriage Allowance (§16.3, §9 Q29).

use retirecraft_core::model::account::Role;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{
    AccountView, Character, ContributionRequest, IncomeBreakdown, Issue, Jurisdiction, PackData, PackState, PeriodCtx,
    PersonId, Rules, TaxResult, YearMonth,
};
use retirecraft_juris_uk::UkPack;
use serde_json::{Value, json};

use crate::fixture::{date, figures, person, plan};

const TOLERANCE: f64 = 1e-6;

fn rules(region: &str, people: &[&str], pack: Value) -> Result<Box<dyn Rules>, Vec<Issue>> {
    let uk = UkPack::new();
    let mut p = plan(Some(region), people.iter().map(|id| person(id, date(1960, 5, 15))).collect());
    p.pack = PackData(pack);
    uk.prepare(&p, &figures(&uk), &PriceLevel::Constant(0.02))
}

/// The context of the whole tax year 2026/27, or the share `fraction` of it.
fn ctx<'a>(region: &'a str, alive: &'a [PersonId], state: &'a PackState, fraction: f64) -> PeriodCtx<'a> {
    PeriodCtx {
        period: 0,
        tax_year: 2026,
        start: YearMonth { year: 2026, month: 4 },
        end: YearMonth { year: 2027, month: 4 },
        fraction,
        region: Some(region),
        alive,
        state,
    }
}

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut out = IncomeBreakdown::default();
    for (who, character, amount) in parts {
        *out.by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_insert(0.0) += amount;
    }
    out
}

fn ids(people: &[&str]) -> Vec<PersonId> {
    people.iter().map(|p| (*p).to_owned()).collect()
}

/// The tax on `parts` for the people given, in `region`, for the whole of 2026/27.
fn tax_of(r: &dyn Rules, region: &str, people: &[&str], parts: &[(&str, Character, f64)]) -> TaxResult {
    let state = r.initial_state();
    let alive = ids(people);
    r.tax(&ctx(region, &alive, &state, 1.0), &income(parts))
}

/// The tax on one person "a"'s income.
fn one(r: &dyn Rules, region: &str, parts: &[(Character, f64)]) -> TaxResult {
    let parts: Vec<_> = parts.iter().map(|(c, a)| ("a", c.clone(), *a)).collect();
    tax_of(r, region, &["a"], &parts)
}

/// Rules for one person "a" in each region.
fn single(region: &str) -> Result<Box<dyn Rules>, Vec<Issue>> {
    rules(region, &["a"], json!({}))
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < TOLERANCE, "{actual} is not {expected}");
}

fn line(result: &TaxResult, who: &str, label: &str) -> Option<(f64, f64)> {
    result.lines.iter().find(|l| l.person.as_deref() == Some(who) && l.label_key == label).map(|l| (l.base, l.amount))
}

#[test]
fn a_basic_rate_earner_pays_twenty_percent_above_the_personal_allowance() {
    // £30,000 of earnings: taxable £30,000 − £12,570 = £17,430, all within the basic rate limit
    // of £37,700; £17,430 × 20% = £3,486.
    let result = one(single("eng").unwrap().as_ref(), "eng", &[(Character::Earnings, 30_000.0)]);
    close(result.total, 3_486.0);
    assert_eq!(line(&result, "a", "Personal allowance"), Some((12_570.0, 0.0)));
    assert_eq!(line(&result, "a", "Basic rate"), Some((17_430.0, 3_486.0)));
    let margin = result.margins.get("a").copied().unwrap();
    close(margin.marginal_rate, 0.20);
    // The higher rate starts at £12,570 + £37,700 = £50,270 of income: £20,270 more.
    close(margin.next_threshold.unwrap(), 20_270.0);
}

#[test]
fn the_personal_allowance_tapers_above_the_income_limit_and_rounds_up() {
    // £110,000: the allowance falls by half of £10,000, to £7,570 (s.35(2)). Taxable £102,430:
    // £37,700 × 20% = £7,540, and £64,730 × 40% = £25,892; £33,432 in all.
    let result = one(single("eng").unwrap().as_ref(), "eng", &[(Character::Earnings, 110_000.0)]);
    close(result.total, 33_432.0);
    assert_eq!(line(&result, "a", "Personal allowance"), Some((7_570.0, 0.0)));
    assert_eq!(line(&result, "a", "Personal allowance withdrawn above the income limit"), Some((5_000.0, 0.0)));
    // In the taper each pound costs 40% plus 40% of the 50p of allowance it removes: 60%, until the
    // allowance is gone at £100,000 + 2 × £12,570 = £125,140, £15,140 more.
    let margin = result.margins.get("a").copied().unwrap();
    close(margin.marginal_rate, 0.60);
    close(margin.next_threshold.unwrap(), 15_140.0);

    // £110,001: half the excess is £5,000.50, so the allowance is £7,569.50, rounded up to £7,570
    // (s.35(3)). Taxable £102,431: £7,540 + £64,731 × 40% = £25,892.40; £33,432.40.
    close(one(single("eng").unwrap().as_ref(), "eng", &[(Character::Earnings, 110_001.0)]).total, 33_432.40);
}

#[test]
fn a_scottish_taxpayer_pays_scottish_rates_on_earnings() {
    // £50,000: taxable £37,430. Starter £3,967 × 19% = £753.73; basic (£16,956 − £3,967) £12,989 ×
    // 20% = £2,597.80; intermediate (£31,092 − £16,956) £14,136 × 21% = £2,968.56; higher (£37,430
    // − £31,092) £6,338 × 42% = £2,661.96. £8,982.05 in all.
    let result = one(single("sct").unwrap().as_ref(), "sct", &[(Character::Earnings, 50_000.0)]);
    close(result.total, 8_982.05);
    assert_eq!(line(&result, "a", "Intermediate rate (Scotland)").map(|(b, _)| b), Some(14_136.0));
    close(result.margins.get("a").unwrap().marginal_rate, 0.42);
}

#[test]
fn savings_use_the_starting_rate_then_the_savings_allowance() {
    // A £14,000 pension and £6,000 of interest. The allowance goes against the pension first
    // (§9 Q12): taxable NSND £1,430, at 20% £286. Savings sit above it from £1,430: the starting
    // rate covers them up to £5,000 of taxable income, £3,570 at 0%. Taxable income is £7,430, below
    // the basic rate limit, so the savings allowance is £1,000 at 0%. The last £1,430 at 20% is
    // £286. £572 in all.
    let result = one(
        single("eng").unwrap().as_ref(),
        "eng",
        &[(Character::PensionTaxable, 14_000.0), (Character::Interest, 6_000.0)],
    );
    close(result.total, 572.0);
    assert_eq!(line(&result, "a", "Starting rate for savings"), Some((3_570.0, 0.0)));
    assert_eq!(line(&result, "a", "Personal savings allowance"), Some((1_000.0, 0.0)));
    assert_eq!(line(&result, "a", "Savings basic rate"), Some((1_430.0, 286.0)));
}

#[test]
fn a_higher_rate_taxpayer_has_half_the_savings_allowance_and_is_warned_of_the_cliff() {
    // £49,000 of earnings and £2,000 of interest: taxable NSND £36,430 at 20%, £7,286. Taxable
    // income £38,430 passes the £37,700 limit, so the savings allowance is £500 (s.12B(3)),
    // £36,430 to £36,930. Then £770 at 20%, £154, up to the limit, and £730 at 40%, £292. £7,732.
    let r = single("eng").unwrap();
    let state = r.initial_state();
    let alive = ids(&["a"]);
    let c = ctx("eng", &alive, &state, 1.0);
    let parts = income(&[("a", Character::Earnings, 49_000.0), ("a", Character::Interest, 2_000.0)]);
    close(r.tax(&c, &parts).total, 7_732.0);
    let end = r.end_period(&c, &[], &parts);
    let warning = end.warnings.iter().find(|w| w.code == "uk.savings_allowance_reduced").unwrap();
    assert_eq!(warning.person.as_deref(), Some("a"));
    // It names by how much income crossed the limit: £38,430 − £37,700.
    assert_eq!(warning.data["over_by"], json!(730.0));
}

#[test]
fn dividends_straddling_the_basic_rate_limit_pay_both_dividend_rates() {
    // £45,000 of earnings and £10,000 of dividends: taxable NSND £32,430 at 20%, £6,486. Dividends
    // run from £32,430 to £42,430 of taxable income. The first £500 is at the nil rate and still
    // uses band (§9 Q6), to £32,930. Then £4,770 at 10.75%, £512.775, to the £37,700 limit, and
    // £4,730 at 35.75%, £1,690.975. £8,689.75 in all.
    let result = one(
        single("eng").unwrap().as_ref(),
        "eng",
        &[(Character::Earnings, 45_000.0), (Character::Dividends, 10_000.0)],
    );
    close(result.total, 8_689.75);
    assert_eq!(line(&result, "a", "Dividend allowance"), Some((500.0, 0.0)));
    let (base, _) = line(&result, "a", "Dividend upper rate").unwrap();
    close(base, 4_730.0);
    // The next pound of pension is taxed at 20% and pushes a pound of dividends across the limit,
    // from 10.75% to 35.75%: 20% + 25% = 45%.
    close(result.margins.get("a").unwrap().marginal_rate, 0.45);
}

/// Records `gross` paid by `who` to a relief-at-source SIPP, through the pack's own `contribute`
/// and `apply`, as the core does (docs/07 §6.1).
fn after_ras(r: &dyn Rules, region: &str, who: &str, gross: f64) -> PackState {
    let mut state = r.initial_state();
    let alive = ids(&[who]);
    let (id, owner, kind) = ("sipp".to_owned(), who.to_owned(), "uk.sipp".to_owned());
    let pack = PackData::default();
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
        employee: gross,
        employer: 0.0,
        months: (YearMonth { year: 2026, month: 4 }, YearMonth { year: 2027, month: 3 }),
    };
    let results = r.contribute(&ctx(region, &alive, &state, 1.0), &IncomeBreakdown::default(), &[view], &[request]);
    for result in results {
        r.apply(&mut state, &result.effects);
    }
    state
}

#[test]
fn relief_at_source_extends_the_basic_rate_band_and_reduces_adjusted_net_income() {
    let tax = |region: &str, earnings: f64, gross: f64| {
        let r = single(region).unwrap();
        let state = after_ras(r.as_ref(), region, "a", gross);
        let alive = ids(&["a"]);
        r.tax(&ctx(region, &alive, &state, 1.0), &income(&[("a", Character::Earnings, earnings)])).total
    };
    // £60,000 with a £10,000 gross contribution: the basic rate limit becomes £47,700 (s.192(4)),
    // so all £47,430 of taxable income is at 20%: £9,486. Without it, £7,540 + £9,730 × 40% =
    // £11,432.
    close(tax("eng", 60_000.0, 10_000.0), 9_486.0);
    close(tax("eng", 60_000.0, 0.0), 11_432.0);
    // £105,000 with £10,000: adjusted net income £95,000 keeps the whole allowance (s.58). Taxable
    // £92,430: £47,700 × 20% = £9,540 and £44,730 × 40% = £17,892; £27,432.
    close(tax("eng", 105_000.0, 10_000.0), 27_432.0);
    // Scotland, £50,000 with £2,000 (s.192(4A)): the Scottish basic rate limit, where the
    // intermediate rate starts, and every limit above it rise by £2,000. Starter £3,967 × 19% =
    // £753.73; basic £3,967 to £18,956, £14,989 × 20% = £2,997.80; intermediate £18,956 to £33,092,
    // £14,136 × 21% = £2,968.56; higher £33,092 to £37,430, £4,338 × 42% = £1,821.96. £8,542.05 in
    // all: £440 less than without, £2,000 × (1% + 21%).
    close(tax("sct", 50_000.0, 2_000.0), 8_542.05);
}

#[test]
fn marriage_allowance_moves_a_tenth_of_the_allowance_to_a_basic_rate_partner() {
    let r = rules("eng", &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
    let r = r.as_ref();
    // "a" has a £8,000 pension, below the allowance; "b" earns £30,000, a basic-rate taxpayer. The
    // transferable amount is 10% of £12,570, £1,257, rounded up to £1,260 (s.55B(5)). "a"'s
    // allowance falls to £11,310, still above their income: no tax. "b"'s £3,486 (as for the
    // basic-rate earner) is reduced by £1,260 × 20% = £252, to £3,234.
    let result = tax_of(
        r,
        "eng",
        &["a", "b"],
        &[("a", Character::PensionTaxable, 8_000.0), ("b", Character::Earnings, 30_000.0)],
    );
    close(result.total, 3_234.0);
    assert_eq!(line(&result, "a", "Marriage Allowance transferred to partner"), Some((1_260.0, 0.0)));
    assert_eq!(line(&result, "b", "Marriage Allowance tax reduction"), Some((1_260.0, -252.0)));

    // "a" with £12,000: taxable £12,000 − £11,310 = £690 at 20%, £138; with "b"'s £3,234, £3,372.
    let result = tax_of(
        r,
        "eng",
        &["a", "b"],
        &[("a", Character::PensionTaxable, 12_000.0), ("b", Character::Earnings, 30_000.0)],
    );
    close(result.total, 3_372.0);

    // The reduction is limited to the tax due (§9 Q29c): "b" earning £13,000 owes £430 × 20% =
    // £86, so the reduction is £86 and the total nil.
    let result = tax_of(
        r,
        "eng",
        &["a", "b"],
        &[("a", Character::PensionTaxable, 8_000.0), ("b", Character::Earnings, 13_000.0)],
    );
    close(result.total, 0.0);
}

#[test]
fn marriage_allowance_does_not_apply_to_a_higher_rate_partner_and_says_so() {
    let r = rules("eng", &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
    let state = r.initial_state();
    let alive = ids(&["a", "b"]);
    let c = ctx("eng", &alive, &state, 1.0);
    // "b" earns £60,000, taxable £47,430: £9,730 above the basic rate limit, so no transfer
    // (§16.3): "b" pays £11,432 as in the relief-at-source case, and "a" nothing.
    let parts = income(&[("a", Character::PensionTaxable, 8_000.0), ("b", Character::Earnings, 60_000.0)]);
    close(r.tax(&c, &parts).total, 11_432.0);
    let end = r.end_period(&c, &[], &parts);
    let warning = end.warnings.iter().find(|w| w.code == "uk.marriage_allowance_not_applied").unwrap();
    assert_eq!(warning.person.as_deref(), Some("b"));
    assert_eq!(warning.data["reason"], json!("receiver_above_basic_rate"));
    assert_eq!(warning.data["over_by"], json!(9_730.0));
}

#[test]
fn a_stub_period_scales_the_allowance_and_bands_by_its_share_of_the_year() {
    // Half a year (docs/07 §7.7): allowance £6,285 and basic rate limit £18,850. £15,000 of
    // earnings: taxable £8,715 at 20%, £1,743.
    let r = single("eng").unwrap();
    let state = r.initial_state();
    let alive = ids(&["a"]);
    let result = r.tax(&ctx("eng", &alive, &state, 0.5), &income(&[("a", Character::Earnings, 15_000.0)]));
    close(result.total, 1_743.0);
}

#[test]
fn each_extra_pound_in_the_taper_costs_sixty_pence_outside_scotland() {
    // The allowance is rounded up to a whole pound (s.35(3)), so a single pound costs 40p or 80p
    // in turn; every two pounds cost £1.20, and every thousand £600.
    for region in ["eng", "wls", "nir"] {
        let r = single(region).unwrap();
        let one = |parts: &[(Character, f64)]| one(r.as_ref(), region, parts);
        let mut x = 100_000.0;
        // The allowance is gone at £125,140 of income (§2.5).
        while x + 1_000.0 <= 125_140.0 {
            let now = one(&[(Character::Earnings, x)]).total;
            close(one(&[(Character::Earnings, x + 2.0)]).total - now, 1.20);
            close(one(&[(Character::Earnings, x + 1_000.0)]).total - now, 600.0);
            x += 1_234.0;
        }
    }
}

/// Mixes of income to run the relations over: pension with savings, dividends and rent, in
/// England and in Scotland.
fn grid() -> Vec<(&'static str, Vec<(Character, f64)>)> {
    let mut out = Vec::new();
    for region in ["eng", "sct"] {
        for other in [
            vec![],
            vec![(Character::Interest, 3_000.0)],
            vec![(Character::Dividends, 4_000.0)],
            vec![(Character::Interest, 1_200.0), (Character::Dividends, 800.0), (Character::Rental, 5_000.0)],
        ] {
            out.push((region, other));
        }
    }
    out
}

#[test]
fn tax_never_falls_as_income_rises() {
    for (region, other) in grid() {
        let r = single(region).unwrap();
        let mut last = 0.0;
        let mut x = 0.0;
        while x <= 200_000.0 {
            let mut parts = other.clone();
            parts.push((Character::PensionTaxable, x));
            let tax = one(r.as_ref(), region, &parts).total;
            assert!(tax >= 0.0);
            assert!(tax + 1e-9 >= last, "{region} {other:?}: tax falls at {x}: {last} to {tax}");
            last = tax;
            x += 97.0;
        }
    }
}

#[test]
fn the_margin_is_the_slope_of_the_tax_and_changes_at_the_next_threshold() {
    // docs/07 §6.2's invariants. The step is £2 so the rounding of the tapered allowance cancels.
    let step = 2.0;
    for (region, other) in grid() {
        let r = single(region).unwrap();
        let at = |x: f64| {
            let mut parts = other.clone();
            parts.push((Character::PensionTaxable, x));
            one(r.as_ref(), region, &parts)
        };
        let mut x = 0.0;
        while x <= 160_000.0 {
            let result = at(x);
            let margin = result.margins.get("a").copied().unwrap();
            if margin.next_threshold.is_none_or(|t| t > 2.0 * step) {
                let slope = (at(x + step).total - result.total) / step;
                assert!(
                    (slope - margin.marginal_rate).abs() < 1e-6,
                    "{region} {other:?} at {x}: slope {slope}, margin {margin:?}"
                );
            }
            if let Some(next) = margin.next_threshold.filter(|t| *t > 2.0 * step) {
                let before = at(x + next - step).margins.get("a").copied().unwrap();
                close(before.marginal_rate, margin.marginal_rate);
                let past = at(x + next + 1.0);
                let jump = past.total - result.total - margin.marginal_rate * (next + 1.0);
                let changed = (past.margins.get("a").unwrap().marginal_rate - margin.marginal_rate).abs() > 1e-9;
                assert!(changed || jump.abs() > 1e-6, "{region} {other:?} at {x}: nothing changes at {next}");
            }
            x += 1_000.0;
        }
    }
}

#[test]
fn gains_get_a_line_of_their_own_labelled_not_computed() {
    let result = one(
        single("eng").unwrap().as_ref(),
        "eng",
        &[(Character::Earnings, 30_000.0), (Character::RealisedGain, 5_000.0)],
    );
    close(result.total, 3_486.0);
    assert_eq!(line(&result, "a", "UK capital gains tax not computed yet"), Some((5_000.0, 0.0)));
}

#[test]
fn hostile_amounts_give_a_tax_never_a_panic() {
    // R9: the sweep of docs/07 §14.5 for the tax hook. Amounts near f64::MAX may overflow to an
    // infinite tax, but never to a negative or undefined one.
    let amounts = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e308, 1e308, -5.0, 0.0, 1e-300];
    for region in ["eng", "sct"] {
        let r = rules(region, &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
        for a in amounts {
            for b in amounts {
                let parts = [
                    ("a", Character::PensionTaxable, a),
                    ("a", Character::Interest, b),
                    ("b", Character::Dividends, a),
                    ("b", Character::Rental, b),
                ];
                let result = tax_of(r.as_ref(), region, &["a", "b"], &parts);
                assert!(result.total >= 0.0, "{a} {b}: {}", result.total);
            }
        }
    }
}

#[test]
fn marriage_allowance_is_not_applied_in_a_year_it_would_cost_the_couple_more() {
    // Orchestrator ruling on #107: the election applies only when it doesn't raise the couple's
    // tax. "a" has £12,000: with the transfer their allowance is £11,310, so they would pay £690 ×
    // 20% = £138. "b" earns £13,000 and owes £430 × 20% = £86, so the reduction is capped at £86
    // (§9 Q29c). The transfer would cost £138 − £86 = £52 more, so it is not applied: "a" pays
    // nothing on £12,000 and "b" pays £86.
    let r = rules("eng", &["a", "b"], json!({ "marriage_allowance_from": "a" })).unwrap();
    let state = r.initial_state();
    let alive = ids(&["a", "b"]);
    let c = ctx("eng", &alive, &state, 1.0);
    let parts = income(&[("a", Character::PensionTaxable, 12_000.0), ("b", Character::Earnings, 13_000.0)]);
    close(r.tax(&c, &parts).total, 86.0);
    let end = r.end_period(&c, &[], &parts);
    let warning = end.warnings.iter().find(|w| w.code == "uk.marriage_allowance_not_applied").unwrap();
    assert_eq!(warning.person.as_deref(), Some("a"));
    assert_eq!(warning.data["reason"], json!("would_cost_more"));
    close(warning.data["over_by"].as_f64().unwrap(), 52.0);

    // So the couple's tax never falls as the giver's income rises, whatever the receiver owes.
    for receiver in [12_800.0, 13_000.0, 13_500.0, 30_000.0] {
        let mut last = 0.0;
        let mut x = 10_000.0;
        while x <= 14_000.0 {
            let parts = income(&[("a", Character::PensionTaxable, x), ("b", Character::Earnings, receiver)]);
            let tax = r.tax(&c, &parts).total;
            assert!(tax + 1e-9 >= last, "receiver {receiver}: tax falls at {x}: {last} to {tax}");
            last = tax;
            x += 7.0;
        }
    }
}
