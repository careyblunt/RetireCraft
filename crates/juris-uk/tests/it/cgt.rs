//! Capital gains tax, the cost basis of a general investment account and property sales (uk.md
//! §14), through the pack's hooks.
//!
//! R21: each expected value is the Verifier's example of uk.md §14.1 [S103] or arithmetic shown in
//! the test, from the 2026/27 figures: the annual exempt amount £3,000, the rates 18% and 24%, the
//! basic rate limit £37,700 and the personal allowance £12,570.

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    AccountView, Character, IncomeBreakdown, IncomeParts, PackData, PackState, PropertySale, PropertyUse, Rules,
    TaxResult,
};
use retirecraft_juris_uk::UkPack;
use serde_json::json;

use crate::fixture::{date, figures, person, plan};
use crate::income_tax::{after_ras, close, ctx, ids, income, line, rules, single, tax_of};
use retirecraft_core::Jurisdiction;

const LOWER: &str = "Capital gains tax at the lower rate";
const HIGHER: &str = "Capital gains tax at the higher rate";

/// Earnings that leave `taxable` of Step 3 income after the £12,570 allowance.
fn earnings_for(taxable: f64) -> f64 {
    taxable + 12_570.0
}

/// The capital gains tax on one person's line(s): lower and higher rate together.
fn cgt(result: &TaxResult, who: &str) -> f64 {
    [LOWER, HIGHER].iter().filter_map(|l| line(result, who, l)).map(|(_, amount)| amount).sum()
}

/// "a" earns enough for `taxable` of Step 3 income and realises `gains`.
fn gains_at(r: &dyn Rules, region: &str, taxable: f64, gains: f64) -> TaxResult {
    tax_of(
        r,
        region,
        &["a"],
        &[("a", Character::Earnings, earnings_for(taxable)), ("a", Character::RealisedGain, gains)],
    )
}

#[test]
fn the_verifier_s_examples_of_uk_md_14_1() {
    // Taxable income £20,000, gains £12,600: £9,600 after the exempt amount, all within
    // £37,700 − £20,000 = £17,700: £9,600 × 18% = £1,728.
    let low = gains_at(single("eng").unwrap().as_ref(), "eng", 20_000.0, 12_600.0);
    assert_eq!(line(&low, "a", LOWER), Some((9_600.0, 1_728.0)));
    close(cgt(&low, "a"), 1_728.0);
    // Gains £52,600: £49,600 taxable; £17,700 at 18% = £3,186 and £31,900 at 24% = £7,656: £10,842.
    let high = gains_at(single("eng").unwrap().as_ref(), "eng", 20_000.0, 52_600.0);
    close(cgt(&high, "a"), 10_842.0);
    // Capital gains tax is on top of income tax: £20,000 × 20% = £4,000.
    close(low.total, 4_000.0 + 1_728.0);
}

#[test]
fn the_same_years_gains_and_losses_are_netted_before_the_exempt_amount() {
    // £15,600 of gains from an account and a £3,000 loss on a property: £12,600 net, as above.
    let r = single("eng").unwrap();
    let result = tax_of(
        r.as_ref(),
        "eng",
        &["a"],
        &[
            ("a", Character::Earnings, earnings_for(20_000.0)),
            ("a", Character::RealisedGain, 15_600.0),
            ("a", Character::PropertyGain, -3_000.0),
        ],
    );
    close(cgt(&result, "a"), 1_728.0);
}

#[test]
fn the_exempt_amount_never_makes_a_loss() {
    // £2,000 of gains are inside the £3,000 exempt amount: no tax, and no loss carried forward.
    let result = gains_at(single("eng").unwrap().as_ref(), "eng", 20_000.0, 2_000.0);
    close(cgt(&result, "a"), 0.0);
    assert_eq!(line(&result, "a", "Capital gains annual exempt amount"), Some((2_000.0, 0.0)));
    let r = single("eng").unwrap();
    let state = r.initial_state();
    let alive = ids(&["a"]);
    let parts = income(&[("a", Character::Earnings, earnings_for(20_000.0)), ("a", Character::RealisedGain, 2_000.0)]);
    let end = r.end_period(&ctx("eng", &alive, &state, 1.0), &[], &parts);
    let mut after = r.initial_state();
    r.apply(&mut after, &end.effects);
    assert!(r.state_view(&after).iter().all(|l| l.label_key != "Capital losses carried forward"));
}

#[test]
fn the_exempt_amount_is_set_against_gains_at_the_higher_rate_first() {
    // Taxable £36,000: £1,700 of the band is left. Gains £10,000: £1,700 at 18% and £8,300 at 24%.
    // The £3,000 exempt amount comes off the 24% part: £5,300 × 24% = £1,272, plus
    // £1,700 × 18% = £306: £1,578. (Against the 18% part first it would be more: £1,700 × 18% is
    // £0 after £1,700 exempt, then £1,300 off the 24% part: £7,000 × 24% = £1,680.)
    let result = gains_at(single("eng").unwrap().as_ref(), "eng", 36_000.0, 10_000.0);
    assert_eq!(line(&result, "a", LOWER), Some((1_700.0, 306.0)));
    assert_eq!(line(&result, "a", HIGHER), Some((5_300.0, 1_272.0)));
    close(cgt(&result, "a"), 1_578.0);
}

#[test]
fn a_scottish_taxpayer_s_gains_use_the_uk_bands() {
    // s.1J(6): the UK limit of £37,700, not the Scottish bands (uk.md §14.1, §9 Q5). The gains
    // example of the Verifier holds for Scotland at the same Step 3 income: £1,728.
    let result = gains_at(single("sct").unwrap().as_ref(), "sct", 20_000.0, 12_600.0);
    close(cgt(&result, "a"), 1_728.0);
}

#[test]
fn nil_rate_income_uses_up_the_band() {
    // Earnings £17,000 over the allowance and £3,000 of interest, all within the starting rate and
    // the savings allowance: Step 3 income is £20,000, so the band left is £17,700 as in the
    // Verifier's example (uk.md §14.1, §9 Q6): £1,728.
    let r = single("eng").unwrap();
    let result = tax_of(
        r.as_ref(),
        "eng",
        &["a"],
        &[
            ("a", Character::Earnings, earnings_for(17_000.0)),
            ("a", Character::Interest, 3_000.0),
            ("a", Character::RealisedGain, 12_600.0),
        ],
    );
    close(cgt(&result, "a"), 1_728.0);
}

#[test]
fn relief_at_source_extends_the_band_for_gains() {
    // £10,000 gross to a relief-at-source SIPP extends the band to £47,700 (s.192(4); §14.1).
    // Taxable £20,000, gains £52,600: £27,700 at 18% = £4,986, and £49,600 − £27,700 = £21,900 at
    // 24% = £5,256: £10,242, which is £600 (£10,000 × 6%) below the £10,842 without it.
    let r = single("eng").unwrap();
    let earnings = earnings_for(20_000.0);
    let state = after_ras(r.as_ref(), "eng", "a", 10_000.0, earnings);
    let alive = ids(&["a"]);
    let parts = income(&[("a", Character::Earnings, earnings), ("a", Character::RealisedGain, 52_600.0)]);
    let result = r.tax(&ctx("eng", &alive, &state, 1.0), &parts);
    close(cgt(&result, "a"), 10_242.0);
}

#[test]
fn the_figures_of_2027_28_give_the_same_examples() {
    // The exempt amount and the rates are unchanged in 2027/28 [S33], and so are the limits.
    let r = single("eng").unwrap();
    let state = r.initial_state();
    let alive = ids(&["a"]);
    let mut c = ctx("eng", &alive, &state, 1.0);
    c.tax_year = 2027;
    let parts = income(&[("a", Character::Earnings, earnings_for(20_000.0)), ("a", Character::RealisedGain, 12_600.0)]);
    close(cgt(&r.tax(&c, &parts), "a"), 1_728.0);
}

#[test]
fn a_pound_of_pension_income_that_moves_gains_into_the_higher_rate_shows_in_the_margin() {
    // Taxable £36,000, gains £10,000 (as above): £5,300 taxed at 24%, £1,700 at 18%. Another pound
    // of pension income takes a pound of band from the 18% gains: £1,699 at 18% and £5,301 at 24%
    // after the exempt amount, 6% more. With income tax at 20%: 26% (uk.md §14.4).
    let result = gains_at(single("eng").unwrap().as_ref(), "eng", 36_000.0, 10_000.0);
    let margin = result.margins.get("a").copied().unwrap();
    close(margin.marginal_rate, 0.26);
    // The next change is where the band ends, £1,700 on.
    assert!(margin.next_threshold.is_some_and(|t| (t - 1_700.0).abs() < 1e-6), "{margin:?}");
    // With no gains the margin is the income tax rate alone.
    let none = gains_at(single("eng").unwrap().as_ref(), "eng", 36_000.0, 0.0);
    close(none.margins.get("a").copied().unwrap().marginal_rate, 0.20);
}

/// The year-end hook for `parts` in tax year `year`, applied to `state`.
fn end_year(r: &dyn Rules, year: i32, state: &mut PackState, parts: &IncomeBreakdown) {
    let alive = ids(&["a"]);
    let mut c = ctx("eng", &alive, state, 1.0);
    c.tax_year = year;
    let end = r.end_period(&c, &[], parts);
    r.apply(state, &end.effects);
}

#[test]
fn a_net_loss_is_carried_forward_and_used_after_the_exempt_amount() {
    let r = single("eng").unwrap();
    let r = r.as_ref();
    let mut state = r.initial_state();
    let alive = ids(&["a"]);
    // 2026/27: a £5,000 loss and nothing else. No tax; the loss is carried forward.
    let year1 = income(&[("a", Character::RealisedGain, -5_000.0)]);
    close(cgt(&r.tax(&ctx("eng", &alive, &state, 1.0), &year1), "a"), 0.0);
    end_year(r, 2026, &mut state, &year1);
    let carried = |state: &PackState| {
        r.state_view(state).iter().find(|l| l.label_key == "Capital losses carried forward").map_or(0.0, |l| l.value)
    };
    close(carried(&state), 5_000.0);
    // 2027/28: taxable £20,000 and gains £8,000: £5,000 after the exempt amount, all of it set off
    // by the loss: no tax. Without the loss, £5,000 × 18% = £900.
    let year2 = income(&[("a", Character::Earnings, earnings_for(20_000.0)), ("a", Character::RealisedGain, 8_000.0)]);
    let mut c = ctx("eng", &alive, &state, 1.0);
    c.tax_year = 2027;
    close(cgt(&r.tax(&c, &year2), "a"), 0.0);
    let fresh = r.initial_state();
    let mut c = ctx("eng", &alive, &fresh, 1.0);
    c.tax_year = 2027;
    close(cgt(&r.tax(&c, &year2), "a"), 900.0);
    // The loss is used up at the year's end.
    end_year(r, 2027, &mut state, &year2);
    close(carried(&state), 0.0);
    // A larger loss is only partly used: £8,000 of loss, £5,000 used, £3,000 left.
    let mut state = r.initial_state();
    end_year(r, 2026, &mut state, &income(&[("a", Character::RealisedGain, -8_000.0)]));
    end_year(r, 2027, &mut state, &year2);
    close(carried(&state), 3_000.0);
}

fn gia_view<'a>(
    id: &'a String,
    owner: &'a String,
    kind: &'a String,
    pack: &'a PackData,
    balance: f64,
    basis: Option<f64>,
) -> AccountView<'a> {
    AccountView { id, owner, kind, role: Role::Taxable, balance, cost_basis: basis, pack }
}

fn parts_of(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

fn withdraw(r: &dyn Rules, balance: f64, basis: Option<f64>, gross: f64) -> IncomeParts {
    let state = r.initial_state();
    let alive = ids(&["a"]);
    let (id, owner, kind, pack) = ("gia".to_owned(), "a".to_owned(), "uk.gia".to_owned(), PackData::default());
    r.characterise(&ctx("eng", &alive, &state, 1.0), &gia_view(&id, &owner, &kind, &pack, balance, basis), gross)
}

#[test]
fn a_general_investment_account_withdrawal_realises_a_gain_at_average_cost() {
    let r = single("eng").unwrap();
    // §14.2: £2,500 from £10,000 with a pooled cost of £6,000: £2,500 × (1 − 6,000 / 10,000) =
    // £1,000 of gain, and the other £1,500 is the cost paid back.
    let parts = withdraw(r.as_ref(), 10_000.0, Some(6_000.0), 2_500.0);
    close(parts_of(&parts, &Character::RealisedGain), 1_000.0);
    close(parts_of(&parts, &Character::TaxFree), 1_500.0);
    // A cost above the value is a loss: £2,500 × (1 − 12,000 / 10,000) = −£500 (§8 S13).
    let loss = withdraw(r.as_ref(), 10_000.0, Some(12_000.0), 2_500.0);
    close(parts_of(&loss, &Character::RealisedGain), -500.0);
    // No cost basis is taken as nil: the whole £2,500 is gain, and the pack says so (§14.2).
    let unknown = withdraw(r.as_ref(), 10_000.0, None, 2_500.0);
    close(parts_of(&unknown, &Character::RealisedGain), 2_500.0);
    assert!(unknown.warnings.iter().any(|w| w.code == "uk.gia_basis_taken_as_nil"));
}

fn sale(usage: PropertyUse, basis: Option<f64>) -> PropertySale {
    PropertySale {
        property: "house".to_owned(),
        usage,
        owners: vec![("a".to_owned(), 0.6), ("b".to_owned(), 0.4)],
        share: 0.5,
        // Half of a £400,000 property.
        proceeds: 200_000.0,
        costs: 4_000.0,
        cost_basis: basis,
        pack: PackData::default(),
    }
}

fn sell(r: &dyn Rules, sale: &PropertySale) -> IncomeParts {
    let state = r.initial_state();
    let alive = ids(&["a", "b"]);
    r.property_sale(&ctx("eng", &alive, &state, 1.0), sale)
}

#[test]
fn a_property_sale_gives_each_owner_their_share_of_the_gain() {
    let pair = rules("eng", &["a", "b"], json!({})).unwrap();
    // §14.3: half of the property is sold for £200,000 with £4,000 of costs, against half of a
    // £250,000 basis: £200,000 − £4,000 − £125,000 = £71,000. "a" owns 60%: £42,600; "b" 40%:
    // £28,400.
    let parts = sell(pair.as_ref(), &sale(PropertyUse::Other, Some(250_000.0)));
    let of = |who: &str| parts.parts.iter().filter(|(p, _, _)| p == who).map(|(_, _, a)| a).sum::<f64>();
    close(of("a"), 42_600.0);
    close(of("b"), 28_400.0);
    assert!(parts.parts.iter().all(|(_, c, _)| *c == Character::PropertyGain));
}

#[test]
fn the_main_home_has_full_relief_and_a_missing_basis_is_taken_as_nil_and_said() {
    let pair = rules("eng", &["a", "b"], json!({})).unwrap();
    let home = sell(pair.as_ref(), &sale(PropertyUse::MainHome, Some(250_000.0)));
    assert!(home.parts.is_empty());
    // With no basis, the gain is the proceeds less costs: £200,000 − £4,000 = £196,000, of which
    // "a" owns 60%: £117,600.
    let unknown = sell(pair.as_ref(), &sale(PropertyUse::Other, None));
    let a: f64 = unknown.parts.iter().filter(|(p, _, _)| p == "a").map(|(_, _, g)| g).sum();
    close(a, 117_600.0);
    assert!(unknown.warnings.iter().any(|w| w.code == "uk.property_basis_taken_as_nil"));
}

#[test]
fn a_property_sold_at_a_loss_gives_each_owner_a_negative_gain() {
    let pair = rules("eng", &["a", "b"], json!({})).unwrap();
    // Half sold for £100,000, below its £125,000 share of the basis, with £4,000 of costs:
    // £100,000 − £4,000 − £125,000 = −£29,000 for the sale; "a" owns 60%: −£17,400 (§8 S13).
    let mut low = sale(PropertyUse::Other, Some(250_000.0));
    low.proceeds = 100_000.0;
    let parts = sell(pair.as_ref(), &low);
    let a: f64 = parts.parts.iter().filter(|(p, _, _)| p == "a").map(|(_, _, g)| g).sum();
    close(a, -17_400.0);
}

#[test]
fn property_proceeds_into_an_isa_or_pension_are_refused_by_the_core() {
    // uk.md §13.1, §13.3: proceeds placed by the core skip `contribute`, so the core refuses every
    // account but cash and a general investment account, whatever the pack.
    use retirecraft_core::validation::validate_household;
    let account = |id: &str, kind: &str, role: &str| {
        json!({ "id": id, "owner": "a", "name": id, "kind": kind, "role": role, "fee": 0.0,
                "allocation": "Moderate", "observations": [], "pack": {} })
    };
    let sell = |to: &str| {
        json!({ "id": format!("sell-{to}"), "name": "sell", "category": "Other", "about": null,
                "start": { "Date": { "year": 2030, "month": 6 } }, "end": null, "note": "",
                "effects": [{ "SellProperty": { "property": "house", "share": 1.0, "costs": 0.0, "proceeds_to": to } }] })
    };
    let household = json!({
        "schema_version": 1, "id": "uk-test", "name": "Test household", "sample": false,
        "jurisdiction": { "pack": "uk", "region": "eng" }, "currency": "GBP",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "a", "name": "a", "birth": { "year": 1960, "month": 5, "day": 15 }, "pack": {} }],
        "dependants": [],
        "accounts": [
            account("isa", "uk.isa", "TaxFreeWrapper"),
            account("lisa", "uk.lifetime_isa", "TaxFreeWrapper"),
            account("sipp", "uk.sipp", "PreTaxPension"),
            account("cash", "uk.cash", "Cash"),
            account("gia", "uk.gia", "Taxable"),
        ],
        "liabilities": [],
        "properties": [{ "id": "house", "name": "house", "usage": "Other", "observations": [], "cost_basis": null,
                        "owners": [["a", 1.0]], "growth": "None", "pack": {} }],
        "events": [sell("cash"), sell("gia"), sell("isa"), sell("lisa"), sell("sipp")],
        "entitlements": [], "sources": [], "scenarios": [],
    });
    let h: retirecraft_core::model::household::Household = serde_json::from_value(household).unwrap();
    let refused: Vec<String> =
        validate_household(&h).into_iter().filter(|i| i.code == "income_account_role").map(|i| i.path).collect();
    assert_eq!(
        refused,
        ["events[2].effects[0].proceeds_to", "events[3].effects[0].proceeds_to", "events[4].effects[0].proceeds_to"]
    );
}

#[test]
fn a_couple_with_a_second_property_is_told_the_basis_at_death_is_not_split() {
    // §14.2, §8 S12: one cost basis per property cannot hold an inherited share at market value.
    use retirecraft_core::Property;
    use retirecraft_core::model::stream::GrowthRule;
    let uk = UkPack::new();
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15)), person("b", date(1962, 3, 1))]);
    let warns = |p: &retirecraft_core::model::plan::Plan| {
        uk.prepare(p, &figures(&uk), &retirecraft_core::model::price_level::PriceLevel::Constant(0.02))
            .map(|r| r.entitlement_streams().warnings.iter().any(|w| w.code == "uk.property_basis_at_death_not_split"))
    };
    let property = |usage| Property {
        id: "p".to_owned(),
        name: "p".to_owned(),
        usage,
        owners: vec![("a".to_owned(), 0.5), ("b".to_owned(), 0.5)],
        observations: Vec::new(),
        cost_basis: Some(100_000.0),
        growth: GrowthRule::None,
        pack: PackData::default(),
    };
    p.properties.push(property(PropertyUse::MainHome));
    assert!(!warns(&p).unwrap());
    p.properties.push(property(PropertyUse::Other));
    assert!(warns(&p).unwrap());
}

#[test]
fn the_margin_is_the_slope_of_the_tax_with_gains_too() {
    // The finite difference of the whole tax, capital gains tax included, matches the margin at
    // each Step 3 income from inside the basic rate band to above it (uk.md §14.4).
    let step = 0.5;
    for taxable in [5_000.0, 30_000.0, 35_000.0, 36_000.0, 37_000.0, 45_000.0, 120_000.0] {
        let result = gains_at(single("eng").unwrap().as_ref(), "eng", taxable, 10_000.0);
        let margin = result.margins.get("a").copied().unwrap();
        if margin.next_threshold.is_none_or(|t| t > 2.0 * step) {
            let r = single("eng").unwrap();
            let up = tax_of(
                r.as_ref(),
                "eng",
                &["a"],
                &[
                    ("a", Character::Earnings, earnings_for(taxable)),
                    ("a", Character::PensionTaxable, step),
                    ("a", Character::RealisedGain, 10_000.0),
                ],
            );
            let slope = (up.total - result.total) / step;
            assert!((slope - margin.marginal_rate).abs() < 1e-6, "{taxable}: slope {slope}, margin {margin:?}");
        }
    }
}

#[test]
fn a_dead_owner_s_share_of_the_gain_is_the_survivor_s() {
    // §14.3, §6.4: "a" and "b" own 50/50 and "a" has died; "b" later sells a half share. Gain =
    // £200,000 − £4,000 − £250,000 × 0.5 = £71,000, all of it "b"'s (one exempt
    // amount), not £35,500 on a person who is gone.
    let r = rules("eng", &["a", "b"], json!({})).unwrap();
    let state = r.initial_state();
    let alive = ids(&["b"]);
    let mut s = sale(PropertyUse::Other, Some(250_000.0));
    s.owners = vec![("a".to_owned(), 0.5), ("b".to_owned(), 0.5)];
    let parts = r.property_sale(&ctx("eng", &alive, &state, 1.0), &s);
    assert!(parts.parts.iter().all(|(p, _, _)| p == "b"), "{:?}", parts.parts);
    let total: f64 = parts.parts.iter().map(|(_, _, g)| g).sum();
    close(total, 71_000.0);
}

#[test]
fn a_deceased_person_s_losses_lapse() {
    // §14.1: unused losses are not passed to the survivor.
    let r = rules("eng", &["a", "b"], json!({})).unwrap();
    let mut state = r.initial_state();
    let both = ids(&["a", "b"]);
    let loss = income(&[("a", Character::RealisedGain, -5_000.0)]);
    let end = r.end_period(&ctx("eng", &both, &state, 1.0), &[], &loss);
    r.apply(&mut state, &end.effects);
    let shown = |state: &PackState| r.state_view(state).iter().any(|l| l.label_key == "Capital losses carried forward");
    assert!(shown(&state));
    let changes = r.on_death(&ctx("eng", &both, &state, 1.0), &"a".to_owned(), &[]);
    r.apply(&mut state, &changes.effects);
    assert!(!shown(&state));
}

#[test]
fn a_scottish_higher_rate_does_not_make_the_gains_a_cliff() {
    // §14.1, §14.4, s.1J(6): a Scottish taxpayer is judged by the UK bands, so crossing the
    // Scottish higher rate threshold (£31,092 of taxable income, 21% to 42%) must not move gains
    // to 24%. If it did, £10,000 of gains would jump by 6% of the £6,608 of band left, about £396.
    // So the tax a hair either side differs by no more than the steepest rate (42% + 24%) times
    // the width.
    let eps = 0.01;
    let at = |taxable: f64| gains_at(single("sct").unwrap().as_ref(), "sct", taxable, 10_000.0).total;
    let (below, above) = (at(31_092.0 - eps), at(31_092.0 + eps));
    assert!(above >= below, "{below} {above}");
    assert!(above - below < 2.0 * eps * 0.66 + 1e-9, "{below} {above}");
}
